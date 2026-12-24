use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::AsyncWriteExt;
use tokio::{process::Command, time};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
  Success,
  NoMatch,
  Error(i32),
}

impl ExitCode {
  pub fn is_success(self) -> bool {
    return matches!(self, ExitCode::Success);
  }

  pub fn is_no_match(self) -> bool {
    return matches!(self, ExitCode::NoMatch);
  }

  pub fn code(self) -> i32 {
    return match self {
      ExitCode::Success => 0,
      ExitCode::NoMatch => 1,
      ExitCode::Error(code) => code,
    };
  }
}

#[derive(Debug)]
pub struct Output {
  pub stdout: String,
  pub stderr: String,
  pub exit_code: ExitCode,
  pub timed_out: bool,
}

pub async fn run(
  program: &str,
  args: &[&str],
  cwd: Option<&Path>,
) -> Result<Output> {
  return run_command(program, args, cwd, None, None, None).await;
}

pub async fn run_with_allowed_env(
  program: &str,
  args: &[&str],
  cwd: Option<&Path>,
  env_vars: &[&str],
  timeout: Option<Duration>,
  stdin: Option<&str>,
) -> Result<Output> {
  return run_command(program, args, cwd, Some(env_vars), timeout, stdin).await;
}

async fn run_command(
  program: &str,
  args: &[&str],
  cwd: Option<&Path>,
  env_vars: Option<&[&str]>,
  timeout: Option<Duration>,
  stdin: Option<&str>,
) -> Result<Output> {
  let mut command = Command::new(program);
  command.args(args);
  if let Some(cwd) = cwd {
    command.current_dir(cwd);
  }
  if let Some(env_vars) = env_vars {
    command.env_clear();
    for name in env_vars {
      if let Some(value) = std::env::var_os(name) {
        command.env(name, value);
      }
    }
  }
  command.process_group(0);
  let mut child = command
    .stdin(if stdin.is_some() {
      Stdio::piped()
    } else {
      Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .context(format!("Failed to execute '{program}'"))?;

  if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
    let input = input.to_string();
    tokio::spawn(async move {
      let _ = pipe.write_all(input.as_bytes()).await;
    });
  }

  let pid = child.id();
  let wait = child.wait_with_output();
  let Some(output) = (match timeout {
    Some(limit) => time::timeout(limit, wait).await.ok(),
    None => Some(wait.await),
  }) else {
    if let Some(pid) = pid {
      kill_process_group(pid);
    }
    return Ok(Output {
      stdout: String::new(),
      stderr: String::new(),
      exit_code: ExitCode::Error(-1),
      timed_out: true,
    });
  };
  let output = output.context(format!("Failed to execute '{program}'"))?;

  let stdout = String::from_utf8_lossy(&output.stdout).to_string();
  let stderr = String::from_utf8_lossy(&output.stderr).to_string();
  let exit_code = match output.status.code() {
    Some(0) => ExitCode::Success,
    Some(1) => ExitCode::NoMatch,
    Some(code) => ExitCode::Error(code),
    None => ExitCode::Error(-1),
  };

  return Ok(Output {
    stdout,
    stderr,
    exit_code,
    timed_out: false,
  });
}

fn kill_process_group(pid: u32) {
  let group = format!("-{pid}");
  let _ = std::process::Command::new("kill")
    .args(["-s", "KILL", &group])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status();
}

#[cfg(target_os = "macos")]
pub async fn osascript(script: &str) -> Result<Output> {
  return run("osascript", &["-e", script], None)
    .await
    .context("Failed to run osascript");
}

#[cfg(target_os = "macos")]
pub fn escape_applescript(text: &str) -> String {
  let mut escaped = String::with_capacity(text.len());
  for c in text.chars() {
    match c {
      '\\' => escaped.push_str("\\\\"),
      '"' => escaped.push_str("\\\""),
      _ => escaped.push(c),
    }
  }
  return escaped;
}

pub fn failure(output: &Output, fallback: &str) -> String {
  let stderr = output.stderr.trim();
  if stderr.is_empty() {
    return fallback.to_string();
  }
  let reason = stderr.to_string();
  #[cfg(target_os = "macos")]
  let mut reason = reason;
  #[cfg(target_os = "macos")]
  {
    if stderr.contains("-1743")
      || stderr.contains("Not authorized")
      || stderr.contains("not allowed assistive access")
    {
      reason.push_str(
        " Grant Fenrir access in System Settings → Privacy & Security → \
         Automation and Accessibility.",
      );
    }
  }
  return reason;
}
