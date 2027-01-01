pub mod chat;
pub mod compaction;
pub mod continuation;
pub mod judge;
pub mod prediction;
pub mod review;
pub mod system;
pub mod think;
pub mod title;

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Error, Result, bail};
use futures::StreamExt;
use jiff::Timestamp;
use tokio::sync::mpsc::Sender;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::Config;
use crate::engine::protocol::{
  Correlation, ServerEvent, SessionEvent, SubagentRef,
};
use crate::network::retry::{self, RetryDelay, RetryPolicy};
use crate::persona_manager::Persona;
use crate::provider_manager::{ChatUsage, Model, ProviderManager, ToolCall};
use crate::session_manager::Message;
use crate::skill_manager::SkillRegistry;
use crate::tool_manager::tool::ToolSpec;
use crate::tool_manager::{
  GENERATE_IMAGE_TOOL_NAME, GENERATE_SPEECH_TOOL_NAME, GOAL_CHECK_TOOL_NAME,
  PATCH_FILE_TOOL_NAME, PLAN_TOOL_NAME, SHELL_TOOL_NAME, SUBAGENT_TOOL_NAME,
  TODO_LIST_TOOL_NAME,
};
use crate::utils::datetime::get_current_datetime;
use crate::vlog;

const TOOLS: &str = "Use tools when appropriate.";
const EDIT: &str = "Read a file before you edit it. Use `patch_file` for one file per call. Copy context lines exactly and add enough context to match one place.";
const PLAN: &str = "Before you gather data or implement changes, call `plan` with the task and follow the plan it returns.";
const GOAL: &str = "When a task needs more than one trivial step, call `subagent` before you read, list, search, inspect project context, or edit. Delegate when the task spans multiple files or areas, needs exploration or research, takes several steps or changes, or would produce more output than fits in the conversation. Do trivial work yourself: one lookup, one known file, or a one-line answer. Start a todo list first if the task has several steps. Split independent work across subagents. When a subagent returns, call `goal_check` with the goal before you report. If the judge lists gaps, add them to the goal and call `subagent` again. Report to the user only after the judge confirms the goal is achieved.";
const TODO_LIST: &str = "For complex multi-step work, maintain a todo list with `todo_list`: keep exactly one item in_progress at a time, mark items completed as you go, and update the list after each step.";
const GENERATE_IMAGE: &str = "Use `generate_image` only when the user asks you to create or edit an image. Pass existing images as reference_images when editing or using them as references. If an image would help but the user did not ask for one, ask first.";
const GENERATE_SPEECH: &str = "Use `generate_speech` only when the user asks you to generate speech or audio from text.";
const SHELL: &str = "Use shell for commands that existing tools do not cover and prefer dedicated tools over shell commands as much as possible.";
const VERIFY: &str = "After making changes, verify they work.";
const CWD_RESTRICTED: &str = "Tools are restricted to the current working directory. Always use paths within the current directory; paths outside the current working directory are blocked.";
const FORMAT_LEAD: &str = "Lead with the next action: a command, path, or snippet, not context or a plan. Example: `Edit src/main.rs:22` to update cli input.";
const FORMAT_STEPS: &str = "Number multi-step work so each step is one bounded action, and use the fewest steps that work. Example: `1. Open src/auth.rs; 2. Replace verify_token; 3. Run cargo test.`";
const FORMAT_FOCUS: &str = "Finish the current issue before raising another. Offer the second as a separate question. Example: `Fixed the token check. Separately, the lockfile is stale; want me to update it next?`";
const FORMAT_DONE: &str = "When work is done, restate the step and say what now works. Example: `Step 3 of 5 done: Token refresh now works.`";
const FORMAT_ERRORS: &str = "State errors as cause and fix, without apology. Example: `Test fails at auth::verify: expected 200, got 401. Cause: missing auth header. Fix: add Authorization: Bearer <token>.`";
const FORMAT_CLOSE: &str = "Do not open by announcing what you will do, recap what you did, or ask whether the user needs anything else. When something is open, end with one concrete next action; otherwise stop. Example: start with `Next: run cargo test`, not `I'll check your tests.`";
const PATHS: &str = "Show file paths clearly when working with files.";
const MENTIONS: &str = "Files mentioned with @path are automatically attached to the message (as text, or as an image). Never use read_file on an attached file.";
const SKILLS: &str = "Skills stay active for the whole session, whether you load one with the skill tool or the user attaches one with @skill-id. Apply a skill immediately. Never announce that it is loaded, describe it, or ask the user for input before acting. Never call the skill tool for a skill the user attached with @skill-id.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
  Chat,
  Title,
  Compaction,
  Prediction,
  Continuation,
}

