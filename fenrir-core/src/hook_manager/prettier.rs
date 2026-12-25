use crate::hook_manager::helpers::{self, patched_file};
use crate::hook_manager::hook::{HookContext, PostToolHook, ToolResultContext};

pub struct PrettierHook {
  name: &'static str,
  extensions: &'static [&'static str],
}

impl PrettierHook {
  pub const fn new(
    name: &'static str,
    extensions: &'static [&'static str],
  ) -> Self {
    return Self { name, extensions };
  }
}

#[async_trait::async_trait]
impl PostToolHook for PrettierHook {
  fn name(&self) -> &str {
    return self.name;
  }

  async fn handle(
    &self,
    context: &HookContext<'_>,
    tool_result: &ToolResultContext<'_>,
  ) -> String {
    let Some(file) = patched_file(context, tool_result, self.extensions) else {
      return String::new();
    };

    return helpers::run_command(
      self.name,
      "prettier",
      &[
        "--write",
        "--no-semi",
        "--single-quote",
        "--jsx-single-quote",
        file.path.as_str(),
      ],
      context,
      Some(&file.cwd),
    )
    .await;
  }
}
