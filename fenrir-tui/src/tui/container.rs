use ratatui::buffer::{Buffer, CellWidth};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Paragraph, Widget, Wrap};

use crate::tui::icon::{
  BORDER_HORIZONTAL, BORDER_LEFT_JUNCTION, BORDER_RIGHT_JUNCTION,
};

pub struct Container<'a> {
  title: Option<String>,
  text: Text<'a>,
  color: Option<Color>,
  style: Option<Style>,
  footer: Option<Footer>,
  trim: bool,
  bordered: bool,
}

pub struct Footer {
  footer: String,
  style: Option<Style>,
}

impl Footer {
  pub fn new(footer: String, style: Option<Style>) -> Self {
    return Self { footer, style };
  }
}

pub struct ContainerBuilder<'a> {
  title: Option<String>,
  text: Text<'a>,
  color: Option<Color>,
  style: Option<Style>,
  footer: Option<Footer>,
  trim: bool,
  bordered: bool,
}

impl<'a> ContainerBuilder<'a> {
  pub fn title<T: Into<String>>(mut self, title: T) -> Self {
    self.title = Some(title.into());
    return self;
  }

  pub fn color(mut self, color: Color) -> Self {
    self.color = Some(color);
    return self;
  }

  pub fn style(mut self, style: Style) -> Self {
    self.style = Some(style);
    return self;
  }

  pub fn footer(mut self, footer: Footer) -> Self {
    self.footer = Some(footer);
    return self;
  }

  pub fn trim(mut self, trim: bool) -> Self {
    self.trim = trim;
    return self;
  }

  pub fn borderless(mut self) -> Self {
    self.bordered = false;
    return self;
  }

  pub fn build(self) -> Container<'a> {
    return Container {
      title: self.title,
      text: self.text,
      color: self.color,
      style: self.style,
      footer: self.footer,
      trim: self.trim,
      bordered: self.bordered,
    };
  }
}

impl<'a> Container<'a> {
  pub fn builder<T>(text: T) -> ContainerBuilder<'a>
  where
    T: Into<Text<'a>>,
  {
    return ContainerBuilder {
      title: None,
      text: text.into(),
      color: None,
      style: None,
      footer: None,
      trim: true,
      bordered: true,
    };
  }

