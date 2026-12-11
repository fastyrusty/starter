//! `upload_media`: PNG, JPEG or WebP (sniffed from the bytes, not trusted from the name), at most
//! [`MAX_IMAGE_BYTES`], stored as-is in the site's media folder (the admin's `/media/<file>`,
//! served publicly) and recorded in the `media` table. No conversion, no outside storage.

use admin::Row;
use admin::util::{new_id, now};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use laravel::db::{self, Values, col};
use serde::Serialize;

use crate::ManagedState;
use crate::adapter::{List, has_table, int, page_of, stamp, text};
use crate::writes::{Actor, Done, Problem};

/// The limit of an upload (5 MB).
pub const MAX_IMAGE_BYTES: usize = 5 << 20;

/// An uploaded image (ui8kit/contract media.schema.json).
#[derive(Clone, Debug, Serialize)]
pub struct Media {
    pub id: String,
    pub url: String,
    pub mime: String,
    pub size: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt: String,
    /// Pixels, read from the file header on upload (absent for older uploads).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    pub markdown: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created_at: String,
}

/// PNG, JPEG and WebP: the extension and MIME type of `b` (`None` = not one of them).
pub(crate) fn image_type(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn snippet(alt: &str, url: &str) -> String {
    format!("![{}]({url})", alt.replace(']', ""))
}

/// Standard base64 of `bytes` (what `POST /media` takes in `data`).
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Standard or URL base64, with or without padding and a `data:...;base64,` prefix.
pub(crate) fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    let s = match s.find(";base64,") {
        Some(i) if s.starts_with("data:") => &s[i + ";base64,".len()..],
        _ => s,
    };
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD
        .decode(&s)
        .or_else(|_| STANDARD_NO_PAD.decode(&s))
        .or_else(|_| URL_SAFE.decode(&s))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&s))
        .ok()
}

