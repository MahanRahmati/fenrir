pub mod secrets;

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
  pub network: NetworkConfig,
  pub shell: ShellConfig,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct GeneralConfig {
  pub model: Option<String>,
  pub small_model: Option<String>,
  pub large_model: Option<String>,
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
}

impl Default for GeneralConfig {
  fn default() -> Self {
    return Self {
      model: None,
      small_model: None,
      large_model: None,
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
pub struct ProviderModel {
  pub name: String,
  pub alias: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct PermissionsConfig {
  pub datetime: bool,
  pub read_file: bool,
  pub write_file: bool,
  pub edit_file: bool,
  pub remove_file: bool,
  pub find_file: bool,
  pub find_text: bool,
  pub list_directories: bool,
  pub read_pdf: bool,
  pub project_context: bool,
  pub screenshot: bool,
  pub notify: bool,
  pub control_keyboard: bool,
  pub music: bool,
  pub browser: bool,
  pub ddg: bool,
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
      write_file: true,
      edit_file: true,
      remove_file: true,
      find_file: true,
      find_text: true,
      list_directories: true,
      read_pdf: true,
      project_context: true,
      screenshot: true,
      notify: true,
      control_keyboard: true,
      music: true,
      browser: true,
      ddg: true,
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
}

impl Default for HooksConfig {
  fn default() -> Self {
    return Self {
      hook_timeout_seconds: 60,
      rust: true,
      go: true,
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
    if let Some(name) = config.general.default_persona.as_deref() {
      PersonaManager::find(name)
        .context(format!("Unknown default persona '{name}'"))?;
    }
    if !(config.compaction.ratio > 0.0 && config.compaction.ratio <= 1.0) {
      bail!("compaction.ratio must be greater than 0 and at most 1");
    }
    if config.shell.timeout_seconds == 0 {
      bail!("shell.timeout_seconds must be greater than 0");
    }
    if config.shell.output_max_bytes == 0 {
      bail!("shell.output_max_bytes must be greater than 0");
    }
    return Ok(config);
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
