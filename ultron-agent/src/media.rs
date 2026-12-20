//! Files and images attached to messages. They are kept in `<data-dir>/media`,
//! and nothing outside that folder is ever served or sent to a model.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path as Address},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
};

pub const MAX_UPLOAD: usize = 25 * 1024 * 1024;
/// Larger pictures are refused by the providers.
const MAX_IMAGE: u64 = 5 * 1024 * 1024;
const IMAGE_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff"];

pub struct Media {
    pub dir: PathBuf,
}

fn ending(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// The picture type, going by the first bytes rather than the name.
pub fn picture_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Only types a browser shows without running anything in them.
fn shown_as(path: &Path) -> Option<&'static str> {
    Some(match ending(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => return None,
    })
}

fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = name.chars()
        .map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' })
        .collect();
    // Keep the end, where the extension is.
    let skip = clean.chars().count().saturating_sub(80);
    let short: String = clean.chars().skip(skip).collect();
    let short = short.trim().trim_end_matches('.');
    if short.is_empty() { "file".into() } else { short.into() }
}

impl Media {
    /// `raw` as a file of ours, or nothing.
    fn owned(&self, raw: &str) -> Option<PathBuf> {
        let file = std::fs::canonicalize(raw).ok()?;
        let dir = std::fs::canonicalize(&self.dir).ok()?;
        (file.starts_with(dir) && file.is_file()).then_some(file)
    }

    /// The attachments of a message from the page, in the form they are saved.
    pub fn attachments(&self, content: &Value) -> Vec<Value> {
        let mut found = Vec::new();
        for part in content.as_array().into_iter().flatten() {
            let kind = part["type"].as_str().unwrap_or_default();
            let key = match kind {
                "image" => "image_url",
                "video" => "video_url",
                "audio" => "data",
                "file" => "file_url",
                _ => continue,
            };
            let Some(path) = part[key].as_str().filter(|p| self.owned(p).is_some()) else { continue };
            // The saved name starts with a random id and an underscore.
            let stored = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("file");
            let name = stored.split_once('_').map_or(stored, |(_, name)| name);
            let mut saved = json!({"type": kind, "filename": name, "file_name": name, "object": "content",
                                   "status": "completed", "delta": false, "index": null, "msg_id": null});
            saved[key] = json!(path);
            found.push(saved);
        }
        found
    }

    async fn save(&self, name: &str, data: &[u8]) -> Result<(PathBuf, String), &'static str> {
        let name = safe_name(name);
        if IMAGE_ENDINGS.contains(&ending(Path::new(&name)).as_str())
            && picture_type(data).is_none()
            && !data.starts_with(b"BM")
            && !data.starts_with(b"II")
            && !data.starts_with(b"MM")
        {
            return Err("The image is damaged or unsupported");
        }
        let path = self.dir.join(format!("{}_{name}", uuid::Uuid::new_v4().simple()));
        tokio::fs::create_dir_all(&self.dir).await.map_err(|_| "Could not save the file")?;
        tokio::fs::write(&path, data).await.map_err(|_| "Could not save the file")?;
        Ok((path, name))
    }
}

/// Where an attachment is, whatever its type.
pub fn location(part: &Value) -> Option<&str> {
    ["image_url", "video_url", "data", "file_url"].iter().find_map(|key| part[*key].as_str())
}

/// What the model is told about an attachment.
pub fn note(part: &Value) -> Option<String> {
    let path = location(part)?;
    if part["screen"] == true {
        return Some(format!("Screen capture, saved at {path}"));
    }
    let name = part["filename"].as_str().unwrap_or("file");
    let mut note = format!("User uploaded a file \"{name}\", downloaded to {path}");
    if let Some(heard) = part["transcript"].as_str() {
        note.push_str(&format!("\nWhat is said in it: {heard}"));
    }
    Some(note)
}