  fn body_lines(&self) -> Vec<Line<'a>> {
    if let Some(style) = self.style {
      return self
        .text
        .lines
        .iter()
        .map(|line| line.clone().patch_style(style))
        .collect();
    }
    return self.text.lines.clone();
  }

  fn title_lines(&self, width: u16) -> Vec<Line<'_>> {
    let title = match &self.title {
      Some(title) => title,
      None => return Vec::new(),
    };
    let mut line = Line::from(title.as_str());
    if let Some(style) = self.style {
      line = line.patch_style(style);
    }
    return vec![line, self.separator(width)];
  }

  fn footer_lines(&self, width: u16) -> Vec<Line<'_>> {
    let footer = match &self.footer {
      Some(footer) => footer,
      None => return Vec::new(),
    };
    let text = truncate_to_width(&footer.footer, width as usize);
    let line = match footer.style {
      Some(style) => Line::from(Span::styled(text, style)),
      None => Line::from(text),
    };
    return vec![self.separator(width), line];
  }

  fn content_width(&self, width: u16) -> u16 {
    if self.bordered {
      return width.saturating_sub(2);
    }
    return width;
  }

  fn border_style(&self) -> Style {
    return match self.color {
      Some(color) => Style::new().fg(color),
      None => Style::default(),
    };
  }

  fn lines(&self, width: u16) -> Vec<Line<'_>> {
    let mut lines = self.title_lines(width);
    lines.extend(self.body_lines());
    lines.extend(self.footer_lines(width));
    return lines;
  }

  fn paragraph(&self, width: u16) -> Paragraph<'_> {
    let inner_width = self.content_width(width).max(1);
    let paragraphs =
      Paragraph::new(self.lines(inner_width)).wrap(Wrap { trim: self.trim });
    if !self.bordered {
      return paragraphs;
    }
    let block = Block::bordered()
      .border_type(BorderType::Rounded)
      .border_style(self.border_style());
    return paragraphs.block(block);
  }

  fn render_into(&self, area: Rect, buf: &mut Buffer) {
    self.paragraph(area.width).render(area, buf);
    if !self.bordered || area.width < 2 || area.height < 4 {
      return;
    }
    let style = self.border_style();
    let inner_width = self.content_width(area.width).max(1);
    let inner_bottom = area.bottom().saturating_sub(1);
    let mut y = area.y + 1;
    for line in self.lines(inner_width) {
      let rows = Paragraph::new(line.clone())
        .wrap(Wrap { trim: self.trim })
        .line_count(inner_width) as u16;
      if y < inner_bottom && is_separator_line(&line, inner_width) {
        set_junction(buf, area.x, y, BORDER_LEFT_JUNCTION, style);
        set_junction(
          buf,
          area.right().saturating_sub(1),
          y,
          BORDER_RIGHT_JUNCTION,
          style,
        );
      }
      y = y.saturating_add(rows);
    }
  }

  pub fn line_count(&self, width: u16) -> usize {
    return self.paragraph(width).line_count(self.content_width(width));
  }

  pub fn render_lines(&self, width: u16) -> Vec<Line<'static>> {
    let height = self.line_count(width);
    if width == 0 || height == 0 {
      return Vec::new();
    }
    let area = Rect::new(0, 0, width, height as u16);
    let mut buffer = Buffer::empty(area);
    self.render_into(area, &mut buffer);
    return buffer_lines(&buffer);
  }

  fn separator(&self, width: u16) -> Line<'static> {
    let separator = BORDER_HORIZONTAL.repeat(width as usize);
    let mut style = Style::default();
    if let Some(color) = self.color {
      style = style.fg(color);
    }
    let line = Line::from(Span::styled(separator, style));
    return line;
  }
}

fn truncate_to_width(text: &str, max_width: usize) -> String {
  let span = Span::raw(text);
  if span.width() <= max_width {
    return text.to_string();
  }
  if max_width == 0 {
    return String::new();
  }
  if max_width == 1 {
    return "…".to_string();
  }
  let mut result = String::new();
  let mut width = 0;
  for grapheme in span.styled_graphemes(Style::default()) {
    let grapheme_width = Span::raw(grapheme.symbol).width();
    if width + grapheme_width > max_width - 1 {
      break;
    }
    result.push_str(grapheme.symbol);
    width += grapheme_width;
  }
  result.push('…');
  return result;
}

fn buffer_lines(buffer: &Buffer) -> Vec<Line<'static>> {
  let mut lines = Vec::with_capacity(buffer.area.height as usize);
  for y in buffer.area.top()..buffer.area.bottom() {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut x = buffer.area.left();
    while x < buffer.area.right() {
      let cell = &buffer[(x, y)];
      let width = cell.symbol().cell_width();
      if width == 0 {
        x += 1;
        continue;
      }
      let style = cell.style();
      if let Some(last) = spans.last_mut()
        && last.style == style
      {
        last.content.to_mut().push_str(cell.symbol());
      } else {
        spans.push(Span::styled(cell.symbol().to_string(), style));
      }
      x += width;
    }
    lines.push(Line::from(spans));
  }
  return lines;
}

fn is_separator_line(line: &Line<'_>, width: u16) -> bool {
  if line.spans.len() != 1 {
    return false;
  }
  let content = &line.spans[0].content;
  return content.chars().count() == width as usize
    && content
      .chars()
      .all(|character| BORDER_HORIZONTAL.contains(character));
}

fn set_junction(buf: &mut Buffer, x: u16, y: u16, symbol: &str, style: Style) {
  let cell = &mut buf[(x, y)];
  cell.set_symbol(symbol);
  cell.set_style(style);
}

impl Widget for Container<'_> {
  fn render(self, area: Rect, buf: &mut Buffer) {
    self.render_into(area, buf);
  }
}
