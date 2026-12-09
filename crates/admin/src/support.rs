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
