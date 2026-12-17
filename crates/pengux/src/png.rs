//! Minimal PPM (P6) → PNG converter used for agent screenshots.
//!
//! The gleshim already writes binary PPM frames (`PENGUDROID_DUMP_FRAME`).
//! Agents and chat UIs expect PNG, and requiring ImageMagick just to look at a
//! frame is an avoidable dependency in a fresh container. This encoder writes
//! an 8-bit RGB PNG using the workspace's existing `miniz_oxide` zlib
//! compressor; no unsafe, no image crate.

use miniz_oxide::deflate::compress_to_vec_zlib;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpmImage {
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGB8 pixels, `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// Parse a binary P6 PPM. Handles `#` comments in the header and arbitrary
/// whitespace between the header tokens, as the Netpbm format allows.
pub fn parse_ppm(data: &[u8]) -> Result<PpmImage, String> {
    fn token<'a>(data: &'a [u8], pos: &mut usize) -> Result<&'a [u8], String> {
        loop {
            while *pos < data.len() && data[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if *pos < data.len() && data[*pos] == b'#' {
                while *pos < data.len() && data[*pos] != b'\n' {
                    *pos += 1;
                }
                continue;
            }
            break;
        }
        let start = *pos;
        while *pos < data.len() && !data[*pos].is_ascii_whitespace() && data[*pos] != b'#' {
            *pos += 1;
        }
        if start == *pos {
            return Err("unexpected end of PPM header".into());
        }
        Ok(&data[start..*pos])
    }
    let mut pos = 0;
    let magic = token(data, &mut pos)?;
    if magic != b"P6" {
        return Err(format!("unsupported PPM magic {:?} (only P6 is supported)", String::from_utf8_lossy(magic)));
    }
    let width: u32 = std::str::from_utf8(token(data, &mut pos)?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("invalid PPM width")?;
    let height: u32 = std::str::from_utf8(token(data, &mut pos)?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("invalid PPM height")?;
    let maxval: u32 = std::str::from_utf8(token(data, &mut pos)?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("invalid PPM maxval")?;
    if maxval != 255 {
        return Err(format!("unsupported PPM maxval {maxval} (only 255 is supported)"));
    }
    // Exactly one whitespace byte separates maxval from the raster.
    if pos >= data.len() || !data[pos].is_ascii_whitespace() {
        return Err("missing whitespace after PPM maxval".into());
    }
    pos += 1;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or("PPM dimensions overflow")?;
    let rgb = data.get(pos..pos + expected).ok_or_else(|| {
        format!(
            "PPM raster truncated: need {expected} bytes, have {}",
            data.len().saturating_sub(pos)
        )
    })?;
    Ok(PpmImage { width, height, rgb: rgb.to_vec() })
}

fn crc32(data: &[u8]) -> u32 {
    // Table-less CRC-32 (IEEE). Frames are ~100 KB compressed, so the simple
    // bitwise loop is plenty fast and keeps the code tiny.
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let mut crc_input = Vec::with_capacity(4 + payload.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// Encode an RGB8 raster as a PNG (filter type 0 per scanline).
pub fn encode_rgb(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("PNG dimensions must be non-zero".into());
    }
    let row_bytes = width as usize * 3;
    let expected = row_bytes * height as usize;
    if rgb.len() != expected {
        return Err(format!("RGB buffer is {} bytes, expected {expected}", rgb.len()));
    }
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for row in rgb.chunks_exact(row_bytes) {
        raw.push(0); // filter: None
        raw.extend_from_slice(row);
    }
    let compressed = compress_to_vec_zlib(&raw, 6);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB, deflate, adaptive, no interlace
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &compressed);
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

pub fn ppm_to_png(data: &[u8]) -> Result<Vec<u8>, String> {
    let img = parse_ppm(data)?;
    encode_rgb(img.width, img.height, &img.rgb)
}

/// Minimal PNG header reader used by tests and summaries.
pub fn png_info(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[0..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_a_tiny_ppm_header_with_comment() {
        let mut ppm = b"P6\n# comment\n2 2\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let img = parse_ppm(&ppm).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        let png = encode_rgb(img.width, img.height, &img.rgb).unwrap();
        assert_eq!(png_info(&png), Some((2, 2)));
        assert_eq!(&png[12..16], b"IHDR");
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }

    #[test]
    fn rejects_truncated_and_wrong_magic() {
        assert!(parse_ppm(b"P3\n1 1\n255\n0 0 0").is_err());
        assert!(parse_ppm(b"P6\n2 2\n255\nshort").is_err());
        assert!(parse_ppm(b"P6\n1 1\n65535\nxx").is_err());
    }

    #[test]
    fn crc32_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
