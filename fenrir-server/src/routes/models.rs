use axum::extract::{Query, State};
use serde::Deserialize;

use fenrir_core::client::api::ModelsData;
use fenrir_core::provider_manager::Capability;

use crate::adapter::AdapterHandle;
use crate::api_response::{ApiResult, success};

#[derive(Debug, Deserialize)]
pub struct ModelsQuery {
  pub capability: Option<Capability>,
}

pub async fn list_models(
  State(adapter): State<AdapterHandle>,
  Query(query): Query<ModelsQuery>,
) -> ApiResult<ModelsData> {
  let capability = query.capability.unwrap_or(Capability::Chat);
  let mut client = adapter.connect().await?;
  let result = client.list_models(capability).await;
  client.disconnect().await;

  let (models, _) = result?;
  let message = match capability {
    Capability::Chat => "Models listed",
    Capability::ImageGeneration => "Image models listed",
    Capability::Tts => "TTS models listed",
  };
  return Ok(success(ModelsData { models }, message));
}
