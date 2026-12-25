use crate::hook_manager::helpers::{self, patched_file};
use crate::hook_manager::hook::{HookContext, PostToolHook, ToolResultContext};

pub struct TemplHook;

#[async_trait::async_trait]
impl PostToolHook for TemplHook {
  fn name(&self) -> &str {
    return "templ";
  }

  async fn handle(
    &self,
    context: &HookContext<'_>,
    tool_result: &ToolResultContext<'_>,
  ) -> String {
    let Some(file) = patched_file(context, tool_result, &["templ"]) else {
      return String::new();
    };

    return helpers::run_command(
      self.name(),
      "templ",
      &["fmt", file.path.as_str()],
      context,
      Some(&file.cwd),
    )
    .await;
  }
}
