mod browser;
mod cache;
mod control_keyboard;
mod datetime;
mod find_file;
mod find_text;
mod generate_image;
mod generate_speech;
mod git;
mod goal_check;
mod helpers;
mod list_directories;
mod music;
mod notify;
mod patch_file;
mod plan;
mod preview;
mod project_context;
mod read_file;
mod screenshot;
mod shell;
mod skill;
mod subagent;
mod todo_list;
pub mod tool;
mod weather;
mod web_fetch;
mod web_search;

use std::time::Duration;

use anyhow::{Result, bail};
use tokio::time;

use crate::config::Config;
use crate::persona_manager::ToolAccess;
use crate::skill_manager::SkillRegistry;
pub use crate::tool_manager::browser::BROWSER_TOOL_NAME;
use crate::tool_manager::browser::BrowserTool;
pub use crate::tool_manager::control_keyboard::CONTROL_KEYBOARD_TOOL_NAME;
use crate::tool_manager::control_keyboard::ControlKeyboardTool;
pub use crate::tool_manager::datetime::DATE_TIME_TOOL_NAME;
use crate::tool_manager::datetime::DateTimeTool;
pub use crate::tool_manager::find_file::FIND_FILE_TOOL_NAME;
use crate::tool_manager::find_file::FindFileTool;
pub use crate::tool_manager::find_text::FIND_TEXT_TOOL_NAME;
use crate::tool_manager::find_text::FindTextTool;
pub use crate::tool_manager::generate_image::GENERATE_IMAGE_TOOL_NAME;
use crate::tool_manager::generate_image::GenerateImageTool;
pub use crate::tool_manager::generate_speech::GENERATE_SPEECH_TOOL_NAME;
use crate::tool_manager::generate_speech::GenerateSpeechTool;
pub use crate::tool_manager::git::GIT_TOOL_NAME;
use crate::tool_manager::git::GitTool;
pub use crate::tool_manager::goal_check::GOAL_CHECK_TOOL_NAME;
use crate::tool_manager::goal_check::GoalCheckTool;
pub use crate::tool_manager::helpers::task_summary;
pub use crate::tool_manager::list_directories::LIST_DIRECTORIES_TOOL_NAME;
use crate::tool_manager::list_directories::ListDirectoriesTool;
pub use crate::tool_manager::music::MUSIC_TOOL_NAME;
use crate::tool_manager::music::MusicTool;
pub use crate::tool_manager::notify::NOTIFY_TOOL_NAME;
use crate::tool_manager::notify::NotifyTool;
pub use crate::tool_manager::patch_file::PATCH_FILE_TOOL_NAME;
use crate::tool_manager::patch_file::PatchFileTool;
pub use crate::tool_manager::plan::PLAN_TOOL_NAME;
use crate::tool_manager::plan::PlanTool;
pub use crate::tool_manager::preview::{
  ToolPreview, ToolPreviewLine, ToolPreviewLineKind,
};
pub use crate::tool_manager::project_context::PROJECT_CONTEXT_TOOL_NAME;
use crate::tool_manager::project_context::ProjectContextTool;
pub use crate::tool_manager::read_file::READ_FILE_TOOL_NAME;
use crate::tool_manager::read_file::ReadFileTool;
pub use crate::tool_manager::screenshot::SCREENSHOT_TOOL_NAME;
use crate::tool_manager::screenshot::ScreenshotTool;
use crate::tool_manager::shell::ShellTool;
pub use crate::tool_manager::shell::{
  SHELL_TOOL_NAME, approval_message, denied_reason, format_command, is_allowed,
};
pub use crate::tool_manager::skill::SKILL_TOOL_NAME;
use crate::tool_manager::skill::SkillTool;
pub use crate::tool_manager::subagent::SUBAGENT_TOOL_NAME;
use crate::tool_manager::subagent::SubagentTool;
pub use crate::tool_manager::todo_list::TODO_LIST_TOOL_NAME;
use crate::tool_manager::todo_list::TodoListTool;
use crate::tool_manager::tool::{
  Tool, ToolContext, ToolParams, ToolSpec, parse_tool_params,
};
pub use crate::tool_manager::weather::WEATHER_TOOL_NAME;
use crate::tool_manager::weather::WeatherTool;
pub use crate::tool_manager::web_fetch::WEB_FETCH_TOOL_NAME;
use crate::tool_manager::web_fetch::WebFetchTool;
use crate::tool_manager::web_search::WebSearchTool;
pub use crate::tool_manager::web_search::{
  WEB_SEARCH_TOOL_NAME, approval_message as web_search_approval_message,
};

pub struct ToolManager {
  tools: Vec<Box<dyn Tool>>,
  tool_timeout: Duration,
  skills: SkillRegistry,
}

