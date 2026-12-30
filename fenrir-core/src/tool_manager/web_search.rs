use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use crate::tool_manager::cache::ToolCache;
use crate::tool_manager::helpers::get_param;
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};

pub const WEB_SEARCH_TOOL_NAME: &str = "web_search";

const REQUEST_TIMEOUT_SECS: u64 = 30;
const MAX_RESULTS: usize = 10;
const ACTION_SEARCH: &str = "search";
const ACTION_ENGINES: &str = "engines";
const ENABLED_ENGINES_HEADER: &str = "Enabled search engines:";
const NO_ENGINES: &str = "No enabled search engines found.";

pub struct WebSearchTool {
  base_url: String,
  cache: ToolCache<String, String>,
}

impl WebSearchTool {
  pub fn new(base_url: String) -> Self {
    return Self {
      base_url,
      cache: ToolCache::new(),
    };
  }
}

pub fn approval_message(params: &ToolParams) -> String {
  let action = params
    .get("action")
    .map(String::as_str)
    .map(str::trim)
    .unwrap_or("");
  if action == ACTION_ENGINES {
    return "List the available search engines".to_string();
  }
  let query = params
    .get("query")
    .map(String::as_str)
    .map(str::trim)
    .unwrap_or("");
  if action == ACTION_SEARCH && !query.is_empty() {
    return format!("Search the web: \"{query}\"");
  }
  if action.is_empty() {
    return "Run the web_search tool".to_string();
  }
  return format!("Run web_search with action '{action}'");
}

#[derive(Deserialize)]
struct SearchResponse {
  #[serde(default)]
  answers: Vec<String>,
  #[serde(default)]
  results: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
  #[serde(default)]
  title: String,
  #[serde(default)]
  url: String,
  #[serde(default)]
  content: String,
}

#[derive(Deserialize)]
struct ConfigResponse {
  #[serde(default)]
  engines: Vec<EngineConfig>,
}

#[derive(Deserialize)]
struct EngineConfig {
  #[serde(default)]
  name: String,
  #[serde(default)]
  shortcut: Option<String>,
  #[serde(default)]
  enabled: bool,
}

struct Engine {
  name: String,
  shortcut: Option<String>,
}

#[async_trait::async_trait]
impl Tool for WebSearchTool {
  fn name(&self) -> &str {
    return WEB_SEARCH_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Search the web with SearXNG, or list the enabled search engines and their bang shortcuts. Use action 'engines' to discover the available shortcuts, then include them in a search query.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "action": {
          "type": "string",
          "enum": ["search", "engines"],
          "description": "'search' runs a web search. 'engines' lists the enabled search engines and their bang shortcuts."
        },
        "query": {
          "type": "string",
          "description": "Search query. Required for action 'search'. Include bangs from action 'engines' to target engines, for example '!gh rust'."
        }
      },
      "required": ["action"],
    });
  }

  fn is_read_only(&self) -> bool {
    return true;
  }

  fn reset_cache(&self) {
    self.cache.clear();
  }

  async fn execute(
    &self,
    params: ToolParams,
    _context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let action = get_param::<String>(&params, WEB_SEARCH_TOOL_NAME, "action")?;
    return match action.trim() {
      ACTION_SEARCH => self.search(&params).await,
      ACTION_ENGINES => self.list_engines().await,
      other => bail!(
        "Invalid action '{other}' for tool 'web_search'; expected 'search' or 'engines'"
      ),
    };
  }
}

impl WebSearchTool {
  async fn search(&self, params: &ToolParams) -> Result<String> {
    let query = get_param::<String>(params, WEB_SEARCH_TOOL_NAME, "query")?;
    let query = query.trim();
    if query.is_empty() {
      bail!("Parameter 'query' for tool 'web_search' must not be empty");
    }
    let key = query.to_string();
    if let Some(cached) = self.cache.get(&key) {
      return Ok(cached);
    }
    let response = self.fetch_search(query).await?;
    let result = format_search_response(query, response);
    self.cache.insert(key, result.clone());
    return Ok(result);
  }

  async fn list_engines(&self) -> Result<String> {
    let engines = self.fetch_engines().await?;
    return Ok(format_engines(&engines));
  }

  fn endpoint(&self, path: &str) -> Result<reqwest::Url> {
    let base_url = self.base_url.trim();
    let mut url = reqwest::Url::parse(base_url)
      .context("web_search.base_url is not a valid URL")?;
    url.set_query(None);
    url.set_fragment(None);
    {
      let mut segments = url.path_segments_mut().map_err(|_| {
        anyhow!("web_search.base_url must be a hierarchical URL")
      })?;
      segments.pop_if_empty().push(path);
    }
    return Ok(url);
  }

