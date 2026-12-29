use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use jiff::ZonedDateTime;

use crate::utils::xdg;

pub fn is_path_within(path_str: &str, cwd: &Path) -> bool {
  return resolve_path(path_str, cwd).starts_with(cwd);
}

pub fn resolve_path(path_str: &str, cwd: &Path) -> PathBuf {
  let expanded = expand_tilde(path_str);
  let path = Path::new(&expanded);
  let resolved = if path.is_relative() {
    cwd.join(path)
  } else {
    path.to_path_buf()
  };

  return match std::fs::canonicalize(&resolved) {
    Ok(p) => p,
    Err(_) => normalize(&resolved),
  };
}

fn expand_tilde(path_str: &str) -> PathBuf {
  let Some(home) = xdg::home_dir() else {
    return PathBuf::from(path_str);
  };

  if path_str == "~" {
    return home;
  }

  return match path_str.strip_prefix("~/") {
    Some(rest) => home.join(rest),
    None => PathBuf::from(path_str),
  };
}

fn normalize(path: &Path) -> PathBuf {
  let mut result = PathBuf::new();
  for component in path.components() {
    match component {
      Component::ParentDir => {
        result.pop();
      }
      Component::CurDir => {}
      component => result.push(component),
    }
  }
  return result;
}

pub fn data_dir(name: &str) -> Result<PathBuf> {
  let data_home =
    xdg::data_home().context("Cannot determine the fenrir data directory")?;
  return Ok(data_home.join(name));
}

pub fn is_directory_destination(path: &Path, raw: &str) -> bool {
  return path.is_dir()
    || raw.ends_with(std::path::MAIN_SEPARATOR)
    || path.extension().is_none();
}

pub fn timestamped_name(prefix: &str, suffix: &str) -> String {
  let timestamp = ZonedDateTime::now().strftime("%Y-%m-%d_%H-%M-%S");
  return format!("{prefix}_{timestamp}{suffix}");
}

pub fn to_relative_path(path: &str) -> String {
  if let Some(home) = xdg::home_dir()
    && let Some(home) = home.to_str()
    && path.starts_with(home)
  {
    return format!("~{}", &path[home.len()..]);
  }
  return path.to_string();
}
