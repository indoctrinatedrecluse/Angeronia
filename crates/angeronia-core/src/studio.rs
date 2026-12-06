use crate::logging::truncate_bounded;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const MAX_HTTP_BODY_CHARS: usize = 32_768;

#[derive(Debug, Clone, Deserialize)]
pub struct CourierRequest {
    pub method: String,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CourierResponse {
    pub status: u16,
    pub status_text: String,
    pub duration_ms: u128,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Executes a real HTTP request for The Courier REST Client extension.
pub async fn send_courier_request(req: CourierRequest) -> Result<CourierResponse, String> {
    let trimmed_url = req.url.trim();
    if !trimmed_url.starts_with("http://") && !trimmed_url.starts_with("https://") {
        return Err("URL must start with http:// or https://".to_string());
    }

    let method = reqwest::Method::from_bytes(req.method.trim().to_uppercase().as_bytes())
        .map_err(|_| format!("Unsupported HTTP method: {}", req.method))?;

    let client = Client::builder()
        .user_agent("Angeronia-Courier/0.1.0")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let mut builder = client.request(method, trimmed_url);
    for (k, v) in &req.headers {
        if !k.trim().is_empty() {
            builder = builder.header(k.trim(), v.trim());
        }
    }
    if let Some(body) = req.body
        && !body.is_empty()
    {
        builder = builder.body(body);
    }

    let start = Instant::now();
    let resp = builder
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;
    let elapsed = start.elapsed().as_millis();

    let status = resp.status().as_u16();
    let status_text = resp.status().canonical_reason().unwrap_or("").to_string();
    let headers = resp
        .headers()
        .iter()
        .take(30)
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("<binary>").to_string()))
        .collect();

    let raw_body = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading response body: {e}"))?;

    // Pretty-print JSON automatically if valid
    let formatted_body = if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&raw_body)
    {
        serde_json::to_string_pretty(&json_val).unwrap_or(raw_body)
    } else {
        raw_body
    };

    Ok(CourierResponse {
        status,
        status_text,
        duration_ms: elapsed,
        headers,
        body: truncate_bounded(&formatted_body, MAX_HTTP_BODY_CHARS),
    })
}

/// Validates and pretty-prints JSON or TOML for The Alchemist Workbench extension.
pub fn format_structured_text(kind: &str, input: &str, minify: bool) -> Result<String, String> {
    match kind {
        "json" => {
            let val: serde_json::Value =
                serde_json::from_str(input).map_err(|e| format!("Invalid JSON: {e}"))?;
            if minify {
                serde_json::to_string(&val).map_err(|e| format!("JSON encode error: {e}"))
            } else {
                serde_json::to_string_pretty(&val).map_err(|e| format!("JSON encode error: {e}"))
            }
        }
        "toml" => {
            let doc: toml_edit::DocumentMut =
                input.parse().map_err(|e| format!("Invalid TOML: {e}"))?;
            Ok(doc.to_string())
        }
        _ => Err(format!("Unsupported format kind: {kind}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_json_and_toml_cleanly() {
        let pretty = format_structured_text("json", r#"{"a":1,"b":[2,3]}"#, false).unwrap();
        assert!(pretty.contains('\n'));
        let mini = format_structured_text("json", &pretty, true).unwrap();
        assert_eq!(mini, r#"{"a":1,"b":[2,3]}"#);

        let toml_out =
            format_structured_text("toml", "[package]\nname = \"demo\"\n", false).unwrap();
        assert!(toml_out.contains("name = \"demo\""));
    }
}