  async fn get_body(&self, url: reqwest::Url) -> Result<String> {
    let client = reqwest::Client::builder()
      .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
      .build()
      .context("Failed to create the web_search HTTP client")?;
    let response = client
      .get(url.clone())
      .header("User-Agent", "fenrir")
      .send()
      .await
      .with_context(|| format!("Failed to query SearXNG at {url}"))?;
    let status = response.status();
    let body = response
      .text()
      .await
      .context("Failed to read the SearXNG response body")?;
    if !status.is_success() {
      bail!("SearXNG returned {status}: {}", body.trim());
    }
    return Ok(body);
  }

  async fn fetch_search(&self, query: &str) -> Result<SearchResponse> {
    let mut url = self.endpoint("search")?;
    url
      .query_pairs_mut()
      .append_pair("q", query)
      .append_pair("format", "json");
    let body = self.get_body(url).await?;
    return serde_json::from_str(&body).context(
      "Failed to decode the SearXNG search response; ensure the SearXNG server allows the JSON format",
    );
  }

  async fn fetch_engines(&self) -> Result<Vec<Engine>> {
    let url = self.endpoint("config")?;
    let body = self.get_body(url).await?;
    let response: ConfigResponse = serde_json::from_str(&body)
      .context("Failed to decode the SearXNG config response")?;
    let mut engines: Vec<Engine> = response
      .engines
      .into_iter()
      .filter_map(engine_from_config)
      .collect();
    engines.sort_by(|a, b| a.name.cmp(&b.name));
    engines.dedup_by(|a, b| a.name == b.name);
    return Ok(engines);
  }
}

fn engine_from_config(engine: EngineConfig) -> Option<Engine> {
  if !engine.enabled {
    return None;
  }
  let name = engine.name.trim();
  if name.is_empty() {
    return None;
  }
  let shortcut = engine
    .shortcut
    .as_deref()
    .map(str::trim)
    .filter(|shortcut| !shortcut.is_empty())
    .map(ToOwned::to_owned);
  return Some(Engine {
    name: name.to_string(),
    shortcut,
  });
}

fn format_engines(engines: &[Engine]) -> String {
  if engines.is_empty() {
    return NO_ENGINES.to_string();
  }
  let mut lines = vec![ENABLED_ENGINES_HEADER.to_string()];
  for engine in engines {
    match &engine.shortcut {
      Some(shortcut) => {
        lines.push(format!("{} (!{shortcut})", engine.name));
      }
      None => lines.push(engine.name.clone()),
    }
  }
  return lines.join("\n");
}

fn format_search_response(query: &str, response: SearchResponse) -> String {
  let mut parts: Vec<String> = Vec::new();
  let answers: Vec<String> = response
    .answers
    .iter()
    .map(|answer| normalize_whitespace(answer))
    .filter(|answer| !answer.is_empty())
    .collect();
  if !answers.is_empty() {
    let lines = answers
      .iter()
      .map(|answer| format!("- {answer}"))
      .collect::<Vec<_>>()
      .join("\n");
    parts.push(format!("Answers:\n{lines}"));
  }

  let results: Vec<&SearchResult> = response
    .results
    .iter()
    .filter(|result| {
      !result.title.trim().is_empty() || !result.url.trim().is_empty()
    })
    .take(MAX_RESULTS)
    .collect();
  if !results.is_empty() {
    let blocks = results
      .iter()
      .enumerate()
      .map(|(index, result)| format_result(index + 1, result))
      .collect::<Vec<_>>();
    parts.push(blocks.join("\n\n"));
  }

  if parts.is_empty() {
    return format!("No results found for \"{query}\".");
  }
  return parts.join("\n\n");
}

fn format_result(index: usize, result: &SearchResult) -> String {
  let title = result.title.trim();
  let title = if title.is_empty() {
    "(no title)"
  } else {
    title
  };
  let url = result.url.trim();
  let url = if url.is_empty() { "(no url)" } else { url };
  let mut lines = vec![format!("{index}. {title}"), url.to_string()];
  let snippet = normalize_whitespace(&result.content);
  if !snippet.is_empty() {
    lines.push(snippet);
  }
  return lines.join("\n");
}

fn normalize_whitespace(text: &str) -> String {
  return text.split_whitespace().collect::<Vec<_>>().join(" ");
}
