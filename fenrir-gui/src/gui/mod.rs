mod colors;
mod statusline;

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};

use crate::gui::statusline::StatusLine;

pub struct Gui {
  statusline: StatusLine,
}

impl Gui {
  pub fn new(cwd: &str) -> Self {
    return Self {
      statusline: StatusLine::new(cwd),
    };
  }
}

impl Render for Gui {
  fn render(
    &mut self,
    _window: &mut Window,
    _cx: &mut Context<Self>,
  ) -> impl IntoElement {
    return div()
      .size_full()
      .flex()
      .flex_col()
      .child(div().flex_1())
      .child(self.statusline.render());
  }
}
