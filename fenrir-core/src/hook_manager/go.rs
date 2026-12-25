use crate::hook_manager::helpers::{self, patched_file};
use crate::hook_manager::hook::{HookContext, PostToolHook, ToolResultContext};

pub struct GoHook;

static STEPS: &[&[&str]] = &[
  &["fmt", "./..."],
  &["vet", "./..."],
  &["build", "-o", "/dev/null", "./..."],
];

#[async_trait::async_trait]
impl PostToolHook for GoHook {
  fn name(&self) -> &str {
    return "go";
  }

  async fn handle(
    &self,
    context: &HookContext<'_>,
    tool_result: &ToolResultContext<'_>,
  ) -> String {
    let Some(file) = patched_file(context, tool_result, &["go"]) else {
      return String::new();
    };

    if !helpers::file_exists_in(&file.cwd, "go.mod").await {
      return String::new();
    }

    return helpers::run_steps(self.name(), "go", STEPS, context, &file.cwd)
      .await;
  }
}
