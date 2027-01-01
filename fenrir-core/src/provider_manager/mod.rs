mod provider;
mod providers;

use anyhow::{Result, bail};

use crate::config::Config;
use crate::config::secrets::Secrets;
use crate::network::NetworkTimeouts;
pub use crate::provider_manager::provider::Capability;
pub use crate::provider_manager::provider::ChatUsage;
pub use crate::provider_manager::provider::GeneratedImage;
pub use crate::provider_manager::provider::ImageFormat;
pub use crate::provider_manager::provider::ImageInput;
pub use crate::provider_manager::provider::ImageProgress;
pub use crate::provider_manager::provider::ImageProgressReporter;
pub use crate::provider_manager::provider::ImageRequest;
pub use crate::provider_manager::provider::Model;
pub use crate::provider_manager::provider::SpeechRequest;
pub use crate::provider_manager::provider::ToolCall;
use crate::provider_manager::provider::{ChatResponse, ChatStream, Provider};
use crate::provider_manager::providers::openai_compatible::OpenAICompatibleProvider;
use crate::provider_manager::providers::opencode::OpencodeProvider;
use crate::provider_manager::providers::openrouter::OpenRouterProvider;
use crate::provider_manager::providers::stable_diffusion_cpp::StableDiffusionCppProvider;
use crate::provider_manager::providers::zai::ZaiProvider;
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;
use crate::vlog;

pub struct ProviderManager {
  providers: Vec<Box<dyn Provider>>,
  default_model: Option<Model>,
  default_image_model: Option<Model>,
  default_tts_model: Option<Model>,
  small_model: Option<Model>,
  large_model: Option<Model>,
}

impl ProviderManager {
  pub fn new(config: Config, secrets: Secrets) -> Self {
    let mut providers: Vec<Box<dyn Provider>> = Vec::new();
    let timeouts = NetworkTimeouts::from_config(&config.network);
    if let Some(provider) = setup_openai_compatible(
      config.clone(),
      secrets.openai_compatible_key.clone(),
      timeouts,
    ) {
      providers.push(Box::new(provider));
    }
    if let Some(provider) = setup_openrouter(
      config.clone(),
      secrets.open_router_key.clone(),
      timeouts,
    ) {
      providers.push(Box::new(provider));
    }
    if let Some(provider) =
      setup_opencode(config.clone(), secrets.opencode_key.clone(), timeouts)
    {
      providers.push(Box::new(provider));
    }
    if let Some(provider) = setup_zai(config.clone(), secrets.zai_key, timeouts)
    {
      providers.push(Box::new(provider));
    }
    if let Some(provider) = setup_stable_diffusion_cpp(
      config.clone(),
      secrets.stable_diffusion_cpp_key,
      timeouts,
    ) {
      providers.push(Box::new(provider));
    }
    let default_model = resolve_default_model(&config, &providers);
    let default_image_model = resolve_default_image_model(
      config.general.image_model.as_deref(),
      &providers,
    );
    let default_tts_model = resolve_default_tts_model(
      config.general.tts_model.as_deref(),
      &providers,
    );
    let small_model = resolve_model(
      config.general.small_model.as_deref(),
      &providers,
      "small model",
      default_model.as_ref(),
      Capability::Chat,
    );
    let large_model = resolve_model(
      config.general.large_model.as_deref(),
      &providers,
      "large model",
      default_model.as_ref(),
      Capability::Chat,
    );
    return Self {
      providers,
      default_model,
      default_image_model,
      default_tts_model,
      small_model,
      large_model,
    };
  }

  pub fn list_models(&self, capability: Capability) -> Vec<Model> {
    let mut models = Vec::new();
    for provider in self.providers.iter() {
      if provider.capabilities().contains(&capability) {
        models.extend(provider.list_models(capability));
      }
    }
    return models;
  }

  pub fn default_model(&self) -> Option<Model> {
    return self.default_model.clone();
  }

  pub fn default_image_model(&self) -> Option<Model> {
    return self.default_image_model.clone();
  }

  pub fn default_tts_model(&self) -> Option<Model> {
    return self.default_tts_model.clone();
  }

  pub async fn generate_image(
    &self,
    model: &Model,
    request: &ImageRequest,
    progress: Option<&ImageProgressReporter>,
  ) -> Result<Vec<GeneratedImage>> {
    return self
      .get_image_provider(model)?
      .generate_image(&model.name, request, progress)
      .await;
  }

  pub async fn generate_speech(
    &self,
    model: &Model,
    request: &SpeechRequest,
  ) -> Result<Vec<u8>> {
    return self
      .get_tts_provider(model)?
      .generate_speech(&model.name, request)
      .await;
  }

  pub async fn unload_model(&self, model: &Model) -> Result<()> {
    return self
      .get_provider(&model.provider)?
      .unload_model(&model.name)
      .await;
  }

  fn get_tts_provider(&self, model: &Model) -> Result<&dyn Provider> {
    let provider = self.get_provider(&model.provider)?;
    let supported = provider
      .list_models(Capability::Tts)
      .iter()
      .any(|listed| listed.name == model.name);
    if !supported {
      bail!(
        "Model '{}/{}' does not support TTS",
        model.provider,
        model.name
      );
    }
    return Ok(provider);
  }

  fn get_image_provider(&self, model: &Model) -> Result<&dyn Provider> {
    let provider = self.get_provider(&model.provider)?;
    let supported = provider
      .list_models(Capability::ImageGeneration)
      .iter()
      .any(|listed| listed.name == model.name);
    if !supported {
      bail!(
        "Model '{}/{}' does not support image generation",
        model.provider,
        model.name
      );
    }
    return Ok(provider);
  }

  pub fn small_model(&self) -> Option<Model> {
    return self.small_model.clone();
  }

