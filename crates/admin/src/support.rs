//! Helpers every build needs, with or without the panel (`headless`): the media folder and
//! its public route, and query-string decoding. The managed API, the presets and the panel use
//! them; nothing here renders a view.

use laravel::prelude::*;

/// The public routes of the admin core: `GET /media/{file}` serves uploads (the panel's media
/// library and `POST /api/v1/media`). Registered by [`crate::AdminCore`] in every build.
pub fn routes(route: &mut Router) {
    route.get("/media/{file}", media_file);
}

/// Decoded `?key=value` pairs of the request, in order.
pub fn query_pairs(request: &Request) -> Vec<(String, String)> {
    request
        .uri()
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (urldecode(k), urldecode(v))
        })
        .collect()
}

/// Percent-decode a query component (`+` is a space).
pub fn urldecode(text: &str) -> String {
    let bytes = text.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where uploads live: `$APP_DATA_DIR/media` (default `storage/app/media`).
pub fn media_dir() -> std::path::PathBuf {
    let base = std::env::var("APP_DATA_DIR").unwrap_or_else(|_| "storage/app".into());
    std::path::Path::new(&base).join("media")
}

/// `GET /media/{file}`: serve an uploaded file.
pub async fn media_file(Params(file): Params<String>) -> laravel::Result<laravel::http::File> {
    let ok = !file.is_empty()
        && file.len() < 64
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !file.starts_with('.');
    if !ok {
        return Err(laravel::abort_with(404, "Not found."));
    }
    let path = media_dir().join(&file);
    let path = std::path::absolute(&path).unwrap_or(path);
    Ok(laravel::http::File::new(path))
}

/// The pixel size `(width, height)` of a PNG, JPEG or WebP image, read from its header (no
/// decoding); `None` for anything else or a header that is cut short. Uploads store it as the
/// `media` row's `width` and `height` (ui8kit/contract media.schema.json). The Go twin is
/// `admin.ImageSize` in `internal/admin/support.go`.
#[must_use]
pub fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    let be16 = |i: usize| Some(u32::from(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?])));
    let le16 = |i: usize| Some(u32::from(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?])));
    let le24 = |i: usize| {
        Some(
            u32::from(*b.get(i)?)
                | u32::from(*b.get(i + 1)?) << 8
                | u32::from(*b.get(i + 2)?) << 16,
        )
    };
    let be32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let size = if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16) == Some(b"IHDR") {
        (be32(16)?, be32(20)?)
    } else if b.starts_with(&[0xFF, 0xD8]) {
        jpeg_size(b, be16)?
    } else if b.len() >= 30 && b.get(0..4) == Some(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        match b.get(12..16)? {
            b"VP8 " if b.get(23..26) == Some(&[0x9D, 0x01, 0x2A]) => {
                (le16(26)? & 0x3FFF, le16(28)? & 0x3FFF)
            }
            b"VP8L" if b.get(20) == Some(&0x2F) => {
                let bits = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
                ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)
            }
            b"VP8X" => (le24(24)? + 1, le24(27)? + 1),
            _ => return None,
        }
    } else {
        return None;
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// Walks the JPEG markers to the first start-of-frame (SOF0..SOF15 but DHT, JPG and DAC).
fn jpeg_size(b: &[u8], be16: impl Fn(usize) -> Option<u32>) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 3 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0x01 || (0xD0..=0xD9).contains(&marker) {
            i += 2;
            continue;
        }
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            return Some((be16(i + 7)?, be16(i + 5)?));
        }
        i += 2 + usize::try_from(be16(i + 2)?).ok()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::image_size;

    #[test]
    fn image_sizes_come_from_the_header() {
        let png = [
            &b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..],
            &[0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0, 0, 0],
        ]
        .concat();
        assert_eq!(image_size(&png), Some((3, 2)));
        // JPEG: SOI, an APP0 segment, then SOF0 with height 480 and width 640.
        let jpeg = [
            &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00][..],
            &[0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0xE0, 0x02, 0x80, 0x03],
        ]
        .concat();
        assert_eq!(image_size(&jpeg), Some((640, 480)));
        let mut vp8x = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        vp8x.extend([0x3F, 0x01, 0x00, 0xC7, 0x00, 0x00]);
        assert_eq!(image_size(&vp8x), Some((320, 200)));
        let mut vp8l = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f".to_vec();
        // width 16 (15 in 14 bits), height 9 (8 in the next 14 bits)
        let bits: u32 = 15 | (8 << 14);
        vp8l.extend(bits.to_le_bytes());
        vp8l.extend([0; 8]);
        assert_eq!(image_size(&vp8l), Some((16, 9)));
        let mut vp8 = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
        vp8.extend([0x64, 0x00, 0x32, 0x00, 0, 0]);
        assert_eq!(image_size(&vp8), Some((100, 50)));
        assert_eq!(image_size(b"GIF89a"), None);
        assert_eq!(image_size(&png[..18]), None);
        assert_eq!(image_size(&[0xFF, 0xD8, 0xFF]), None);
    }
}