async fn picture(path: &str) -> Option<String> {
    let size = tokio::fs::metadata(path).await.ok()?.len();
    if size > MAX_IMAGE {
        return None;
    }
    let data = tokio::fs::read(path).await.ok()?;
    Some(format!("data:{};base64,{}", picture_type(&data)?, STANDARD.encode(&data)))
}

pub fn has_pictures(messages: &[Value]) -> bool {
    messages.iter().filter_map(|m| m["content"].as_array()).flatten().any(|part| part["type"] == "image_url")
}

/// Put the pictures into a request, or leave only the text for a model that
/// cannot see. Until now they are named by path, to keep saved sizes small.
pub async fn inline(messages: &mut [Value], vision: bool) {
    for message in messages {
        let Some(parts) = message["content"].as_array() else { continue };
        let mut content = Vec::new();
        let mut text = String::new();
        for part in parts {
            if part["type"] == "image_url" {
                let path = part["image_url"]["url"].as_str().unwrap_or_default();
                if let Some(url) = picture(path).await.filter(|_| vision) {
                    content.push(json!({"type": "image_url", "image_url": {"url": url}}));
                }
            } else {
                text = part["text"].as_str().unwrap_or_default().to_string();
            }
        }
        message["content"] = if content.is_empty() {
            json!(text)
        } else {
            content.insert(0, json!({"type": "text", "text": text}));
            json!(content)
        };
    }
}

async fn upload(state: AppState, mut form: Multipart) -> Response {
    while let Ok(Some(field)) = form.next_field().await {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("file").to_string();
        let Ok(data) = field.bytes().await else {
            return fail(StatusCode::PAYLOAD_TOO_LARGE, "The file is too large (25 MB at most)");
        };
        return match state.0.media.save(&name, &data).await {
            Ok((path, name)) => Json(json!({"url": path, "file_name": name, "size": data.len()})).into_response(),
            Err(why) => fail(StatusCode::BAD_REQUEST, why),
        };
    }
    fail(StatusCode::BAD_REQUEST, "No file was sent")
}

async fn preview(state: AppState, Address(wanted): Address<String>) -> Response {
    let Some(path) = state.0.media.owned(wanted.trim_start_matches('/')) else {
        return fail(StatusCode::NOT_FOUND, "Not found");
    };
    let Ok(data) = tokio::fs::read(&path).await else {
        return fail(StatusCode::NOT_FOUND, "Not found");
    };
    let kind = shown_as(&path);
    (
        [
            (header::CONTENT_TYPE, kind.unwrap_or("application/octet-stream")),
            (header::CONTENT_DISPOSITION, if kind.is_some() { "inline" } else { "attachment" }),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        data,
    )
        .into_response()
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/console/upload", post(upload).layer(DefaultBodyLimit::max(MAX_UPLOAD + 64 * 1024)))
        .route("/files/preview/{*path}", get(preview))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_to_its_own_folder() {
        let root = std::env::temp_dir().join(format!("ultron-media-{}", uuid::Uuid::new_v4()));
        let media = Media { dir: root.join("media") };
        let (path, name) = media.save("..\\..\\a<b>.txt", b"hello").await.unwrap();
        assert_eq!(name, "a_b_.txt");
        std::fs::write(root.join("secret.txt"), "key").unwrap();
        let content = json!([
            {"type": "file", "file_url": path},
            {"type": "file", "file_url": root.join("secret.txt")},
            {"type": "file", "file_url": media.dir.join("..").join("secret.txt")},
        ]);
        let found = media.attachments(&content);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["filename"], "a_b_.txt");
        assert!(media.save("x.png", b"not a picture").await.is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn drops_pictures_for_a_model_that_cannot_see() {
        let mut messages = vec![json!({"role": "user", "content": [
            {"type": "text", "text": "look"}, {"type": "image_url", "image_url": {"url": "missing.png"}}]})];
        inline(&mut messages, false).await;
        assert_eq!(messages[0]["content"], "look");
    }
}