pub struct PromptSpec {
  pub kind: PromptKind,
  pub model: Model,
  pub system: String,
  pub messages: Vec<Message>,
  pub tools: Vec<ToolSpec>,
  pub stream: bool,
  pub emit_tokens: bool,
  pub subagent: Option<SubagentRef>,
  pub cwd: String,
}

pub struct PromptOutput {
  pub content: Option<String>,
  pub reasoning: Option<String>,
  pub tool_calls: Vec<ToolCall>,
  pub usage: Option<ChatUsage>,
}

pub struct PromptExecutor<'a> {
  provider_manager: &'a ProviderManager,
  config: &'a Config,
}

impl<'a> PromptExecutor<'a> {
  pub fn new(
    provider_manager: &'a ProviderManager,
    config: &'a Config,
  ) -> Self {
    return Self {
      provider_manager,
      config,
    };
  }

  pub async fn once(
    &self,
    spec: PromptSpec,
    skills: Option<&SkillRegistry>,
    correlation: Correlation,
    events: &Sender<SessionEvent>,
    cancel: &CancellationToken,
  ) -> Result<PromptOutput> {
    vlog!("Running prompt: {:?}", spec.kind);
    if spec.stream && self.config.general.stream {
      return self
        .once_streaming(spec, skills, correlation, events, cancel)
        .await;
    }
    return self
      .once_blocking(spec, skills, correlation, events, cancel)
      .await;
  }

  async fn with_retries<T, F, Fut>(
    &self,
    kind: PromptKind,
    correlation: Correlation,
    events: &Sender<SessionEvent>,
    cancel: &CancellationToken,
    subagent: Option<&SubagentRef>,
    mut attempt: F,
  ) -> Result<T>
  where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
  {
    let policy = RetryPolicy::from_config(&self.config.network);
    let max_attempts = policy.max_attempts();
    let mut retries = 0u32;

    loop {
      let result = tokio::select! {
          biased;
          _ = cancel.cancelled() => bail!("Cancelled"),
          result = attempt() => result,
      };

      let error = match result {
        Ok(value) => return Ok(value),
        Err(error) => error,
      };

      if retries >= policy.max_retries {
        return Err(final_error(error, retries));
      }
      let Some(advice) = retry::classify(&error) else {
        return Err(error);
      };
      let delay = match policy.delay(retries + 1, advice) {
        RetryDelay::Wait(delay) => delay,
        RetryDelay::TooLong(requested) => {
          return Err(error.context(format!(
            "Provider asked to retry after {}s, above the configured limit of {}s",
            requested.as_secs(),
            policy.max_delay.as_secs()
          )));
        }
      };

      retries += 1;
      let next_attempt = retries + 1;
      let reason = retry::reason(&error);
      vlog!(
        "Retrying request in {}s (attempt {}/{}): {}",
        delay.as_secs(),
        next_attempt,
        max_attempts,
        reason
      );
      if matches!(kind, PromptKind::Chat | PromptKind::Compaction) {
        let _ = events
          .send(SessionEvent::Event(ServerEvent::Retrying {
            correlation,
            attempt: next_attempt,
            max_attempts,
            delay_seconds: delay.as_secs(),
            reason,
            subagent: subagent.cloned(),
          }))
          .await;
      }

      tokio::select! {
        biased;
        _ = cancel.cancelled() => bail!("Cancelled"),
        _ = sleep(delay) => {}
      }
    }
  }

