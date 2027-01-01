pub mod secrets;

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::files::operations;
use crate::persona_manager::PersonaManager;
use crate::utils::xdg;

pub const DEFAULT_DIRECTORY: &str = "fenrir";
const DEFAULT_CONFIG_NAME: &str = "config.toml";

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Config {
  pub general: GeneralConfig,
  pub providers: ProvidersConfig,
  pub permissions: PermissionsConfig,
  pub hooks: HooksConfig,
  pub compaction: CompactionConfig,
  pub subagent: SubagentConfig,
  pub server: ServerConfig,
  pub web_search: WebSearchConfig,
  pub network: NetworkConfig,
  pub shell: ShellConfig,
  pub tts: TtsConfig,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct GeneralConfig {
  pub model: Option<String>,
  pub small_model: Option<String>,
  pub large_model: Option<String>,
  pub image_model: Option<String>,
  pub tts_model: Option<String>,
  pub default_persona: Option<String>,
  pub stream: bool,
  pub show_reasoning: bool,
  pub expanded_reasoning: bool,
  pub show_tools: bool,
  pub tool_timeout_seconds: u64,
  pub restrict_write_tools_to_cwd: bool,
  pub predict_next_prompt: bool,
  pub prompt_history: bool,
  pub auto_continue: bool,
  pub unload_chat_model_for_image_generation: bool,
}

impl Default for GeneralConfig {
  fn default() -> Self {
    return Self {
      model: None,
      small_model: None,
      large_model: None,
      image_model: None,
      tts_model: None,
      default_persona: None,
      stream: true,
      show_reasoning: true,
      expanded_reasoning: true,
      show_tools: true,
      tool_timeout_seconds: 60,
      restrict_write_tools_to_cwd: true,
      predict_next_prompt: true,
      prompt_history: true,
      auto_continue: true,
      unload_chat_model_for_image_generation: false,
    };
  }
}

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct ProvidersConfig {
  pub openai_compatible: Option<OpenAICompatibleConfig>,
  pub open_router: Option<OpenRouterConfig>,
  pub opencode: Option<OpencodeConfig>,
  pub zai: Option<ZaiConfig>,
  pub stable_diffusion_cpp: Option<StableDiffusionCppConfig>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct OpenAICompatibleConfig {
  pub url: Option<String>,
  pub name: String,
  pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct OpenRouterConfig {
  pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct OpencodeConfig {
  pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ZaiConfig {
  pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct StableDiffusionCppConfig {
  pub url: Option<String>,
  pub models: Vec<ProviderModel>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ProviderModel {
  pub name: String,
  pub alias: Option<String>,
  #[serde(default)]
  pub image_generation: bool,
  #[serde(default)]
  pub tts: bool,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct PermissionsConfig {
  pub datetime: bool,
  pub read_file: bool,
  pub patch_file: bool,
  pub find_file: bool,
  pub find_text: bool,
  pub list_directories: bool,
  pub project_context: bool,
  pub screenshot: bool,
  pub generate_image: bool,
  pub generate_speech: bool,
  pub notify: bool,
  pub control_keyboard: bool,
  pub music: bool,
  pub browser: bool,
  pub web_search: bool,
  pub web_fetch: bool,
  pub plan: bool,
  pub goal_check: bool,
  pub todo_list: bool,
  pub weather: bool,
  pub git: bool,
  pub skill: bool,
  pub shell: bool,
}

impl Default for PermissionsConfig {
  fn default() -> Self {
    return Self {
      datetime: true,
      read_file: true,
      patch_file: true,
      find_file: true,
      find_text: true,
      list_directories: true,
      project_context: true,
      screenshot: true,
      generate_image: true,
      generate_speech: true,
      notify: true,
      control_keyboard: true,
      music: true,
      browser: true,
      web_search: true,
      web_fetch: true,
      plan: true,
      goal_check: true,
      todo_list: true,
      weather: true,
      git: true,
      skill: true,
      shell: true,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct HooksConfig {
  pub hook_timeout_seconds: u64,
  pub rust: bool,
  pub go: bool,
  pub css: bool,
  pub html: bool,
  pub js: bool,
  pub json: bool,
  pub jsonc: bool,
  pub lua: bool,
  pub markdown: bool,
  pub templ: bool,
  pub toml: bool,
  pub yaml: bool,
}

impl Default for HooksConfig {
  fn default() -> Self {
    return Self {
      hook_timeout_seconds: 60,
      rust: true,
      go: true,
      css: true,
      html: true,
      js: true,
      json: true,
      jsonc: true,
      lua: true,
      markdown: true,
      templ: true,
      toml: true,
      yaml: true,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct CompactionConfig {
  pub threshold: Option<u64>,
  pub ratio: f64,
  pub tool_result_max_chars: usize,
}

impl Default for CompactionConfig {
  fn default() -> Self {
    return Self {
      threshold: None,
      ratio: 0.8,
      tool_result_max_chars: 2000,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct SubagentConfig {
  pub enabled: bool,
  pub max_iterations: usize,
}

impl Default for SubagentConfig {
  fn default() -> Self {
    return Self {
      enabled: true,
      max_iterations: 100,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct ServerConfig {
  pub host: String,
  pub port: u16,
}

impl Default for ServerConfig {
  fn default() -> Self {
    return Self {
      host: "127.0.0.1".to_string(),
      port: 12345,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct WebSearchConfig {
  pub base_url: String,
}

impl Default for WebSearchConfig {
  fn default() -> Self {
    return Self {
      base_url: String::new(),
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct NetworkConfig {
  pub connect_timeout_seconds: u64,
  pub request_timeout_seconds: u64,
  pub max_retries: u32,
  pub retry_base_delay_seconds: u64,
  pub retry_max_delay_seconds: u64,
}

impl Default for NetworkConfig {
  fn default() -> Self {
    return Self {
      connect_timeout_seconds: 10,
      request_timeout_seconds: 300,
      max_retries: 3,
      retry_base_delay_seconds: 2,
      retry_max_delay_seconds: 30,
    };
  }
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct ShellConfig {
  pub timeout_seconds: u64,
  pub output_max_bytes: usize,
  pub allow: Vec<String>,
  pub deny: Vec<String>,
}

impl Default for ShellConfig {
  fn default() -> Self {
    return Self {
      timeout_seconds: 120,
      output_max_bytes: 32768,
      allow: Vec::new(),
      deny: Vec::new(),
    };
  }
}

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct TtsConfig {
  pub lang: Option<String>,
  pub voices: HashMap<String, String>,
}

impl Config {
  pub async fn load() -> Result<Config> {
    let config_path = match xdg::find_config_file(DEFAULT_CONFIG_NAME) {
      Some(path) => path,
      None => {
        let default_config = Config::default();
        return Ok(default_config);
      }
    };
    return Config::load_from_path(config_path).await;
  }

  pub async fn reset_to_defaults() -> Result<()> {
    let default_config = Config::default();
    let config_path = xdg::place_config_file(DEFAULT_CONFIG_NAME)?;
    return Config::save_to_path(default_config, config_path).await;
  }

  pub(crate) async fn load_from_path(config_path: PathBuf) -> Result<Config> {
    let config_content =
      operations::read_to_string(&config_path.to_string_lossy())
        .await
        .context(format!(
          "Cannot read configuration file '{}'",
          config_path.display()
        ))?;
    let config: Config = toml::from_str(&config_content).context(format!(
      "Configuration file '{}' is invalid",
      config_path.display()
    ))?;
    config.validate()?;
    return Ok(config);
  }

  pub fn validate(&self) -> Result<()> {
    if let Some(name) = self.general.default_persona.as_deref() {
      PersonaManager::find(name)
        .context(format!("Unknown default persona '{name}'"))?;
    }
    for (name, value) in [
      ("general.model", self.general.model.as_deref()),
      ("general.small_model", self.general.small_model.as_deref()),
      ("general.large_model", self.general.large_model.as_deref()),
      ("general.image_model", self.general.image_model.as_deref()),
      ("general.tts_model", self.general.tts_model.as_deref()),
    ] {
      if let Some(value) = value
        && value.trim().is_empty()
      {
        bail!("{name} must not be empty");
      }
    }
    if self.general.tool_timeout_seconds == 0 {
      bail!("general.tool_timeout_seconds must be greater than 0");
    }
    if let Some(lang) = self.tts.lang.as_deref()
      && lang.trim().is_empty()
    {
      bail!("tts.lang must not be empty");
    }
    for (model, voice) in &self.tts.voices {
      if model.trim().is_empty() {
        bail!("tts.voices model names must not be empty");
      }
      if voice.trim().is_empty() {
        bail!("tts.voices voice for '{model}' must not be empty");
      }
    }
    if self.hooks.hook_timeout_seconds == 0 {
      bail!("hooks.hook_timeout_seconds must be greater than 0");
    }
    if self.compaction.threshold == Some(0) {
      bail!("compaction.threshold must be greater than 0");
    }
    if !(self.compaction.ratio > 0.0 && self.compaction.ratio <= 1.0) {
      bail!("compaction.ratio must be greater than 0 and at most 1");
    }
    if self.compaction.tool_result_max_chars == 0 {
      bail!("compaction.tool_result_max_chars must be greater than 0");
    }
    if self.subagent.max_iterations == 0 {
      bail!("subagent.max_iterations must be greater than 0");
    }
    if self.network.connect_timeout_seconds == 0 {
      bail!("network.connect_timeout_seconds must be greater than 0");
    }
    if self.network.request_timeout_seconds == 0 {
      bail!("network.request_timeout_seconds must be greater than 0");
    }
    if self.network.retry_base_delay_seconds
      > self.network.retry_max_delay_seconds
    {
      bail!(
        "network.retry_base_delay_seconds must not exceed network.retry_max_delay_seconds"
      );
    }
    if self.server.host.trim().is_empty() {
      bail!("server.host must not be empty");
    }
    let base_url = self.web_search.base_url.trim();
    if !base_url.is_empty() {
      let url = reqwest::Url::parse(base_url)
        .context("web_search.base_url must be a valid URL")?;
      if !matches!(url.scheme(), "http" | "https") {
        bail!("web_search.base_url must use http or https");
      }
      if url.host_str().is_none() {
        bail!("web_search.base_url must include a host");
      }
    }
    if self.shell.timeout_seconds == 0 {
      bail!("shell.timeout_seconds must be greater than 0");
    }
    if self.shell.output_max_bytes == 0 {
      bail!("shell.output_max_bytes must be greater than 0");
    }
    if let Some(provider) = &self.providers.openai_compatible
      && provider.name.trim().is_empty()
    {
      bail!("providers.openai_compatible.name must not be empty");
    }
    if let Some(provider) = &self.providers.stable_diffusion_cpp {
      if let Some(url) = &provider.url
        && url.trim().is_empty()
      {
        bail!("providers.stable_diffusion_cpp.url must not be empty");
      }
      let mut names: Vec<&str> = Vec::new();
      for model in &provider.models {
        if model.name.trim().is_empty() {
          bail!(
            "providers.stable_diffusion_cpp.models names must not be empty"
          );
        }
        if names.contains(&model.name.as_str()) {
          bail!(
            "providers.stable_diffusion_cpp.models contains duplicate name '{}'",
            model.name
          );
        }
        names.push(&model.name);
      }
    }
    for (path, models) in [
      (
        "providers.openai_compatible.models",
        self
          .providers
          .openai_compatible
          .as_ref()
          .map(|provider| provider.models.as_slice()),
      ),
      (
        "providers.open_router.models",
        self
          .providers
          .open_router
          .as_ref()
          .map(|provider| provider.models.as_slice()),
      ),
      (
        "providers.opencode.models",
        self
          .providers
          .opencode
          .as_ref()
          .map(|provider| provider.models.as_slice()),
      ),
      (
        "providers.zai.models",
        self
          .providers
          .zai
          .as_ref()
          .map(|provider| provider.models.as_slice()),
      ),
    ] {
      if let Some(models) = models
        && models.iter().any(|model| model.name.trim().is_empty())
      {
        bail!("{path} model names must not be empty");
      }
    }
    return Ok(());
  }

  pub(crate) async fn save_to_path(
    config: Config,
    config_path: PathBuf,
  ) -> Result<()> {
    let config_content = toml::to_string_pretty(&config)
      .context("Failed to serialize configuration")?;
    operations::write_file(&config_path.to_string_lossy(), &config_content)
      .await
      .context(format!(
        "Cannot save configuration file '{}'",
        config_path.display()
      ))?;
    return Ok(());
  }
}
