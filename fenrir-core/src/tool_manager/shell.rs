use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::tool_manager::helpers::{get_optional_param, get_param};
use crate::tool_manager::tool::{Tool, ToolContext, ToolParams};
use crate::utils::process;

pub const SHELL_TOOL_NAME: &str = "shell";

const SHELL_ENV_VARS: &[&str] = &[
  "PATH",
  "HOME",
  "USER",
  "TERM",
  "LANG",
  "TMPDIR",
  "XDG_CONFIG_HOME",
  "XDG_CACHE_HOME",
  "XDG_DATA_HOME",
  "XDG_STATE_HOME",
  "CARGO_HOME",
  "RUSTUP_HOME",
  "GOPATH",
  "GOMODCACHE",
  "NPM_CONFIG_USERCONFIG",
];

pub struct ShellTool;

#[async_trait::async_trait]
impl Tool for ShellTool {
  fn name(&self) -> &str {
    return SHELL_TOOL_NAME;
  }

  fn description(&self) -> &str {
    return "Run a program with arguments in the current working directory. There is no shell: pipes, redirections, globs, and variable expansion do not work.";
  }

  fn parameters(&self) -> serde_json::Value {
    return serde_json::json!({
      "type": "object",
      "properties": {
        "program": {
          "type": "string",
          "description": "Program to execute"
        },
        "args": {
          "type": "array",
          "items": {"type": "string"},
          "description": "Arguments passed to the program"
        },
        "timeout_seconds": {
          "type": "integer",
          "description": "Optional timeout in seconds, clamped to the configured shell timeout"
        },
        "stdin": {
          "type": "string",
          "description": "Text written to the program's stdin, then stdin is closed"
        }
      },
      "required": ["program"],
    });
  }

  fn is_read_only(&self) -> bool {
    return false;
  }

  async fn execute(
    &self,
    params: ToolParams,
    context: &mut ToolContext<'_>,
  ) -> Result<String> {
    let program = get_param::<String>(&params, SHELL_TOOL_NAME, "program")?;
    if program.trim().is_empty() {
      bail!("Parameter 'program' for shell must not be empty");
    }
    let args = parse_args(&params)?;
    let timeout_seconds =
      parse_timeout(&params, context.config.shell.timeout_seconds)?;
    let stdin = get_optional_param::<String>(&params, SHELL_TOOL_NAME, "stdin");
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = process::run_with_allowed_env(
      &program,
      &arg_refs,
      Some(Path::new(context.cwd)),
      SHELL_ENV_VARS,
      Some(Duration::from_secs(timeout_seconds)),
      stdin.as_deref(),
    )
    .await?;
    if output.timed_out {
      bail!("Command killed after {timeout_seconds} seconds.");
    }
    let text = format_output(&output, context.config.shell.output_max_bytes);
    if !output.exit_code.is_success() {
      let code = output.exit_code.code();
      if text.is_empty() {
        bail!("Command failed with exit code {code}.");
      }
      bail!("{text}\nExit code: {code}");
    }
    return Ok(text);
  }
}

const DENIED_WRAPPERS: &[&str] = &["env", "xargs", "nohup", "timeout", "nice"];

pub fn denied_reason(params: &ToolParams, deny: &[String]) -> Option<String> {
  let program = params.get("program")?;
  if program.contains('/') {
    return Some(format!(
      "Denied: program '{program}' must be a bare name without '/'."
    ));
  }
  if DENIED_WRAPPERS.contains(&program.as_str()) {
    return Some(format!("Denied: {program} is not allowed."));
  }
  let tool = match program.as_str() {
    "cat" | "head" | "tail" | "less" | "more" => Some("read_file"),
    "ls" | "tree" | "exa" => Some("list_directories"),
    "find" | "fd" => Some("find_file"),
    "grep" | "rg" | "ag" | "ack" => Some("find_text"),
    "rm" | "sed" | "awk" => Some("patch_file"),
    "date" => Some("date_time"),
    _ => None,
  };
  if let Some(tool) = tool {
    return Some(format!(
      "Denied: {program} duplicates the {tool} tool. Use {tool} instead."
    ));
  }
  if deny.iter().any(|name| name == program) {
    return Some(format!("Denied: {program} is not allowed."));
  }
  return None;
}

