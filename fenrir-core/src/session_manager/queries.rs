pub const INSERT_MESSAGE: &str = include_str!("queries/insert_message.sql");
pub const LOAD_SESSION: &str = include_str!("queries/load_session.sql");
pub const LOAD_MESSAGES: &str = include_str!("queries/load_messages.sql");
pub const LIST_SESSIONS: &str = include_str!("queries/list_sessions.sql");
pub const INSERT_SESSION: &str = include_str!("queries/insert_session.sql");
pub const UPDATE_SESSION_TITLE: &str =
  include_str!("queries/update_session_title.sql");
pub const UPDATE_SESSION_INTERACTION: &str =
  include_str!("queries/update_session_interaction.sql");
pub const UPDATE_SESSION_PERSONA: &str =
  include_str!("queries/update_session_persona.sql");
pub const UPDATE_SESSION_MODEL: &str =
  include_str!("queries/update_session_model.sql");
pub const UPDATE_SESSION_IMAGE_MODEL: &str =
  include_str!("queries/update_session_image_model.sql");
pub const UPDATE_SESSION_TTS_MODEL: &str =
  include_str!("queries/update_session_tts_model.sql");
pub const INSERT_SUMMARY: &str = include_str!("queries/insert_summary.sql");
pub const LOAD_SUMMARIES: &str = include_str!("queries/load_summaries.sql");
pub const INSERT_TOOL_APPROVAL: &str =
  include_str!("queries/insert_tool_approval.sql");
pub const LOAD_PENDING_TOOL_APPROVALS: &str =
  include_str!("queries/load_pending_tool_approvals.sql");
pub const RESOLVE_TOOL_APPROVAL: &str =
  include_str!("queries/resolve_tool_approval.sql");
pub const INSERT_QUEUED_MESSAGE: &str =
  include_str!("queries/insert_queued_message.sql");
pub const LOAD_QUEUED_MESSAGES: &str =
  include_str!("queries/load_queued_messages.sql");
pub const LOAD_NEXT_QUEUED_MESSAGE: &str =
  include_str!("queries/load_next_queued_message.sql");
pub const HAS_QUEUED_MESSAGES: &str =
  include_str!("queries/has_queued_messages.sql");
pub const CLAIM_QUEUED_MESSAGE: &str =
  include_str!("queries/claim_queued_message.sql");
pub const DELETE_QUEUED_MESSAGE: &str =
  include_str!("queries/delete_queued_message.sql");
pub const RELEASE_QUEUED_MESSAGE: &str =
  include_str!("queries/release_queued_message.sql");
pub const RESET_PROCESSING_QUEUED_MESSAGES: &str =
  include_str!("queries/reset_processing_queued_messages.sql");
pub const CLEAR_QUEUED_MESSAGES: &str =
  include_str!("queries/clear_queued_messages.sql");
pub const INSERT_PROMPT_HISTORY: &str =
  include_str!("queries/insert_prompt_history.sql");
pub const LOAD_PROMPT_HISTORY: &str =
  include_str!("queries/load_prompt_history.sql");
