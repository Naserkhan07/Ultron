//! `web_fetch` and `web_search`. Unlike QwenPaw, TLS certificates are always
//! checked, and no search account is ever registered on the user's behalf.

use std::{sync::LazyLock, time::Duration};

use futures_util::StreamExt;
use serde_json::{Value, json};

const SEARCH_URL: &str = "https://api.anysearch.com/v1/search";
const MAX_PAGE: usize = 3_000_000;

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        // The user approved one site, so a redirect elsewhere is not followed.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let from = attempt.previous().first().and_then(|u| u.host_str());
            if attempt.previous().len() <= 5 && from == attempt.url().host_str() {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .user_agent("Mozilla/5.0 (compatible; Ultron)")
        .build()
        .expect("web client")
});

/// A request error with its causes, which say what actually went wrong.
fn explain(error: reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut cause = std::error::Error::source(&error);
    while let Some(next) = cause {
        text.push_str(&format!(": {next}"));
        cause = next.source();
    }
    text
}

fn is_text(content_type: &str) -> bool {
    content_type.is_empty()
        || ["text/", "application/xhtml", "application/xml", "application/json"]
            .iter()
            .any(|kind| content_type.starts_with(kind))
}

/// What an address of a service gives back, as it is.
pub async fn raw(url: &str) -> Result<String, String> {
    let reply = HTTP.get(url).send().await.map_err(explain)?;
    if !reply.status().is_success() {
        return Err(format!("the site returned {}", reply.status()));
    }
    reply.text().await.map_err(explain)
}

pub async fn fetch(url: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(url.trim()).map_err(|_| "the URL is not valid".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http and https URLs can be fetched".into());
    }
    let response = HTTP.get(url).send().await.map_err(explain)?;
    let status = response.status();
    if status.is_redirection() {
        let to = response.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or("elsewhere");
        let to = response.url().join(to).map_or_else(|_| to.to_string(), |u| u.to_string());
        return Ok(format!("The page redirects to another site: {to}\nFetch that address if it is wanted."));
    }
    if !status.is_success() {
        return Err(format!("the site returned {status}"));
    }
    let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_lowercase();
    if !is_text(&kind) {
        return Err(format!("unsupported content type: {kind}"));
    }
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk.map_err(|e| e.to_string())?);
        if body.len() > MAX_PAGE {
            body.truncate(MAX_PAGE);
            break;
        }
    }
    let text = if kind.contains("html") {
        readable(&body)?
    } else {
        String::from_utf8_lossy(&body).into_owned()
    };
    Ok(if text.trim().is_empty() { "No content extracted from the page.".into() } else { text })
}

fn readable(html: &[u8]) -> Result<String, String> {
    html2text::from_read(html, 100).map_err(|e| format!("could not read the page: {e}"))
}

fn format_results(body: &Value) -> String {
    let results = body["data"]["results"].as_array().map_or(&[][..], Vec::as_slice);
    if results.is_empty() {
        return "No results found.".into();
    }
    results
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let field = |name: &str| r[name].as_str().unwrap_or_default();
            format!("[{}] {}\n    URL: {}\n    {}", i + 1, field("title"), field("url"),
                crate::context::clip(field("content"), 1_500))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub async fn search(query: &str) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("search_term is empty".into());
    }
    let response = HTTP.post(SEARCH_URL).json(&json!({"query": query, "max_results": 5})).send().await
        .map_err(explain)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("the free search service returned {status}; try again later"));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(format_results(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_pages_and_results_into_text() {
        let text = readable(b"<html><body><h1>Title</h1><script>bad()</script><p>Hello <b>world</b></p></body></html>").unwrap();
        assert!(text.contains("Title") && text.contains("Hello") && !text.contains("bad()"), "{text}");
        let found = format_results(&json!({"data": {"results": [{"title": "T", "url": "u", "content": "c"}]}}));
        assert_eq!(found, "[1] T\n    URL: u\n    c");
        assert_eq!(format_results(&json!({})), "No results found.");
    }
}
