use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

pub fn wrap(
  segments: Vec<(String, Style)>,
  width: usize,
) -> Vec<Line<'static>> {
  if width == 0 {
    return vec![line_from(segments)];
  }
  let mut wrapper = Wrapper::new(width);
  for (text, style) in segments {
    for character in text.chars() {
      wrapper.push(character, style);
    }
  }
  return wrapper.finish();
}

struct Wrapper {
  width: usize,
  lines: Vec<Line<'static>>,
  current: Vec<(String, Style)>,
  current_width: usize,
  pending_space: Option<Style>,
  word: Word,
}

impl Wrapper {
  fn new(width: usize) -> Self {
    return Self {
      width,
      lines: Vec::new(),
      current: Vec::new(),
      current_width: 0,
      pending_space: None,
      word: Word::new(),
    };
  }

  fn push(&mut self, character: char, style: Style) {
    if character == '\n' {
      self.flush_word();
      self.pending_space = None;
      self.push_line();
    } else if character.is_whitespace() {
      self.flush_word();
      self.pending_space = Some(without_underline(style));
    } else {
      self.word.push(character, style);
    }
  }

  fn flush_word(&mut self) {
    if self.word.segments.is_empty() {
      return;
    }
    let word_width = self.word.width;
    let space_width =
      usize::from(self.pending_space.is_some() && self.current_width > 0);
    if self.current_width > 0
      && self.current_width + space_width + word_width > self.width
    {
      self.push_line();
      self.pending_space = None;
    }
    if let Some(style) = self.pending_space.take()
      && self.current_width > 0
    {
      self.current.push((" ".to_string(), style));
      self.current_width += 1;
    }
    if word_width <= self.width {
      self.current.append(&mut self.word.segments);
      self.current_width += word_width;
    } else {
      let mut segments = std::mem::take(&mut self.word.segments);
      for (text, style) in segments.drain(..) {
        for character in text.chars() {
          let character_width = char_width(character);
          if self.current_width + character_width > self.width
            && self.current_width > 0
          {
            self.push_line();
          }
          self.current.push((character.to_string(), style));
          self.current_width += character_width;
        }
      }
      self.word.segments = segments;
    }
    self.word.width = 0;
  }

  fn push_line(&mut self) {
    self
      .lines
      .push(line_from(std::mem::take(&mut self.current)));
    self.current_width = 0;
  }

  fn finish(mut self) -> Vec<Line<'static>> {
    self.flush_word();
    if !self.current.is_empty() || self.lines.is_empty() {
      self.push_line();
    }
    return self.lines;
  }
}

struct Word {
  segments: Vec<(String, Style)>,
  width: usize,
}

impl Word {
  fn new() -> Self {
    return Self {
      segments: Vec::new(),
      width: 0,
    };
  }

  fn push(&mut self, character: char, style: Style) {
    self.width += char_width(character);
    if let Some((text, last_style)) = self.segments.last_mut()
      && *last_style == style
    {
      text.push(character);
      return;
    }
    self.segments.push((character.to_string(), style));
  }
}

fn without_underline(mut style: Style) -> Style {
  style.add_modifier = style.add_modifier.difference(Modifier::UNDERLINED);
  return style;
}

fn line_from(mut segments: Vec<(String, Style)>) -> Line<'static> {
  while segments
    .last()
    .is_some_and(|(text, _)| text.trim_end().is_empty())
  {
    segments.pop();
  }
  if let Some((text, _)) = segments.last_mut() {
    let trimmed_len = text.trim_end().len();
    text.truncate(trimmed_len);
  }
  return Line::from(spans(segments));
}

fn spans(segments: Vec<(String, Style)>) -> Vec<Span<'static>> {
  let mut spans: Vec<Span<'static>> = Vec::new();
  for (text, style) in segments {
    if text.is_empty() {
      continue;
    }
    if let Some(last) = spans.last_mut()
      && last.style == style
    {
      last.content.to_mut().push_str(&text);
      continue;
    }
    spans.push(Span::styled(text, style));
  }
  return spans;
}

pub fn width(text: &str) -> usize {
  return text.chars().map(char_width).sum();
}

pub fn char_width(character: char) -> usize {
  return UnicodeWidthChar::width(character).unwrap_or(0);
}
