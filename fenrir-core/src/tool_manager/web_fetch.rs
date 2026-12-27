use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::tool_manager::helpers::get_param;
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};

pub const WEB_FETCH_TOOL_NAME: &str = "web_fetch";

const REQUEST_TIMEOUT_SECS: u64 = 30;
const MAX_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024;
const USER_AGENT: &str = "fenrir";

pub struct WebFetchTool;

#[async_trait::async_trait]
impl Tool for WebFetchTool {
  fn name(&self) -> &str {
    return WEB_FETCH_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Fetch a web page and return its readable content as text.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "url": {
          "type": "string",
          "description": "URL to fetch, for example 'https://example.com'"
        }
      },
      "required": ["url"],
    });
  }

  fn is_read_only(&self) -> bool {
    return true;
  }

  async fn execute(
    &self,
    params: ToolParams,
    _context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let url = get_param::<String>(&params, WEB_FETCH_TOOL_NAME, "url")?;
    let response = fetch_url(&url).await?;
    return Ok(format!("Fetched {url}\n\n{response}"));
  }
}

async fn fetch_url(url: &str) -> Result<String> {
  let client = reqwest::Client::builder()
    .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
    .build()
    .context("Failed to create the web_fetch HTTP client")?;
  let response = client
    .get(url)
    .header("User-Agent", USER_AGENT)
    .send()
    .await
    .with_context(|| format!("Failed to fetch {url}"))?;

  let status = response.status();
  if !status.is_success() {
    bail!("{url} returned {status}");
  }
  let is_content_html = is_content_html(&response)?;

  let body = response
    .bytes()
    .await
    .context("Failed to read the web_fetch response body")?;
  if body.len() as u64 > MAX_DOWNLOAD_BYTES {
    bail!("Response exceeds the {MAX_DOWNLOAD_BYTES} byte download limit");
  }
  let content = extract_content(&body, is_content_html)?;
  return Ok(content);
}

fn is_content_html(response: &reqwest::Response) -> Result<bool> {
  let mime = response
    .headers()
    .get(reqwest::header::CONTENT_TYPE)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.split(';').next())
    .map(|value| value.trim().to_ascii_lowercase());
  let Some(mime) = mime else {
    bail!("Response has no Content-Type header");
  };
  let is_html = mime == "text/html" || mime == "application/xhtml+xml";
  let readable = is_html
    || mime.starts_with("text/")
    || mime == "application/xml"
    || mime == "application/json";
  if !readable {
    bail!("Unsupported Content-Type '{mime}': web_fetch reads text pages only");
  }
  return Ok(is_html);
}

fn extract_content(body: &[u8], is_html: bool) -> Result<String> {
  let text = String::from_utf8_lossy(body);
  let content = if is_html {
    let converter = htmd::HtmlToMarkdown::builder()
      .skip_tags(vec![
        "script", "style", "noscript", "iframe", "svg", "nav", "footer",
        "header", "aside",
      ])
      .build();
    converter
      .convert(text.as_ref())
      .context("Failed to convert the page to Markdown")?
  } else {
    text.to_string()
  };
  let trimmed = content.trim();
  if trimmed.is_empty() {
    bail!("The page has no readable content");
  }
  return Ok(trimmed.to_string());
}
