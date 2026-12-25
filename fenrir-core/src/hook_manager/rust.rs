use crate::hook_manager::helpers::{self, patched_file};
use crate::hook_manager::hook::{HookContext, PostToolHook, ToolResultContext};

pub struct RustHook;

static STEPS: &[&[&str]] = &[&["fmt"], &["check"], &["clippy"]];

#[async_trait::async_trait]
impl PostToolHook for RustHook {
  fn name(&self) -> &str {
    return "rust";
  }

  async fn handle(
    &self,
    context: &HookContext<'_>,
    tool_result: &ToolResultContext<'_>,
  ) -> String {
    let Some(file) = patched_file(context, tool_result, &["rs"]) else {
      return String::new();
    };

    if !helpers::file_exists_in(&file.cwd, "Cargo.toml").await {
      return String::new();
    }

    return helpers::run_steps(self.name(), "cargo", STEPS, context, &file.cwd)
      .await;
  }
}
