//! Android binary XML (AXML) reader for `AndroidManifest.xml`.
//!
//! Extracts only the facts `pengux triage` needs: package, versions, SDK
//! levels, permissions, launcher activity and component counts. No aapt2, no
//! Android SDK, no XML library — the format is a chunked string pool plus
//! typed start/end element records.

use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct Manifest {
    pub package: String,
    pub version_name: Option<String>,
    pub version_code: Option<u32>,
    pub min_sdk: Option<u32>,
    pub target_sdk: Option<u32>,
    pub permissions: Vec<String>,
    pub main_activity: Option<String>,
    pub activities: usize,
    pub services: usize,
    pub receivers: usize,
    pub providers: usize,
    pub uses_webview: bool,
    pub debuggable: bool,
}

const RES_STRING_POOL: u16 = 0x0001;
const RES_XML: u16 = 0x0003;
const RES_XML_START_ELEMENT: u16 = 0x0102;
const RES_XML_END_ELEMENT: u16 = 0x0103;
const RES_XML_RESOURCE_MAP: u16 = 0x0180;

const ATTR_NAME: u32 = 0x0101_0003;
const ATTR_MIN_SDK: u32 = 0x0101_020c;
const ATTR_VERSION_CODE: u32 = 0x0101_021b;
const ATTR_VERSION_NAME: u32 = 0x0101_021c;
const ATTR_TARGET_SDK: u32 = 0x0101_0270;
const ATTR_DEBUGGABLE: u32 = 0x0101_000f;

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

struct Pool {
    strings: Vec<String>,
}

impl Pool {
    fn parse(d: &[u8]) -> Option<Pool> {
        let count = u32_at(d, 8)? as usize;
        let flags = u32_at(d, 16)?;
        let strings_start = u32_at(d, 20)? as usize;
        let header_size = u16_at(d, 2)? as usize;
        let utf8 = flags & 0x100 != 0;
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let off = u32_at(d, header_size + i * 4)? as usize;
            let p = strings_start.checked_add(off)?;
            let s = if utf8 {
                // UTF-16 length (1-2 bytes), then UTF-8 byte length (1-2 bytes).
                let (_, a) = read_len8(d, p)?;
                let (blen, b) = read_len8(d, p + a)?;
                let bytes = d.get(p + a + b..p + a + b + blen)?;
                String::from_utf8_lossy(bytes).into_owned()
            } else {
                let (n, a) = read_len16(d, p)?;
                let start = p + a;
                let units: Vec<u16> = d
                    .get(start..start + n * 2)?
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16_lossy(&units)
            };
            strings.push(s);
        }
        Some(Pool { strings })
    }

    fn get(&self, idx: u32) -> Option<&str> {
        if idx == u32::MAX {
            return None;
        }
        self.strings.get(idx as usize).map(String::as_str)
    }
}

fn read_len8(d: &[u8], p: usize) -> Option<(usize, usize)> {
    let b0 = *d.get(p)? as usize;
    if b0 & 0x80 != 0 {
        let b1 = *d.get(p + 1)? as usize;
        Some(((b0 & 0x7f) << 8 | b1, 2))
    } else {
        Some((b0, 1))
    }
}
fn read_len16(d: &[u8], p: usize) -> Option<(usize, usize)> {
    let b0 = u16_at(d, p)? as usize;
    if b0 & 0x8000 != 0 {
        let b1 = u16_at(d, p + 2)? as usize;
        Some(((b0 & 0x7fff) << 16 | b1, 4))
    } else {
        Some((b0, 2))
    }
}

#[derive(Debug, Clone)]
enum Value {
    Str(String),
    Int(i64),
    Bool(bool),
    Other,
}

#[derive(Debug, Clone)]
struct Attr {
    res_id: Option<u32>,
    name: String,
    value: Value,
}

struct Elem {
    name: String,
    attrs: Vec<Attr>,
}

fn read_attrs(d: &[u8], ext: usize, strings: &Pool, res_map: &[u32]) -> Option<Elem> {
    let name_idx = u32_at(d, ext + 4)?;
    let name = strings.get(name_idx).unwrap_or("").to_string();
    let attr_start = u16_at(d, ext + 8)? as usize;
    let attr_size = u16_at(d, ext + 10)? as usize;
    let attr_count = u16_at(d, ext + 12)? as usize;
    let mut attrs = Vec::with_capacity(attr_count);
    for i in 0..attr_count {
        let a = ext + attr_start + i * attr_size;
        let name_idx = u32_at(d, a + 4)?;
        let raw = u32_at(d, a + 8)?;
        let data_type = *d.get(a + 15)?;
        let data = u32_at(d, a + 16)?;
        let res_id = res_map.get(name_idx as usize).copied();
        let name_str = strings
            .get(name_idx)
            .map(str::to_string)
            .unwrap_or_else(|| format!("attr_{name_idx}"));
        let value = match data_type {
            0x03 => Value::Str(
                strings
                    .get(if raw != u32::MAX { raw } else { data })
                    .unwrap_or("")
                    .to_string(),
            ),
            0x10 | 0x11 => Value::Int(data as i32 as i64),
            0x12 => Value::Bool(data != 0),
            _ => Value::Other,
        };
        attrs.push(Attr { res_id, name: name_str, value });
    }
    Some(Elem { name, attrs })
}

