use std::path::Path;

use tokio::sync::oneshot;

use crate::engine::protocol::{ApprovalDecision, ServerEvent, SessionEvent};
use crate::hook_manager::hook::{
  HookContext, HookDecision, PreToolHook, ToolCallContext,
};
use crate::session_manager::{ToolApprovalRequest, ToolApprovalStatus};
use crate::tool_manager::{
  SHELL_TOOL_NAME, WEB_SEARCH_TOOL_NAME, approval_message, denied_reason,
  is_allowed, web_search_approval_message,
};
use crate::utils::path::is_path_within;
use crate::vlog;

pub struct ToolApprovalHook;

#[async_trait::async_trait]
impl PreToolHook for ToolApprovalHook {
  fn name(&self) -> &str {
    return "tool_approval";
  }

  async fn handle(
    &self,
    context: &HookContext<'_>,
    tool_call: &ToolCallContext<'_>,
  ) -> HookDecision {
    vlog!(
      "Hook '{}' handling PreToolUse for session {}",
      self.name(),
      context.session_id,
    );

    if !context.persona.allowed_tools().allows(tool_call.name) {
      return HookDecision::Deny {
        reason: format!(
          "Tool '{}' is not available for the current persona. Use only the tools available to this persona.",
          tool_call.name
        ),
        error: true,
      };
    }

    if tool_call.name == SHELL_TOOL_NAME {
      if let Some(reason) =
        denied_reason(tool_call.params, &context.config.shell.deny)
      {
        return HookDecision::Deny {
          reason,
          error: true,
        };
      }
      if is_allowed(tool_call.params, &context.config.shell.allow) {
        return HookDecision::Allow;
      }
    }

    let message = if tool_call.name == SHELL_TOOL_NAME {
      approval_message(tool_call.params)
    } else if tool_call.name == WEB_SEARCH_TOOL_NAME {
      web_search_approval_message(tool_call.params)
    } else {
      let Some(is_read_only) = tool_call.is_read_only else {
        return HookDecision::Allow;
      };

      if is_read_only {
        return HookDecision::Allow;
      }

      let Some(path) = tool_call.params.get("path") else {
        return HookDecision::Allow;
      };

      let cwd = Path::new(context.cwd);
      let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());

      if is_path_within(path, &cwd) {
        return HookDecision::Allow;
      }

      if context.config.general.restrict_write_tools_to_cwd {
        return HookDecision::Deny {
          reason: format!(
            "Tool '{}' was blocked: the target path '{}' is outside the current working directory. Tools are restricted to the current working directory; retry with a path inside it.",
            tool_call.name, path
          ),
          error: true,
        };
      }

      format!("Tool \"{}\" wants to access: {}", tool_call.name, path)
    };

    let message = if context.is_subagent {
      format!("[subagent] {message}")
    } else {
      message
    };

    let tool_call_id = tool_call.id.to_string();
    let request = ToolApprovalRequest::new(
      tool_call_id.clone(),
      context.session_id,
      Some(context.correlation.turn_id),
      tool_call.name.to_string(),
      message.clone(),
    );
    if let Err(e) = context.repository.insert_tool_approval(request).await {
      vlog!("Failed to record tool approval '{tool_call_id}': {e}");
    }

    let (reply, decision) = oneshot::channel();
    let requested = context
      .events
      .send(SessionEvent::ApprovalRequest {
        event: ServerEvent::ToolApprovalRequest {
          correlation: context.correlation,
          tool_call_id: tool_call_id.clone(),
          tool_name: tool_call.name.to_string(),
          message,
        },
        reply,
      })
      .await
      .is_ok();

    let status = if !requested {
      ToolApprovalStatus::Denied
    } else {
      tokio::select! {
        biased;
        _ = context.cancel.cancelled() => ToolApprovalStatus::Denied,
        result = decision => match result {
          Ok(ApprovalDecision::Approved) => ToolApprovalStatus::Approved,
          _ => ToolApprovalStatus::Denied,
        },
      }
    };

    if let Err(e) = context
      .repository
      .resolve_tool_approval(&tool_call_id, status)
      .await
    {
      vlog!("Failed to resolve tool approval '{tool_call_id}': {e}");
    }

    let _ = context
      .events
      .send(SessionEvent::Event(ServerEvent::ToolApprovalResult {
        correlation: context.correlation,
        tool_call_id: tool_call_id.clone(),
        status,
      }))
      .await;

    if status == ToolApprovalStatus::Approved {
      return HookDecision::Allow;
    }

    return HookDecision::Deny {
      reason: format!(
        "Tool '{}' was cancelled by the user. Respect the user's decision; do not retry the same action unless the user asks.",
        tool_call.name
      ),
      error: false,
    };
  }
}
