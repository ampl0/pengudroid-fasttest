//! Minimal read-only ZIP reader for APK inspection.
//!
//! Only what APK triage needs: the central directory, stored and deflated
//! entries. No dependency on `zip`/`unzip`, so `pengux triage` works in a bare
//! container before any app or runtime is installed.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub local_offset: u64,
}

pub struct ZipArchive {
    data: Vec<u8>,
    entries: BTreeMap<String, Entry>,
}

const EOCD_SIG: u32 = 0x0605_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;
/// Refuse to inflate anything larger than 512 MiB from an untrusted APK.
const MAX_ENTRY: usize = 512 * 1024 * 1024;

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

impl ZipArchive {
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Self::from_bytes(data)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < 22 {
            return Err("not a ZIP archive (too short)".into());
        }
        // The EOCD record is at the end, optionally followed by a comment
        // (at most 65535 bytes). Scan backwards for its signature.
        let scan_from = data.len().saturating_sub(22 + 65535);
        let mut eocd = None;
        for pos in (scan_from..=data.len() - 22).rev() {
            if u32_at(&data, pos) == Some(EOCD_SIG) {
                let comment_len = u16_at(&data, pos + 20).unwrap_or(0) as usize;
                if pos + 22 + comment_len == data.len() {
                    eocd = Some(pos);
                    break;
                }
            }
        }
        let eocd = eocd.ok_or_else(|| "not a ZIP archive (no end-of-central-directory)".to_string())?;
        let total = u16_at(&data, eocd + 10).unwrap_or(0) as usize;
        let cd_offset = u32_at(&data, eocd + 16).ok_or("truncated ZIP directory")? as usize;
        if cd_offset >= data.len() {
            return Err("ZIP central directory offset is out of range".into());
        }
        let mut entries = BTreeMap::new();
        let mut p = cd_offset;
        for _ in 0..total {
            if u32_at(&data, p) != Some(CENTRAL_SIG) {
                return Err(format!("bad ZIP central directory header at offset {p}"));
            }
            let method = u16_at(&data, p + 10).ok_or("truncated central directory")?;
            let crc32 = u32_at(&data, p + 16).unwrap_or(0);
            let compressed_size = u32_at(&data, p + 20).unwrap_or(0) as u64;
            let uncompressed_size = u32_at(&data, p + 24).unwrap_or(0) as u64;
            let name_len = u16_at(&data, p + 28).unwrap_or(0) as usize;
            let extra_len = u16_at(&data, p + 30).unwrap_or(0) as usize;
            let comment_len = u16_at(&data, p + 32).unwrap_or(0) as usize;
            let local_offset = u32_at(&data, p + 42).unwrap_or(0) as u64;
            let name_bytes = data
                .get(p + 46..p + 46 + name_len)
                .ok_or("truncated central directory name")?;
            let name = String::from_utf8_lossy(name_bytes).into_owned();
            entries.insert(
                name.clone(),
                Entry { name, method, crc32, compressed_size, uncompressed_size, local_offset },
            );
            p = p
                .checked_add(46 + name_len + extra_len + comment_len)
                .ok_or("ZIP directory overflow")?;
        }
        Ok(ZipArchive { data, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let entry = self.entries.get(name).ok_or_else(|| format!("missing archive entry {name}"))?;
        self.read_entry(entry)
    }

    pub fn read_entry(&self, entry: &Entry) -> Result<Vec<u8>, String> {
        let off = entry.local_offset as usize;
        if u32_at(&self.data, off) != Some(LOCAL_SIG) {
            return Err(format!("bad local header for {}", entry.name));
        }
        let name_len = u16_at(&self.data, off + 26).ok_or("truncated local header")? as usize;
        let extra_len = u16_at(&self.data, off + 28).ok_or("truncated local header")? as usize;
        let start = off + 30 + name_len + extra_len;
        let size = entry.compressed_size as usize;
        let raw = self
            .data
            .get(start..start.checked_add(size).ok_or("entry size overflow")?)
            .ok_or_else(|| format!("truncated archive entry {}", entry.name))?;
        let out = match entry.method {
            0 => raw.to_vec(),
            8 => {
                let limit = (entry.uncompressed_size as usize).min(MAX_ENTRY);
                miniz_oxide::inflate::decompress_to_vec_with_limit(raw, limit)
                    .map_err(|e| format!("cannot inflate {}: {e:?}", entry.name))?
            }
            other => return Err(format!("unsupported compression method {other} for {}", entry.name)),
        };
        if out.len() > MAX_ENTRY {
            return Err(format!("{} exceeds the {MAX_ENTRY}-byte inspection limit", entry.name));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_zip() {
        assert!(ZipArchive::from_bytes(b"not a zip at all, definitely not".to_vec()).is_err());
        assert!(ZipArchive::from_bytes(vec![]).is_err());
    }
}
