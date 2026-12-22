use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, BorderType, Borders};

pub struct Sidebar {
  visible: bool,
}

impl Sidebar {
  pub fn new() -> Self {
    return Self { visible: true };
  }

  pub fn draw(
    &self,
    frame: &mut Frame,
    area: Rect,
    focused: bool,
  ) -> Option<Rect> {
    if !self.visible || area.width == 0 || area.height == 0 {
      return None;
    }
    let color = if focused {
      Color::Yellow
    } else {
      Color::DarkGray
    };
    let block = Block::default()
      .borders(Borders::ALL)
      .border_type(BorderType::Rounded)
      .border_style(Style::new().fg(color));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    return Some(inner);
  }

  pub fn toggle(&mut self) {
    self.visible = !self.visible;
  }

  pub fn is_visible(&self) -> bool {
    return self.visible;
  }
}