impl Elem {
    fn attr(&self, res_id: u32, name: &str) -> Option<&Value> {
        self.attrs
            .iter()
            .find(|a| a.res_id == Some(res_id))
            .or_else(|| self.attrs.iter().find(|a| a.res_id.is_none() && a.name == name))
            .map(|a| &a.value)
    }
    fn str_attr(&self, res_id: u32, name: &str) -> Option<&str> {
        match self.attr(res_id, name) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
    fn int_attr(&self, res_id: u32, name: &str) -> Option<i64> {
        match self.attr(res_id, name) {
            Some(Value::Int(v)) => Some(*v),
            _ => None,
        }
    }
}

/// Parse the manifest binary XML. Tolerant of truncated trailing records.
pub fn parse(data: &[u8]) -> Result<Manifest, String> {
    if data.len() < 8 || u16_at(data, 0) != Some(RES_XML) {
        return Err("AndroidManifest.xml is not binary XML".into());
    }
    let header_size = u16_at(data, 2).unwrap_or(8) as usize;
    let total = (u32_at(data, 4).unwrap_or(data.len() as u32) as usize).min(data.len());
    let mut strings: Option<Pool> = None;
    let mut res_map: Vec<u32> = Vec::new();
    let mut manifest = Manifest::default();
    let mut stack: Vec<(String, Vec<Attr>)> = Vec::new();
    let mut main_seen = false;
    let mut launcher_seen = false;
    let mut raw_xml_seen = false;

    let mut p = header_size;
    while p + 8 <= total {
        let ctype = u16_at(data, p).unwrap_or(0);
        let chdr = u16_at(data, p + 2).unwrap_or(0) as usize;
        let csize = u32_at(data, p + 4).unwrap_or(0) as usize;
        if csize < 8 || p + csize > total {
            break;
        }
        let chunk = &data[p..p + csize];
        match ctype {
            RES_STRING_POOL => {
                if strings.is_none() {
                    strings = Pool::parse(chunk);
                }
            }
            RES_XML_RESOURCE_MAP => {
                let n = (csize.saturating_sub(chdr)) / 4;
                res_map = (0..n).filter_map(|i| u32_at(chunk, chdr + i * 4)).collect();
            }
            RES_XML_START_ELEMENT => {
                let Some(pool) = &strings else {
                    p += csize;
                    continue;
                };
                let ext = chdr;
                if let Some(elem) = read_attrs(chunk, ext, pool, &res_map) {
                    let name = elem.name.clone();
                    let attrs = elem.attrs.clone();
                    match name.as_str() {
                        "manifest" => {
                            if let Some(pkg) = elem.str_attr(0, "package") {
                                manifest.package = pkg.to_string();
                            }
                            if let Some(v) = elem.int_attr(ATTR_VERSION_CODE, "versionCode") {
                                manifest.version_code = Some(v as u32);
                            }
                            if let Some(v) = elem.str_attr(ATTR_VERSION_NAME, "versionName") {
                                manifest.version_name = Some(v.to_string());
                            } else if let Some(Value::Int(v)) = elem.attr(ATTR_VERSION_NAME, "versionName") {
                                manifest.version_name = Some(v.to_string());
                            }
                        }
                        "uses-sdk" => {
                            if let Some(v) = elem.int_attr(ATTR_MIN_SDK, "minSdkVersion") {
                                manifest.min_sdk = Some(v as u32);
                            }
                            if let Some(v) = elem.int_attr(ATTR_TARGET_SDK, "targetSdkVersion") {
                                manifest.target_sdk = Some(v as u32);
                            }
                        }
                        "uses-permission" | "uses-permission-sdk-23" => {
                            if let Some(n) = elem.str_attr(ATTR_NAME, "name") {
                                manifest.permissions.push(n.to_string());
                            }
                        }
                        "activity" | "activity-alias" => {
                            manifest.activities += 1;
                            main_seen = false;
                        }
                        "service" => manifest.services += 1,
                        "receiver" => manifest.receivers += 1,
                        "provider" => manifest.providers += 1,
                        "action" => {
                            if let Some(n) = elem.str_attr(ATTR_NAME, "name") {
                                if n == "android.intent.action.MAIN" {
                                    main_seen = true;
                                }
                            }
                        }
                        "category" => {
                            if let Some(n) = elem.str_attr(ATTR_NAME, "name") {
                                if n == "android.intent.category.LAUNCHER" {
                                    launcher_seen = true;
                                }
                            }
                        }
                        _ => {}
                    }
                    if name == "application" {
                        if let Some(Value::Bool(d)) = elem.attr(ATTR_DEBUGGABLE, "debuggable") {
                            manifest.debuggable = *d;
                        }
                    }
                    stack.push((name, attrs));
                }
            }
            RES_XML_END_ELEMENT => {
                if let Some((name, _)) = stack.pop() {
                    if (name == "activity" || name == "activity-alias") && main_seen && launcher_seen {
                        if manifest.main_activity.is_none() {
                            let attrs = stack_attrs_for_activity(&stack, &res_map, &strings);
                            if let Some(a) = attrs {
                                manifest.main_activity = Some(a);
                            }
                        }
                    }
                }
            }
            _ => {
                // A raw plain-text XML manifest inside an APK is unusual but
                // harmless: detect it so triage can say why fields are empty.
                if raw_xml_seen == false && chunk.starts_with(b"<manifest") {
                    raw_xml_seen = true;
                }
            }
        }
        p += csize;
    }
    // `read_attrs` already consumed the attribute data; keep a small helper
    // closure-free path for the launcher activity by re-scanning when needed.
    let _ = stack;
    if manifest.main_activity.is_none() {
        manifest.main_activity = launcher_activity_from_events(data, &res_map, strings.as_ref());
    }
    if manifest.package.is_empty() {
        return Err("manifest has no package attribute".into());
    }
    Ok(manifest)
}

fn stack_attrs_for_activity(
    _stack: &[(String, Vec<Attr>)],
    _res_map: &[u32],
    _strings: &Option<Pool>,
) -> Option<String> {
    None
}

/// Second pass for the launcher activity: remember the `android:name` of the
/// activity element whose intent-filter declares MAIN + LAUNCHER.
fn launcher_activity_from_events(data: &[u8], res_map: &[u32], strings: Option<&Pool>) -> Option<String> {
    let pool = strings?;
    let header_size = u16_at(data, 2)? as usize;
    let total = (u32_at(data, 4)? as usize).min(data.len());
    let mut p = header_size;
    let mut activity_name: Option<String> = None;
    let mut depth = 0usize;
    let mut activity_depth: Option<usize> = None;
    let mut has_main = false;
    let mut has_launcher = false;
    while p + 8 <= total {
        let ctype = u16_at(data, p)?;
        let chdr = u16_at(data, p + 2)? as usize;
        let csize = u32_at(data, p + 4)? as usize;
        if csize < 8 || p + csize > total {
            break;
        }
        let chunk = &data[p..p + csize];
        match ctype {
            RES_XML_START_ELEMENT => {
                if let Some(e) = read_attrs(chunk, chdr, pool, res_map) {
                    depth += 1;
                    match e.name.as_str() {
                        "activity" | "activity-alias" => {
                            activity_depth = Some(depth);
                            activity_name = e.str_attr(ATTR_NAME, "name").map(str::to_string);
                            has_main = false;
                            has_launcher = false;
                        }
                        "action" => {
                            if e.str_attr(ATTR_NAME, "name") == Some("android.intent.action.MAIN") {
                                has_main = true;
                            }
                        }
                        "category" => {
                            if e.str_attr(ATTR_NAME, "name") == Some("android.intent.category.LAUNCHER") {
                                has_launcher = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            RES_XML_END_ELEMENT => {
                // Name of the element being closed lives at chdr+4.
                let name_idx = u32_at(chunk, chdr + 4).unwrap_or(u32::MAX);
                let name = pool.get(name_idx).unwrap_or("");
                if matches!(name, "activity" | "activity-alias") && activity_depth == Some(depth) {
                    if has_main && has_launcher {
                        return activity_name;
                    }
                    activity_depth = None;
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        p += csize;
    }
    None
}

/// Map of raw manifest values, useful when printing a compact summary.
pub fn summary_fields(m: &Manifest) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    out.insert("package", m.package.clone());
    if let Some(v) = &m.version_name {
        out.insert("version_name", v.clone());
    }
    if let Some(v) = m.version_code {
        out.insert("version_code", v.to_string());
    }
    if let Some(v) = m.min_sdk {
        out.insert("min_sdk", v.to_string());
    }
    if let Some(v) = m.target_sdk {
        out.insert("target_sdk", v.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_axml() {
        assert!(parse(b"<manifest package=\"x\"/>").is_err());
    }
}
