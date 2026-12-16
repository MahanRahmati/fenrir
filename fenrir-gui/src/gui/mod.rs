use gpui::{
  Context, IntoElement, ParentElement, Render, Styled, Window, div, rgb,
};

pub struct Gui {
  text: &'static str,
}

impl Gui {
  pub fn new() -> Self {
    return Self::default();
  }
}

impl Default for Gui {
  fn default() -> Self {
    return Self { text: "Fenrir" };
  }
}

impl Render for Gui {
  fn render(
    &mut self,
    _window: &mut Window,
    _cx: &mut Context<Self>,
  ) -> impl IntoElement {
    div()
      .size_full()
      .flex()
      .items_center()
      .justify_center()
      .text_2xl()
      .text_color(rgb(0xffffff))
      .child(self.text)
  }
}
