use ratatui::style::Style;
use ratatui::text::Span;

const ELLIPSIS: &str = "…";

pub fn display_width(text: &str) -> usize {
  return Span::raw(text).width();
}

#[derive(Clone, Copy)]
pub enum Truncation {
  End,
  PathStart,
}

pub fn truncate_end(text: &str, max_width: usize) -> String {
  return truncate_end_with(text, max_width, ELLIPSIS);
}

pub fn truncate_end_with(text: &str, max_width: usize, suffix: &str) -> String {
  let span = Span::raw(text);
  if span.width() <= max_width {
    return text.to_string();
  }
  if max_width == 0 {
    return String::new();
  }
  let suffix_width = display_width(suffix);
  if suffix_width > 0 && max_width <= suffix_width {
    if max_width == suffix_width {
      return suffix.to_string();
    }
    return ".".repeat(max_width);
  }
  let budget = max_width - suffix_width;
  let mut result = String::new();
  let mut width = 0;
  for grapheme in span.styled_graphemes(Style::default()) {
    let grapheme_width = Span::raw(grapheme.symbol).width();
    if width + grapheme_width > budget {
      break;
    }
    result.push_str(grapheme.symbol);
    width += grapheme_width;
  }
  result.push_str(suffix);
  return result;
}

pub fn truncate(
  text: &str,
  max_width: usize,
  truncation: Truncation,
) -> String {
  return match truncation {
    Truncation::End => truncate_end(text, max_width),
    Truncation::PathStart => truncate_path_start(text, max_width),
  };
}

fn truncate_start(text: &str, max_width: usize) -> String {
  if display_width(text) <= max_width {
    return text.to_string();
  }
  if max_width == 0 {
    return String::new();
  }
  if max_width == 1 {
    return ELLIPSIS.to_string();
  }
  let budget = max_width - 1;
  let span = Span::raw(text);
  let graphemes: Vec<&str> = span
    .styled_graphemes(Style::default())
    .map(|grapheme| grapheme.symbol)
    .collect();
  let mut tail = Vec::new();
  let mut width = 0;
  for grapheme in graphemes.iter().rev() {
    let grapheme_width = display_width(grapheme);
    if width + grapheme_width > budget {
      break;
    }
    tail.push(*grapheme);
    width += grapheme_width;
  }
  let mut result = String::from(ELLIPSIS);
  for grapheme in tail.iter().rev() {
    result.push_str(grapheme);
  }
  return result;
}

fn truncate_path_start(text: &str, max_width: usize) -> String {
  if display_width(text) <= max_width {
    return text.to_string();
  }
  if max_width == 0 {
    return String::new();
  }
  if max_width == 1 {
    return ELLIPSIS.to_string();
  }
  let (root, rest) = if let Some(rest) = text.strip_prefix("~/") {
    ("~/", rest)
  } else if let Some(rest) = text.strip_prefix('/') {
    ("/", rest)
  } else {
    ("", text)
  };
  let components: Vec<&str> = rest
    .split('/')
    .filter(|component| !component.is_empty())
    .collect();
  let prefix_width = display_width(root) + display_width("…/");
  if components.is_empty() || prefix_width >= max_width {
    return truncate_start(text, max_width);
  }
  let budget = max_width - prefix_width;
  let mut tail = Vec::new();
  let mut tail_width = 0;
  for component in components.iter().rev() {
    let component_width = display_width(component);
    let separator = usize::from(!tail.is_empty());
    if tail_width + separator + component_width > budget {
      break;
    }
    tail.push(*component);
    tail_width += separator + component_width;
  }
  if tail.is_empty() {
    let last = components[components.len() - 1];
    return format!("{root}…/{}", truncate_end(last, budget));
  }
  tail.reverse();
  return format!("{root}…/{}", tail.join("/"));
}
