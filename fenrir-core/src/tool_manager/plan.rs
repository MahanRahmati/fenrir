use anyhow::{Context, Result, bail};

use crate::persona_manager::PLAN_PERSONA;
use crate::session_manager::session::Session;
use crate::tool_manager::helpers::get_param;
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};

pub const PLAN_TOOL_NAME: &str = "plan";

pub struct PlanTool;

#[async_trait::async_trait]
impl Tool for PlanTool {
  fn name(&self) -> &str {
    return PLAN_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Ask the read-only Plan persona to investigate a request and return a step-by-step plan without changing files.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "task": {
          "type": "string",
          "description": "The goal or request to plan, including any constraints and context"
        },
      },
      "required": ["task"],
    });
  }

  fn is_read_only(&self) -> bool {
    return true;
  }

  async fn execute(
    &self,
    params: ToolParams,
    context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let task = get_param::<String>(&params, PLAN_TOOL_NAME, "task")?;
    let task = task.trim();
    if task.is_empty() {
      bail!("Task cannot be empty");
    }
    let model = context
      .provider_manager
      .large_model()
      .unwrap_or_else(|| context.model.clone());
    let report = Session::run_subagent(context, &PLAN_PERSONA, task, &model)
      .await
      .context("Failed to plan")?;
    return Ok(report);
  }
}