  pub fn large_model(&self) -> Option<Model> {
    return self.large_model.clone();
  }

  pub async fn context_window(&self, model: &Model) -> Option<u64> {
    let provider = match self.get_provider(&model.provider) {
      Ok(provider) => provider,
      Err(e) => {
        vlog!("Failed to resolve provider for context window: {e}");
        return None;
      }
    };
    return match provider.context_window(&model.name).await {
      Ok(context_window) => context_window,
      Err(e) => {
        vlog!("Failed to fetch context window: {e}");
        None
      }
    };
  }

  fn get_provider(&self, name: &str) -> Result<&dyn Provider> {
    let Some(provider) = self
      .providers
      .iter()
      .find(|p| p.name() == name)
      .map(|p| p.as_ref())
    else {
      bail!("No provider configured for '{name}'");
    };
    return Ok(provider);
  }

  pub async fn chat(
    &self,
    model: &Model,
    messages: &[Message],
    tools: &[ToolSpec],
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatResponse> {
    return self
      .get_provider(&model.provider)?
      .chat(messages, tools, &model.name, skills, cwd)
      .await;
  }

  pub async fn chat_stream(
    &self,
    model: &Model,
    messages: &[Message],
    tools: &[ToolSpec],
    skills: Option<&SkillRegistry>,
    cwd: &str,
  ) -> Result<ChatStream> {
    return self
      .get_provider(&model.provider)?
      .chat_stream(messages, tools, &model.name, skills, cwd)
      .await;
  }
}

fn resolve_default_model(
  config: &Config,
  providers: &[Box<dyn Provider>],
) -> Option<Model> {
  if let Some(model) = find_model(
    config.general.model.as_deref(),
    providers,
    "model",
    Capability::Chat,
  ) {
    return Some(model);
  }

  let model = providers
    .iter()
    .find_map(|p| p.list_models(Capability::Chat).into_iter().next());
  if let Some(model) = &model {
    vlog!(
      "Using default provider '{}' model '{}'",
      model.provider,
      model.name
    );
  }
  return model;
}

fn resolve_default_image_model(
  value: Option<&str>,
  providers: &[Box<dyn Provider>],
) -> Option<Model> {
  return find_model(
    value,
    providers,
    "image model",
    Capability::ImageGeneration,
  );
}

fn resolve_default_tts_model(
  value: Option<&str>,
  providers: &[Box<dyn Provider>],
) -> Option<Model> {
  return find_model(value, providers, "tts model", Capability::Tts);
}

fn resolve_model(
  configured: Option<&str>,
  providers: &[Box<dyn Provider>],
  setting: &str,
  default_model: Option<&Model>,
  capability: Capability,
) -> Option<Model> {
  if let Some(model) = find_model(configured, providers, setting, capability) {
    return Some(model);
  }
  if configured.is_some() {
    vlog!("Falling back to the default model for {setting} tasks");
  }
  return default_model.cloned();
}

fn find_model(
  model_str: Option<&str>,
  providers: &[Box<dyn Provider>],
  setting: &str,
  capability: Capability,
) -> Option<Model> {
  let model_str = model_str?;
  let Some((provider_name, model_name)) = model_str.split_once('/') else {
    vlog!(
      "Invalid configured {setting} '{model_str}': expected '<provider>/<model>'"
    );
    return None;
  };
  let Some(model) = providers
    .iter()
    .find(|p| p.name() == provider_name)
    .and_then(|p| {
      p.list_models(capability)
        .into_iter()
        .find(|m| m.name == model_name)
    })
  else {
    vlog!(
      "Failed to select provider '{provider_name}' model '{model_name}' for {setting}"
    );
    return None;
  };
  vlog!(
    "Selected provider '{provider_name}' model '{model_name}' for {setting}"
  );
  return Some(model);
}

fn setup_openai_compatible(
  config: Config,
  api_key: Option<String>,
  timeouts: NetworkTimeouts,
) -> Option<OpenAICompatibleProvider> {
  let config = config.providers.openai_compatible?;
  let url = config.url.as_ref()?;
  if config.models.is_empty() {
    return None;
  }
  return Some(OpenAICompatibleProvider::new(
    url.clone(),
    config.name.clone(),
    api_key,
    config.models,
    timeouts,
  ));
}

fn setup_openrouter(
  config: Config,
  api_key: Option<String>,
  timeouts: NetworkTimeouts,
) -> Option<OpenRouterProvider> {
  let config = config.providers.open_router?;
  if config.models.is_empty() {
    return None;
  }
  return Some(OpenRouterProvider::new(api_key, config.models, timeouts));
}

fn setup_opencode(
  config: Config,
  api_key: Option<String>,
  timeouts: NetworkTimeouts,
) -> Option<OpencodeProvider> {
  let config = config.providers.opencode?;
  if config.models.is_empty() {
    return None;
  }
  return Some(OpencodeProvider::new(api_key, config.models, timeouts));
}

fn setup_zai(
  config: Config,
  api_key: Option<String>,
  timeouts: NetworkTimeouts,
) -> Option<ZaiProvider> {
  let config = config.providers.zai?;
  if config.models.is_empty() {
    return None;
  }
  return Some(ZaiProvider::new(api_key, config.models, timeouts));
}

fn setup_stable_diffusion_cpp(
  config: Config,
  api_key: Option<String>,
  timeouts: NetworkTimeouts,
) -> Option<StableDiffusionCppProvider> {
  let config = config.providers.stable_diffusion_cpp?;
  let url = config.url.as_ref()?;
  if config.models.is_empty() {
    return None;
  }
  return Some(StableDiffusionCppProvider::new(
    url.clone(),
    api_key,
    config.models,
    timeouts,
  ));
}
