//! Fast static APK triage — the "Rung 0" check before spending a boot.
//!
//! Pure Rust, no Android SDK, no `unzip`, no runtime. Reads the ZIP central
//! directory, decodes binary `AndroidManifest.xml`, summarises DEX files and
//! inspects ELF dynamic symbols for native libraries.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{json, Value};

use crate::axml;
use crate::zip::ZipArchive;

#[derive(Debug, Clone, Default)]
pub struct NativeLib {
    pub path: String,
    pub abi: String,
    pub name: String,
    pub bytes: u64,
    pub elf_class: Option<String>,
    pub machine: Option<u16>,
    pub imports: usize,
    pub exports: usize,
    pub jni_onload: bool,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Triage {
    pub path: String,
    pub size_bytes: u64,
    pub sha256_note: &'static str,
    pub package: String,
    pub version_name: Option<String>,
    pub version_code: Option<u32>,
    pub label_hint: Option<String>,
    pub min_sdk: Option<u32>,
    pub target_sdk: Option<u32>,
    pub main_activity: Option<String>,
    pub permissions: Vec<String>,
    pub activities: usize,
    pub services: usize,
    pub receivers: usize,
    pub providers: usize,
    pub debuggable: bool,
    pub zip_entries: usize,
    pub dex_files: usize,
    pub dex_classes: u64,
    pub uses_webview: bool,
    pub uses_compose: bool,
    pub uses_kotlin: bool,
    pub uses_react_native: bool,
    pub uses_unity: bool,
    pub assets: usize,
    pub asset_bytes: u64,
    pub native_libs: Vec<NativeLib>,
    pub native_abis: Vec<String>,
    pub warnings: Vec<String>,
    pub elapsed_ms: f64,
}

fn scan_dex(bytes: &[u8]) -> (u32, bool, bool, bool, bool, bool) {
    if bytes.len() < 112 || &bytes[0..4] != b"dex\n" {
        return (0, false, false, false, false, false);
    }
    let classes = u32::from_le_bytes([bytes[96], bytes[97], bytes[98], bytes[99]]);
    // Substring scan on the raw DEX catches type descriptors in the string
    // pool without inflating or parsing every string table entry.
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    (
        classes,
        has(b"Landroid/webkit/WebView;"),
        has(b"Landroidx/compose/"),
        has(b"Lkotlin/"),
        has(b"Lcom/facebook/react/"),
        has(b"Lcom/unity3d/"),
    )
}

pub fn analyse(path: &Path) -> Result<Triage, String> {
    let started = Instant::now();
    let zip = ZipArchive::open(path)?;
    let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    let manifest_bytes = zip
        .read("AndroidManifest.xml")
        .map_err(|e| format!("cannot read AndroidManifest.xml: {e}"))?;
    let manifest = axml::parse(&manifest_bytes)?;

    let mut dex_files = 0usize;
    let mut dex_classes = 0u64;
    let mut uses_webview = false;
    let mut uses_compose = false;
    let mut uses_kotlin = false;
    let mut uses_react_native = false;
    let mut uses_unity = false;
    for name in zip.names() {
        let base = name.rsplit('/').next().unwrap_or(name);
        if name.ends_with(".dex") && (base.starts_with("classes") || !name.contains('/')) {
            // System/dexopt artifacts do not live in the APK; any root *.dex is app code.
            if let Ok(bytes) = zip.read(name) {
                dex_files += 1;
                let (classes, webview, compose, kotlin, react, unity) = scan_dex(&bytes);
                dex_classes += classes as u64;
                uses_webview |= webview;
                uses_compose |= compose;
                uses_kotlin |= kotlin;
                uses_react_native |= react;
                uses_unity |= unity;
            }
        }
    }

    let mut assets = 0usize;
    let mut asset_bytes = 0u64;
    let mut native_libs = Vec::new();
    let mut native_abis: Vec<String> = Vec::new();
    for name in zip.names() {
        if let Some(entry) = zip.entry(name) {
            if name.starts_with("assets/") && !name.ends_with('/') {
                assets += 1;
                asset_bytes += entry.uncompressed_size;
            }
            if name.starts_with("lib/") && name.ends_with(".so") {
                let mut parts = name.split('/');
                let _lib = parts.next();
                let abi = parts.next().unwrap_or("?").to_string();
                let file = parts.next().unwrap_or(name).to_string();
                let mut lib = NativeLib {
                    path: name.to_string(),
                    abi: abi.clone(),
                    name: file,
                    bytes: entry.uncompressed_size,
                    elf_class: None,
                    machine: None,
                    imports: 0,
                    exports: 0,
                    jni_onload: false,
                    parse_error: None,
                };
                if !native_abis.contains(&abi) {
                    native_abis.push(abi.clone());
                }
                match zip.read_entry(entry) {
                    Ok(bytes) => match pengudroid_elf::parse(&bytes) {
                        Ok(info) => {
                            lib.elf_class = Some(match info.class {
                                pengudroid_elf::Class::Elf32 => "ELF32".into(),
                                pengudroid_elf::Class::Elf64 => "ELF64".into(),
                            });
                            lib.machine = Some(info.machine);
                            lib.imports = info.imports.len();
                            lib.exports = info.exports.len();
                            lib.jni_onload = info.exports.iter().any(|s| s == "JNI_OnLoad");
                            if lib.name.contains("unity") {
                                uses_unity = true;
                            }
                        }
                        Err(e) => lib.parse_error = Some(e.to_string()),
                    },
                    Err(e) => lib.parse_error = Some(e),
                }
                native_libs.push(lib);
            }
        }
    }
    native_abis.sort();

    let mut warnings = Vec::new();
    if manifest.main_activity.is_none() {
        warnings.push("no MAIN/LAUNCHER activity found in manifest".into());
    }
    if uses_webview {
        warnings.push(
            "uses WebView: hosted ART needs a readable WebView provider (runtime chmod 444 + PENGUDROID_WEBVIEW* flags); DexVM does not provide one"
                .into(),
        );
    }
    if !native_libs.is_empty()
        && !native_abis.iter().any(|a| a == "x86_64" || a == "x86")
    {
        warnings.push(format!(
            "no x86/x86_64 native libraries (ABIs: {}); native code needs the ARM bridge on this host",
            native_abis.join(", ")
        ));
    }
    if manifest.debuggable {
        warnings.push("application is debuggable".into());
    }

    Ok(Triage {
        path: path.display().to_string(),
        size_bytes,
        sha256_note: "see sha256sum for content identity",
        package: manifest.package,
        version_name: manifest.version_name,
        version_code: manifest.version_code,
        label_hint: None,
        min_sdk: manifest.min_sdk,
        target_sdk: manifest.target_sdk,
        main_activity: manifest.main_activity,
        permissions: manifest.permissions,
        activities: manifest.activities,
        services: manifest.services,
        receivers: manifest.receivers,
        providers: manifest.providers,
        debuggable: manifest.debuggable,
        zip_entries: zip.len(),
        dex_files,
        dex_classes,
        uses_webview,
        uses_compose,
        uses_kotlin,
        uses_react_native,
        uses_unity,
        assets,
        asset_bytes,
        native_libs,
        native_abis,
        warnings,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

impl Triage {
    pub fn to_json(&self) -> Value {
        let libs: Vec<Value> = self
            .native_libs
            .iter()
            .map(|l| {
                json!({
                    "path": l.path,
                    "abi": l.abi,
                    "bytes": l.bytes,
                    "elf_class": l.elf_class,
                    "machine": l.machine,
                    "imports": l.imports,
                    "exports": l.exports,
                    "jni_onload": l.jni_onload,
                    "parse_error": l.parse_error,
                })
            })
            .collect();
        json!({
            "path": self.path,
            "size_bytes": self.size_bytes,
            "package": self.package,
            "version_name": self.version_name,
            "version_code": self.version_code,
            "min_sdk": self.min_sdk,
            "target_sdk": self.target_sdk,
            "main_activity": self.main_activity,
            "permissions": self.permissions,
            "components": {
                "activities": self.activities,
                "services": self.services,
                "receivers": self.receivers,
                "providers": self.providers,
            },
            "debuggable": self.debuggable,
            "zip_entries": self.zip_entries,
            "dex": {
                "files": self.dex_files,
                "classes": self.dex_classes,
            },
            "hints": {
                "webview": self.uses_webview,
                "compose": self.uses_compose,
                "kotlin": self.uses_kotlin,
                "react_native": self.uses_react_native,
                "unity": self.uses_unity,
            },
            "assets": {"files": self.assets, "bytes": self.asset_bytes},
            "native_abis": self.native_abis,
            "native_libs": libs,
            "warnings": self.warnings,
            "elapsed_ms": (self.elapsed_ms * 1000.0).round() / 1000.0,
        })
    }

    pub fn render_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("APK      {}\n", self.path));
        out.push_str(&format!(
            "size     {} bytes ({:.2} MiB)\n",
            self.size_bytes,
            self.size_bytes as f64 / (1024.0 * 1024.0)
        ));
        out.push_str(&format!("package  {}\n", self.package));
        out.push_str(&format!(
            "version  {} ({})\n",
            self.version_name.as_deref().unwrap_or("?"),
            self.version_code.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
        ));
        out.push_str(&format!(
            "sdk      min {} / target {}\n",
            self.min_sdk.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
            self.target_sdk.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
        ));
        out.push_str(&format!(
            "activity {}\n",
            self.main_activity.as_deref().unwrap_or("(none)")
        ));
        out.push_str(&format!(
            "dex      {} file(s), {} classes\n",
            self.dex_files, self.dex_classes
        ));
        out.push_str(&format!(
            "assets   {} files, {} bytes\n",
            self.assets, self.asset_bytes
        ));
        out.push_str(&format!(
            "native   {} lib(s), ABIs: {}\n",
            self.native_libs.len(),
            if self.native_abis.is_empty() { "(none)".into() } else { self.native_abis.join(", ") }
        ));
        for lib in &self.native_libs {
            out.push_str(&format!(
                "  - {} [{}] {} bytes imports={} exports={} jni_onload={}{}\n",
                lib.name,
                lib.abi,
                lib.bytes,
                lib.imports,
                lib.exports,
                lib.jni_onload,
                lib.parse_error
                    .as_ref()
                    .map(|e| format!(" error={e}"))
                    .unwrap_or_default()
            ));
        }
        out.push_str(&format!(
            "hints    webview={} compose={} kotlin={} react_native={} unity={}\n",
            self.uses_webview, self.uses_compose, self.uses_kotlin, self.uses_react_native, self.uses_unity
        ));
        out.push_str(&format!(
            "perms    {}\n",
            if self.permissions.is_empty() { "(none)".into() } else { self.permissions.join(", ") }
        ));
        out.push_str(&format!(
            "manifest activities={} services={} receivers={} providers={} debuggable={}\n",
            self.activities, self.services, self.receivers, self.providers, self.debuggable
        ));
        if !self.warnings.is_empty() {
            out.push_str("warnings:\n");
            for w in &self.warnings {
                out.push_str(&format!("  ! {w}\n"));
            }
        }
        out.push_str(&format!("elapsed  {:.2} ms\n", self.elapsed_ms));
        out
    }
}

/// Group native libraries by ABI for callers that want a compact view.
pub fn abi_summary(t: &Triage) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for lib in &t.native_libs {
        *map.entry(lib.abi.clone()).or_insert(0) += 1;
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        assert!(analyse(Path::new("/definitely/not/here.apk")).is_err());
    }

    #[test]
    fn dex_scanner_reads_class_count_and_hints() {
        let mut fake = vec![0u8; 128];
        fake[0..4].copy_from_slice(b"dex\n");
        fake[4..8].copy_from_slice(b"035\0");
        fake[96..100].copy_from_slice(&42u32.to_le_bytes());
        let hint = b"Landroid/webkit/WebView;";
        fake.extend_from_slice(hint);
        let (classes, webview, compose, kotlin, react, unity) = scan_dex(&fake);
        assert_eq!(classes, 42);
        assert!(webview && !compose && !kotlin && !react && !unity);
    }
}