impl ManagedState {
    /// Stores one image and answers its public URL and a Markdown snippet.
    pub(crate) async fn upload_media(
        &self,
        _who: &Actor,
        data: &[u8],
        name: &str,
        alt: &str,
    ) -> Done<Media> {
        if data.is_empty() {
            return Ok(Err(Problem::invalid("file", "the image is empty")));
        }
        if data.len() > MAX_IMAGE_BYTES {
            return Ok(Err(Problem::refused(
                413,
                "too_large",
                "an image is at most 5 MB",
                "file",
            )));
        }
        let Some((ext, mime)) = image_type(data) else {
            return Ok(Err(Problem::refused(
                415,
                "unsupported",
                "upload_media takes PNG, JPEG or WebP",
                "file",
            )));
        };
        let alt = alt.trim().to_owned();
        if alt.chars().count() > 255 {
            return Ok(Err(Problem::invalid(
                "alt",
                "alt is at most 255 characters",
            )));
        }
        let id = new_id();
        let file = format!("{}.{ext}", id.to_lowercase());
        let dir = admin::support::media_dir();
        std::fs::create_dir_all(&dir).map_err(|e| laravel::abort_with(500, e.to_string()))?;
        let path = dir.join(&file);
        std::fs::write(&path, data).map_err(|e| laravel::abort_with(500, e.to_string()))?;
        let url = format!("/media/{file}");
        let (width, height) = match admin::support::image_size(data) {
            Some((w, h)) => (Some(i64::from(w)), Some(i64::from(h))),
            None => (None, None),
        };
        let created_at = now();
        let name = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
        let name = if name.is_empty() || name == "." || name.len() > 200 {
            file.as_str()
        } else {
            name
        };
        let inserted = db::table("media")
            .insert(
                Values::new()
                    .set("id", id.clone())
                    .set("path", url.clone())
                    .set("original_name", name.to_owned())
                    .set("mime", mime)
                    .set("size", i64::try_from(data.len()).unwrap_or(i64::MAX))
                    .set("alt", alt.clone())
                    .set("width", width)
                    .set("height", height)
                    .set("created_at", created_at.clone()),
            )
            .await;
        if let Err(e) = inserted {
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        Ok(Ok(Media {
            id,
            markdown: snippet(&alt, &url),
            url,
            mime: mime.to_owned(),
            size: i64::try_from(data.len()).unwrap_or(i64::MAX),
            alt,
            width,
            height,
            created_at: stamp(&created_at),
        }))
    }

    /// `DELETE /media/{id}`: removes the file from the media folder and its row. Entries that
    /// still link to `/media/<file>` are not changed (the link then answers 404).
    pub(crate) async fn delete_media(&self, _who: &Actor, id: &str) -> Done<()> {
        if !has_table("media").await {
            return Ok(Err(Problem::not_found()));
        }
        let row: Option<Row> = db::table("media")
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        let Some(row) = row else {
            return Ok(Err(Problem::not_found()));
        };
        let path = text(&row.0, "path");
        if let Some(file) = path.strip_prefix("/media/")
            && !file.is_empty()
            && !file.contains(['/', '\\'])
            && !file.starts_with('.')
        {
            match std::fs::remove_file(admin::support::media_dir().join(file)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(laravel::abort_with(500, e.to_string())),
            }
        }
        db::table("media")
            .filter(col("id").eq(id.to_owned()))
            .delete()
            .await?;
        Ok(Ok(()))
    }

    /// The uploaded images, newest first (`q`: the file name or the alt contains).
    pub(crate) async fn media_of(
        &self,
        q: &str,
        page: usize,
        per_page: usize,
    ) -> laravel::Result<List<Media>> {
        if !has_table("media").await {
            return Ok(page_of(page, per_page, &Vec::<Media>::new()));
        }
        let rows: Vec<Row> = db::table("media")
            .order_by(col("created_at").desc())
            .order_by(col("id").desc())
            .get()
            .await?;
        let needle = q.trim().to_lowercase();
        let mut out = Vec::new();
        for r in &rows {
            let url = text(&r.0, "path");
            if !url.starts_with("/media/") {
                continue;
            }
            let (alt, name) = (text(&r.0, "alt"), text(&r.0, "original_name"));
            if !needle.is_empty() && !format!("{name} {alt}").to_lowercase().contains(&needle) {
                continue;
            }
            out.push(Media {
                id: text(&r.0, "id"),
                mime: text(&r.0, "mime"),
                size: int(&r.0, "size").unwrap_or(0),
                markdown: snippet(&alt, &url),
                width: int(&r.0, "width").filter(|w| *w > 0),
                height: int(&r.0, "height").filter(|h| *h > 0),
                created_at: stamp(&text(&r.0, "created_at")),
                alt,
                url,
            });
        }
        Ok(page_of(page, per_page, &out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_sniffed_from_the_bytes() {
        assert_eq!(
            image_type(b"\x89PNG\r\n\x1a\nrest").map(|t| t.0),
            Some("png")
        );
        assert_eq!(
            image_type(&[0xFF, 0xD8, 0xFF, 0xE0]).map(|t| t.0),
            Some("jpg")
        );
        assert_eq!(
            image_type(b"RIFF\0\0\0\0WEBPVP8 ").map(|t| t.0),
            Some("webp")
        );
        assert_eq!(image_type(b"GIF89a"), None);
        assert_eq!(image_type(b"<svg>"), None);
    }

    #[test]
    fn base64_takes_the_common_forms() {
        assert_eq!(decode_base64("aGk=").as_deref(), Some(&b"hi"[..]));
        assert_eq!(decode_base64("aGk").as_deref(), Some(&b"hi"[..]));
        assert_eq!(
            decode_base64("data:image/png;base64,aGk=").as_deref(),
            Some(&b"hi"[..])
        );
        assert!(decode_base64("not base64!!").is_none());
    }
}