  async fn once_blocking(
    &self,
    spec: PromptSpec,
    skills: Option<&SkillRegistry>,
    correlation: Correlation,
    events: &Sender<SessionEvent>,
    cancel: &CancellationToken,
  ) -> Result<PromptOutput> {
    let messages = with_system(&spec.system, spec.messages);
    let response = self
      .with_retries(
        spec.kind,
        correlation,
        events,
        cancel,
        spec.subagent.as_ref(),
        || {
          self.provider_manager.chat(
            &spec.model,
            &messages,
            &spec.tools,
            skills,
            &spec.cwd,
          )
        },
      )
      .await?;
    if spec.emit_tokens {
      if self.config.general.show_reasoning
        && let Some(reasoning) = response.reasoning.as_deref()
      {
        let _ = events
          .send(SessionEvent::Event(ServerEvent::Token {
            correlation,
            text: reasoning.to_string(),
            reasoning: true,
            subagent: spec.subagent.clone(),
          }))
          .await;
      }
      if let Some(content) = response.content.as_deref() {
        let _ = events
          .send(SessionEvent::Event(ServerEvent::Token {
            correlation,
            text: content.to_string(),
            reasoning: false,
            subagent: spec.subagent.clone(),
          }))
          .await;
      }
    }
    return Ok(PromptOutput {
      content: response.content,
      reasoning: response.reasoning,
      tool_calls: response.tool_calls,
      usage: response.usage,
    });
  }

  async fn once_streaming(
    &self,
    spec: PromptSpec,
    skills: Option<&SkillRegistry>,
    correlation: Correlation,
    events: &Sender<SessionEvent>,
    cancel: &CancellationToken,
  ) -> Result<PromptOutput> {
    let messages = with_system(&spec.system, spec.messages);
    let mut stream = self
      .with_retries(
        spec.kind,
        correlation,
        events,
        cancel,
        spec.subagent.as_ref(),
        || {
          self.provider_manager.chat_stream(
            &spec.model,
            &messages,
            &spec.tools,
            skills,
            &spec.cwd,
          )
        },
      )
      .await?;

    let mut content = String::new();
    let mut reasoning = String::new();
    let mut usage = None;
    let mut tool_calls: HashMap<usize, ToolCall> = HashMap::new();
    let idle_seconds = self.config.network.request_timeout_seconds;

    loop {
      let delta = tokio::select! {
          biased;
          _ = cancel.cancelled() => bail!("Cancelled"),
          chunk = stream.next() => match chunk {
              Some(Ok(chunk)) => chunk,
              Some(Err(error)) => {
                  return Err(error.context(format!(
                      "Connection lost after {} characters of output; the partial response was discarded",
                      content.len() + reasoning.len()
                  )));
              }
              None => break,
          },
          _ = idle_timeout(idle_seconds) => {
              bail!(
                  "Provider stopped sending data for {idle_seconds}s after {} characters of output; the partial response was discarded",
                  content.len() + reasoning.len()
              );
          }
      };

      if let Some(value) = delta.usage {
        usage = Some(value);
      }
      if let Some(text) = delta.content {
        content.push_str(&text);
        if spec.emit_tokens {
          let _ = events
            .send(SessionEvent::Event(ServerEvent::Token {
              correlation,
              text,
              reasoning: false,
              subagent: spec.subagent.clone(),
            }))
            .await;
        }
      }
      if let Some(text) = delta.reasoning {
        reasoning.push_str(&text);
        if spec.emit_tokens && self.config.general.show_reasoning {
          let _ = events
            .send(SessionEvent::Event(ServerEvent::Token {
              correlation,
              text,
              reasoning: true,
              subagent: spec.subagent.clone(),
            }))
            .await;
        }
      }
      for call in delta.tool_calls {
        let entry = tool_calls.entry(call.index).or_insert_with(|| ToolCall {
          id: String::new(),
          name: String::new(),
          arguments: String::new(),
        });
        if let Some(id) = call.id {
          entry.id = id;
        }
        if let Some(name) = call.name {
          entry.name = name;
        }
        if let Some(args) = call.arguments {
          entry.arguments.push_str(&args);
        }
      }
    }

    let mut tool_calls: Vec<(usize, ToolCall)> =
      tool_calls.into_iter().collect();
    tool_calls.sort_by_key(|(index, _)| *index);
    return Ok(PromptOutput {
      content: (!content.is_empty()).then_some(content),
      reasoning: (!reasoning.is_empty()).then_some(reasoning),
      tool_calls: tool_calls.into_iter().map(|(_, call)| call).collect(),
      usage,
    });
  }
}