pub fn is_allowed(params: &ToolParams, allow: &[String]) -> bool {
  let Some(program) = params.get("program") else {
    return false;
  };
  if program.trim().is_empty() {
    return false;
  }
  return allow.iter().any(|name| name == program);
}

pub fn approval_message(params: &ToolParams) -> String {
  let command = format_command(params);
  match get_optional_param::<String>(params, SHELL_TOOL_NAME, "stdin") {
    Some(stdin) => {
      format!("Run command: {command:?} with stdin: {stdin:?}")
    }
    None => format!("Run command: {command:?}"),
  }
}

pub fn format_command(params: &ToolParams) -> String {
  let program = params
    .get("program")
    .map(String::as_str)
    .filter(|value| !value.trim().is_empty())
    .unwrap_or("(missing program)");
  let args = parse_args(params).unwrap_or_default();
  if args.is_empty() {
    return program.to_string();
  }
  let args: Vec<String> = args.iter().map(|arg| quote_arg(arg)).collect();
  return format!("{program} {}", args.join(" "));
}

fn quote_arg(arg: &str) -> String {
  if arg.is_empty()
    || arg
      .chars()
      .any(|c| c.is_whitespace() || c == '"' || c == '\'')
  {
    return format!("\"{}\"", arg.replace('\\', "\\\\").replace('"', "\\\""));
  }
  return arg.to_string();
}

fn parse_timeout(params: &ToolParams, max_seconds: u64) -> Result<u64> {
  let Some(value) =
    get_optional_param::<i64>(params, SHELL_TOOL_NAME, "timeout_seconds")
  else {
    return Ok(max_seconds);
  };
  if value <= 0 {
    bail!("Parameter 'timeout_seconds' for shell must be greater than 0");
  }
  return Ok((value as u64).min(max_seconds));
}

fn parse_args(params: &ToolParams) -> Result<Vec<String>> {
  let Some(raw) = params.get("args") else {
    return Ok(Vec::new());
  };
  if raw.trim().is_empty() {
    return Ok(Vec::new());
  }
  let value: serde_json::Value = serde_json::from_str(raw)
    .context("Parameter 'args' for shell must be an array of strings")?;
  if value.is_null() {
    return Ok(Vec::new());
  }
  let args: Vec<String> = serde_json::from_value(value)
    .context("Parameter 'args' for shell must be an array of strings")?;
  return Ok(args);
}

fn format_output(output: &process::Output, max_bytes: usize) -> String {
  let mut parts = Vec::new();
  let stdout = output.stdout.trim_end();
  if !stdout.is_empty() {
    parts.push(stdout);
  }
  let stderr = output.stderr.trim_end();
  if !stderr.is_empty() {
    parts.push(stderr);
  }
  return truncate_output(&parts.join("\n"), max_bytes);
}

fn truncate_output(text: &str, max_bytes: usize) -> String {
  if max_bytes == 0 {
    return String::new();
  }
  if text.len() <= max_bytes {
    return text.to_string();
  }
  let reserve = format!("\n[... {} bytes omitted ...]\n", text.len()).len();
  let budget = max_bytes.saturating_sub(reserve);
  let start_budget = budget / 2;
  let end_budget = budget - start_budget;
  let start = &text[..floor_char_boundary(text, start_budget)];
  let end_start =
    ceil_char_boundary(text, text.len().saturating_sub(end_budget));
  let omitted = end_start - start.len();
  let end = &text[end_start..];
  return format!("{start}\n[... {omitted} bytes omitted ...]\n{end}");
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
  if index >= text.len() {
    return text.len();
  }
  while index > 0 && !text.is_char_boundary(index) {
    index -= 1;
  }
  return index;
}

fn ceil_char_boundary(text: &str, mut index: usize) -> usize {
  if index >= text.len() {
    return text.len();
  }
  while index < text.len() && !text.is_char_boundary(index) {
    index += 1;
  }
  return index;
}