impl ToolManager {
  pub fn new(
    config: &Config,
    is_subagent: bool,
    skills: SkillRegistry,
  ) -> Self {
    let tool_timeout = Duration::from_secs(config.general.tool_timeout_seconds);
    let mut tools: Vec<Box<dyn Tool>> = Vec::new();
    if config.permissions.datetime {
      tools.push(Box::new(DateTimeTool));
    }
    if config.permissions.read_file {
      tools.push(Box::new(ReadFileTool::new()));
    }
    if config.permissions.patch_file {
      tools.push(Box::new(PatchFileTool));
    }
    if config.permissions.find_file {
      tools.push(Box::new(FindFileTool));
    }
    if config.permissions.find_text {
      tools.push(Box::new(FindTextTool));
    }
    if config.permissions.list_directories {
      tools.push(Box::new(ListDirectoriesTool));
    }
    if config.permissions.project_context {
      tools.push(Box::new(ProjectContextTool));
    }
    if config.permissions.screenshot {
      tools.push(Box::new(ScreenshotTool));
    }
    if config.permissions.generate_image {
      tools.push(Box::new(GenerateImageTool));
    }
    if config.permissions.generate_speech {
      tools.push(Box::new(GenerateSpeechTool));
    }
    if config.permissions.notify {
      tools.push(Box::new(NotifyTool));
    }
    if config.permissions.control_keyboard {
      tools.push(Box::new(ControlKeyboardTool));
    }
    if config.permissions.music {
      tools.push(Box::new(MusicTool));
    }
    if config.permissions.browser {
      tools.push(Box::new(BrowserTool));
    }
    if config.permissions.web_fetch {
      tools.push(Box::new(WebFetchTool));
    }
    if config.permissions.web_search
      && !config.web_search.base_url.trim().is_empty()
    {
      tools.push(Box::new(WebSearchTool::new(
        config.web_search.base_url.trim().to_string(),
      )));
    }
    if config.permissions.todo_list {
      tools.push(Box::new(TodoListTool));
    }
    if config.permissions.weather {
      tools.push(Box::new(WeatherTool::new()));
    }
    if config.permissions.git {
      tools.push(Box::new(GitTool));
    }
    if config.permissions.skill && skills.has_model_invocable() {
      tools.push(Box::new(SkillTool::new(&skills)));
    }
    if config.permissions.shell {
      tools.push(Box::new(ShellTool));
    }
    if !is_subagent && config.subagent.enabled && config.permissions.plan {
      tools.push(Box::new(PlanTool));
    }
    if !is_subagent && config.subagent.enabled {
      tools.push(Box::new(SubagentTool));
    }
    if !is_subagent && config.subagent.enabled && config.permissions.goal_check
    {
      tools.push(Box::new(GoalCheckTool));
    }
    return Self {
      tools,
      tool_timeout,
      skills,
    };
  }

  pub fn skills(&self) -> &SkillRegistry {
    return &self.skills;
  }

  pub fn get_tools_specs(&self, tool_access: ToolAccess) -> Vec<ToolSpec> {
    return self
      .tools
      .iter()
      .filter(|t| tool_access.allows(t.name()))
      .map(|t| t.to_tool_spec())
      .collect();
  }

  pub async fn preview_tool(
    &self,
    name: &str,
    arguments: &str,
  ) -> Option<ToolPreview> {
    let tool = self.find_tool(name)?;
    let params = parse_tool_params(arguments);
    return tool.preview(&params).await;
  }

  pub async fn execute_tool(
    &self,
    name: &str,
    params: ToolParams,
    context: &mut ToolContext<'_>,
  ) -> Result<String> {
    for tool in &self.tools {
      if tool.name() == name {
        return match name {
          SUBAGENT_TOOL_NAME => tool.execute(params, context).await,
          PLAN_TOOL_NAME => tool.execute(params, context).await,
          GOAL_CHECK_TOOL_NAME => tool.execute(params, context).await,
          GENERATE_IMAGE_TOOL_NAME => tool.execute(params, context).await,
          GENERATE_SPEECH_TOOL_NAME => tool.execute(params, context).await,
          SHELL_TOOL_NAME => {
            execute_with_timeout(
              tool.as_ref(),
              params,
              context,
              Duration::from_secs(context.config.shell.timeout_seconds),
              name,
            )
            .await
          }
          _ => {
            execute_with_timeout(
              tool.as_ref(),
              params,
              context,
              self.tool_timeout,
              name,
            )
            .await
          }
        };
      }
    }
    bail!("Could not find tool '{name}'");
  }

  pub fn reset_cache(&self) {
    for tool in &self.tools {
      tool.reset_cache();
    }
  }

  fn find_tool(&self, name: &str) -> Option<&dyn Tool> {
    return self
      .tools
      .iter()
      .find(|t| t.name() == name)
      .map(|t| t.as_ref());
  }

  pub fn is_read_only(&self, name: &str) -> Option<bool> {
    return self.find_tool(name).map(|t| t.is_read_only());
  }
}

async fn execute_with_timeout(
  tool: &dyn Tool,
  params: ToolParams,
  context: &mut ToolContext<'_>,
  timeout: Duration,
  name: &str,
) -> Result<String> {
  return match time::timeout(timeout, tool.execute(params, context)).await {
    Ok(result) => result,
    Err(_) => bail!("Tool '{name}' timed out"),
  };
}

pub fn runs_subagent(name: &str) -> bool {
  return name == SUBAGENT_TOOL_NAME
    || name == GOAL_CHECK_TOOL_NAME
    || name == PLAN_TOOL_NAME;
}