fn final_error(error: Error, retries: u32) -> Error {
  if retries == 0 {
    return error;
  }
  return error.context(format!(
    "Request failed after {} attempts",
    retries.saturating_add(1)
  ));
}

async fn idle_timeout(seconds: u64) {
  if seconds == 0 {
    return std::future::pending::<()>().await;
  }
  return sleep(Duration::from_secs(seconds)).await;
}

pub fn with_system(system: &str, mut messages: Vec<Message>) -> Vec<Message> {
  if let Some(first) = messages.first_mut()
    && first.role == "system"
  {
    first.content = system.to_string();
    return messages;
  }
  messages.insert(
    0,
    Message {
      id: Uuid::now_v7(),
      msg_type: None,
      role: "system".to_string(),
      content: system.to_string(),
      tool_call_id: None,
      tool_calls: None,
      timestamp: Timestamp::now().as_second(),
    },
  );
  return messages;
}

pub struct Prompt {
  system_prompt: String,
}

impl Prompt {
  pub fn new(
    config: &Config,
    persona: &Persona,
    cwd: &str,
    is_subagent: bool,
    kind: PromptKind,
  ) -> Self {
    let mut parts: Vec<String> = Vec::new();
    parts.push(persona.identity().to_string());

    let mut guidelines: Vec<&str> = Vec::new();
    for instruction in persona.instructions() {
      guidelines.push(instruction);
    }
    let can_patch = persona.allowed_tools().allows(PATCH_FILE_TOOL_NAME);

    guidelines.push(TOOLS);
    if config.permissions.read_file
      && config.permissions.patch_file
      && can_patch
    {
      guidelines.push(EDIT);
    }
    if config.general.restrict_write_tools_to_cwd && can_patch {
      guidelines.push(CWD_RESTRICTED);
    }
    if can_patch {
      guidelines.push(VERIFY);
    }
    if !is_subagent
      && config.subagent.enabled
      && config.permissions.plan
      && persona.allowed_tools().allows(PLAN_TOOL_NAME)
    {
      guidelines.push(PLAN);
    }
    if !is_subagent
      && config.subagent.enabled
      && config.permissions.goal_check
      && persona.allowed_tools().allows(SUBAGENT_TOOL_NAME)
      && persona.allowed_tools().allows(GOAL_CHECK_TOOL_NAME)
    {
      guidelines.push(GOAL);
    }
    if config.permissions.todo_list
      && persona.allowed_tools().allows(TODO_LIST_TOOL_NAME)
    {
      guidelines.push(TODO_LIST);
    }
    if config.permissions.generate_image
      && persona.allowed_tools().allows(GENERATE_IMAGE_TOOL_NAME)
    {
      guidelines.push(GENERATE_IMAGE);
    }
    if config.permissions.generate_speech
      && persona.allowed_tools().allows(GENERATE_SPEECH_TOOL_NAME)
    {
      guidelines.push(GENERATE_SPEECH);
    }
    if config.permissions.shell
      && persona.allowed_tools().allows(SHELL_TOOL_NAME)
    {
      guidelines.push(SHELL);
    }
    if kind == PromptKind::Chat {
      guidelines.push(FORMAT_LEAD);
      guidelines.push(FORMAT_STEPS);
      guidelines.push(FORMAT_FOCUS);
      guidelines.push(FORMAT_DONE);
      guidelines.push(FORMAT_ERRORS);
      guidelines.push(FORMAT_CLOSE);
    }
    guidelines.push(PATHS);
    guidelines.push(MENTIONS);
    guidelines.push(SKILLS);

    let guidelines_list = guidelines
      .iter()
      .map(|g| format!("- {g}"))
      .collect::<Vec<String>>()
      .join("\n");
    parts.push(format!("Guidelines:\n{guidelines_list}"));

    let cwd = if cwd.trim().is_empty() {
      String::new()
    } else {
      format!("Current working directory: {cwd}\n")
    };
    let date_time = get_current_datetime();
    parts.push(format!("Environment:\n{cwd}{date_time}"));

    let system_prompt = parts.join("\n\n");
    return Self { system_prompt };
  }

  pub fn get_system_prompt(&self) -> &str {
    return &self.system_prompt;
  }
}
