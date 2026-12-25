use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time;

use crate::files::operations;
use crate::hook_manager::hook::{HookContext, ToolResultContext};
use crate::tool_manager::PATCH_FILE_TOOL_NAME;
use crate::utils::path::resolve_path;
use crate::utils::process;
use crate::vlog;

pub struct PatchedFile {
  pub path: String,
  pub cwd: PathBuf,
}

pub async fn run_steps(
  hook: &str,
  program: &str,
  steps: &[&[&str]],
  context: &HookContext<'_>,
  cwd: &Path,
) -> String {
  for &args in steps {
    let failure = run_command(hook, program, args, context, Some(cwd)).await;
    if !failure.is_empty() {
      return failure;
    }
  }
  return String::new();
}

pub async fn run_command(
  hook: &str,
  program: &str,
  args: &[&str],
  context: &HookContext<'_>,
  cwd: Option<&Path>,
) -> String {
  let timeout = Duration::from_secs(context.config.hooks.hook_timeout_seconds);
  let command = if args.is_empty() {
    program.to_string()
  } else {
    format!("{program} {}", args.join(" "))
  };

  vlog!("Hook '{}' running '{}'", hook, command);

  let output = match time::timeout(timeout, process::run(program, args, cwd))
    .await
  {
    Ok(Ok(output)) => output,
    Ok(Err(reason)) => {
      return format!("\n\nHook '{hook}' failed to run '{command}': {reason}");
    }
    Err(_) => {
      return format!("\n\nHook '{hook}' timed out while running '{command}'");
    }
  };

  if output.exit_code.is_success() {
    return String::new();
  }

  let stderr = output.stderr.trim();
  let stdout = output.stdout.trim();
  let details = if !stderr.is_empty() {
    stderr
  } else if !stdout.is_empty() {
    stdout
  } else {
    "command exited with a non-zero status."
  };

  return format!("\n\n[{hook} hook] {command} failed:\n{details}");
}

pub async fn file_exists_in(cwd: &Path, name: &str) -> bool {
  let path = cwd.join(name);
  return operations::file_exists(&path.to_string_lossy()).await;
}

pub fn patched_file(
  context: &HookContext<'_>,
  tool_result: &ToolResultContext<'_>,
  extensions: &[&str],
) -> Option<PatchedFile> {
  if *tool_result.error || tool_result.name != PATCH_FILE_TOOL_NAME {
    return None;
  }
  let value: serde_json::Value =
    serde_json::from_str(tool_result.arguments).ok()?;
  let path = value.get("path")?.as_str()?;
  let extension = Path::new(path).extension()?.to_str()?;
  if !extensions
    .iter()
    .any(|allowed| extension.eq_ignore_ascii_case(allowed))
  {
    return None;
  }
  let cwd = Path::new(context.cwd);
  let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
  let resolved = resolve_path(path, &cwd);
  if !resolved.starts_with(&cwd) {
    return None;
  }
  return Some(PatchedFile {
    path: resolved.to_string_lossy().to_string(),
    cwd,
  });
}
