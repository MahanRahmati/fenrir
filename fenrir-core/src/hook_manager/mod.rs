mod go;
mod helpers;
pub mod hook;
mod lua;
mod prettier;
mod rust;
mod templ;
mod toml;
mod tool_approval;

use crate::config::Config;
use crate::hook_manager::go::GoHook;
use crate::hook_manager::hook::{
  HookContext, HookDecision, PostToolHook, PreToolHook, ToolCallContext,
  ToolResultContext,
};
use crate::hook_manager::lua::LuaHook;
use crate::hook_manager::prettier::PrettierHook;
use crate::hook_manager::rust::RustHook;
use crate::hook_manager::templ::TemplHook;
use crate::hook_manager::toml::TomlHook;
use crate::hook_manager::tool_approval::ToolApprovalHook;

pub struct HookManager {
  pre_tool_use_hooks: Vec<Box<dyn PreToolHook>>,
  post_tool_use_hooks: Vec<Box<dyn PostToolHook>>,
}

impl HookManager {
  pub fn new(config: &Config) -> Self {
    let pre_tool_use_hooks: Vec<Box<dyn PreToolHook>> =
      vec![Box::new(ToolApprovalHook)];
    let mut post_tool_use_hooks: Vec<Box<dyn PostToolHook>> = Vec::new();
    if config.hooks.rust {
      post_tool_use_hooks.push(Box::new(RustHook));
    }
    if config.hooks.go {
      post_tool_use_hooks.push(Box::new(GoHook));
    }
    if config.hooks.css {
      post_tool_use_hooks.push(Box::new(PrettierHook::new("css", &["css"])));
    }
    if config.hooks.html {
      post_tool_use_hooks.push(Box::new(PrettierHook::new("html", &["html"])));
    }
    if config.hooks.js {
      post_tool_use_hooks.push(Box::new(PrettierHook::new(
        "js",
        &["js", "jsx", "mjs", "cjs"],
      )));
    }
    if config.hooks.json {
      post_tool_use_hooks.push(Box::new(PrettierHook::new("json", &["json"])));
    }
    if config.hooks.jsonc {
      post_tool_use_hooks
        .push(Box::new(PrettierHook::new("jsonc", &["jsonc"])));
    }
    if config.hooks.lua {
      post_tool_use_hooks.push(Box::new(LuaHook));
    }
    if config.hooks.markdown {
      post_tool_use_hooks
        .push(Box::new(PrettierHook::new("markdown", &["md", "markdown"])));
    }
    if config.hooks.templ {
      post_tool_use_hooks.push(Box::new(TemplHook));
    }
    if config.hooks.toml {
      post_tool_use_hooks.push(Box::new(TomlHook));
    }
    if config.hooks.yaml {
      post_tool_use_hooks
        .push(Box::new(PrettierHook::new("yaml", &["yaml", "yml"])));
    }
    return Self {
      pre_tool_use_hooks,
      post_tool_use_hooks,
    };
  }

  pub async fn pre_tool_use(
    &self,
    context: &HookContext<'_>,
    tool_call: &ToolCallContext<'_>,
  ) -> HookDecision {
    for hook in &self.pre_tool_use_hooks {
      match hook.handle(context, tool_call).await {
        HookDecision::Continue => continue,
        decision => return decision,
      }
    }
    return HookDecision::Continue;
  }

  pub async fn post_tool_use(
    &self,
    context: &HookContext<'_>,
    tool_result: &ToolResultContext<'_>,
  ) -> String {
    let mut failure = String::new();
    for hook in &self.post_tool_use_hooks {
      failure.push_str(&hook.handle(context, tool_result).await);
    }
    return failure;
  }
}
