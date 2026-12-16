use gpui::{IntoElement, ParentElement, Styled, div};

use super::colors;
use fenrir_core::utils::path;

pub struct StatusLine {
  cwd: String,
  version: &'static str,
}

impl StatusLine {
  pub fn new(cwd: &str) -> Self {
    return Self {
      cwd: path::to_relative_path(cwd),
      version: env!("CARGO_PKG_VERSION"),
    };
  }

  pub fn render(&self) -> impl IntoElement {
    return div()
      .flex()
      .flex_row()
      .w_full()
      .items_center()
      .justify_between()
      .px_4()
      .py_2()
      .text_sm()
      .text_color(colors::FG)
      .child(self.cwd.clone())
      .child(format!("v{}", self.version));
  }
}
