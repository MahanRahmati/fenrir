use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write;
use std::hint::black_box;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Instant;

use fenrir_core::tool_manager::{
  ToolPreview, ToolPreviewLine, ToolPreviewLineKind,
};
use fenrir_tui::tui::Tui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

struct CountingAllocator;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static ALLOCATED_BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE_BYTES: AtomicI64 = AtomicI64::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    ALLOCATED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
    LIVE_BYTES.fetch_add(layout.size() as i64, Ordering::Relaxed);
    return unsafe { System.alloc(layout) };
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    ALLOCATED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
    LIVE_BYTES.fetch_add(layout.size() as i64, Ordering::Relaxed);
    return unsafe { System.alloc_zeroed(layout) };
  }

  unsafe fn realloc(
    &self,
    pointer: *mut u8,
    layout: Layout,
    new_size: usize,
  ) -> *mut u8 {
    ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    ALLOCATED_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
    LIVE_BYTES
      .fetch_add(new_size as i64 - layout.size() as i64, Ordering::Relaxed);
    return unsafe { System.realloc(pointer, layout, new_size) };
  }

  unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
    LIVE_BYTES.fetch_sub(layout.size() as i64, Ordering::Relaxed);
    unsafe { System.dealloc(pointer, layout) };
  }
}

#[global_allocator]
static GLOBAL_ALLOCATOR: CountingAllocator = CountingAllocator;

const WIDTH: u16 = 120;
const NARROW_WIDTH: u16 = 100;
const HEIGHT: u16 = 40;
const WARMUP_FRAMES: usize = 20;
const MEASURED_FRAMES: usize = 200;

struct Measurement {
  name: &'static str,
  mean_micros: f64,
  p50_micros: f64,
  p95_micros: f64,
  allocations_per_frame: f64,
  kib_per_frame: f64,
  retained_kib: f64,
  steady_kib: f64,
  peak_kib: f64,
}

fn main() {
  let measurements = vec![
    measure("empty", |_| {}, |_| {}),
    measure("conversation-50", |tui| fill_conversation(tui, 50), |_| {}),
    measure("session-200", |tui| fill_conversation(tui, 200), |_| {}),
    measure(
      "streaming",
      |tui| {
        tui.add_message("Write a long answer.".to_string());
        tui.ensure_content_line();
      },
      |tui| {
        tui.append_to_last_message(
          "Streaming tokens arrive one small chunk at a time. ",
        );
      },
    ),
    measure("resize", |tui| fill_conversation(tui, 50), |_| {}),
  ];

  print_report(&measurements);
}

fn measure(
  name: &'static str,
  setup: impl FnOnce(&mut Tui),
  mut frame: impl FnMut(&mut Tui),
) -> Measurement {
  let live_before = LIVE_BYTES.load(Ordering::Relaxed);
  let mut tui = Tui::new("/tmp", false, false);
  setup(&mut tui);
  let retained = LIVE_BYTES.load(Ordering::Relaxed) - live_before;

  let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT))
    .expect("test terminal should be created");
  let mut samples = Vec::with_capacity(MEASURED_FRAMES);
  let mut allocations = 0u64;
  let mut bytes = 0u64;
  let mut steady = retained;
  let mut peak = retained;

  for index in 0..WARMUP_FRAMES + MEASURED_FRAMES {
    if name == "resize" {
      let width = if index % 2 == 0 { WIDTH } else { NARROW_WIDTH };
      terminal
        .resize(Rect::new(0, 0, width, HEIGHT))
        .expect("terminal should resize");
    }
    let allocations_before = ALLOCATIONS.load(Ordering::Relaxed);
    let bytes_before = ALLOCATED_BYTES.load(Ordering::Relaxed);
    let started = Instant::now();
    frame(&mut tui);
    terminal
      .draw(|frame| tui.draw(frame))
      .expect("frame should render");
    let elapsed = started.elapsed();
    let live = LIVE_BYTES.load(Ordering::Relaxed) - live_before;
    peak = peak.max(live);
    if index + 1 == WARMUP_FRAMES {
      steady = live;
    }
    if index >= WARMUP_FRAMES {
      samples.push(elapsed.as_nanos());
      allocations += ALLOCATIONS.load(Ordering::Relaxed) - allocations_before;
      bytes += ALLOCATED_BYTES.load(Ordering::Relaxed) - bytes_before;
    }
  }

  samples.sort_unstable();
  let total: u128 = samples.iter().sum();
  let count = samples.len() as f64;
  let p50 = samples[samples.len() / 2] as f64 / 1000.0;
  let p95 = samples[samples.len() * 95 / 100] as f64 / 1000.0;
  return Measurement {
    name,
    mean_micros: total as f64 / count / 1000.0,
    p50_micros: p50,
    p95_micros: p95,
    allocations_per_frame: allocations as f64 / count,
    kib_per_frame: bytes as f64 / count / 1024.0,
    retained_kib: retained as f64 / 1024.0,
    steady_kib: steady as f64 / 1024.0,
    peak_kib: peak as f64 / 1024.0,
  };
}

fn fill_conversation(tui: &mut Tui, pairs: usize) {
  for index in 0..pairs {
    tui.add_message(format!(
      "Question {index}: how does the renderer handle a long session?"
    ));
    tui.ensure_content_line();
    tui.append_to_last_message("The renderer caches wrapped lines. ");
    tui.append_to_last_message("It also parses **markdown** and `code`.\n\n");
    tui.append_to_last_message(
      "1. First item\n2. Second item\n3. Third item\n\n",
    );
    tui.append_to_last_message(
      "```rust\nfn main() {\n  println!(\"hi\");\n}\n```\n",
    );
    tui.add_tool_call(
      format!("call-{index}"),
      "read_file".to_string(),
      "{\"path\":\"src/main.rs\"}".to_string(),
      Some(preview()),
    );
    tui.add_tool_result(format!("call-{index}"), tool_result(), false);
    if index % 20 == 19 {
      tui.add_summary("Compacted earlier turns into a summary.".to_string());
    }
  }
}

fn preview() -> ToolPreview {
  let mut lines = Vec::with_capacity(200);
  for index in 0..200 {
    let kind = match index % 5 {
      0 => ToolPreviewLineKind::Added,
      1 => ToolPreviewLineKind::Removed,
      2 => ToolPreviewLineKind::Context,
      _ => ToolPreviewLineKind::Plain,
    };
    lines.push(ToolPreviewLine::numbered(
      kind,
      index + 1,
      format!("let value_{index} = compute({index});"),
    ));
  }
  return ToolPreview {
    summary: Some("200 lines changed".to_string()),
    lines,
  };
}

fn tool_result() -> String {
  let mut result = String::new();
  for index in 0..100 {
    let _ = writeln!(
      result,
      "line {index}: some output from the tool that the renderer must wrap and style"
    );
  }
  return result;
}

fn print_report(measurements: &[Measurement]) {
  println!(
    "{:<18} {:>10} {:>10} {:>10} {:>12} {:>12}",
    "scenario", "mean us", "p50 us", "p95 us", "allocs/frame", "KiB/frame"
  );
  for measurement in measurements {
    println!(
      "{:<18} {:>10.1} {:>10.1} {:>10.1} {:>12.1} {:>12.1}",
      measurement.name,
      measurement.mean_micros,
      measurement.p50_micros,
      measurement.p95_micros,
      measurement.allocations_per_frame,
      measurement.kib_per_frame,
    );
  }
  println!();
  println!(
    "{:<18} {:>14} {:>12} {:>12}",
    "scenario", "retained KiB", "steady KiB", "peak KiB"
  );
  for measurement in measurements {
    println!(
      "{:<18} {:>14.1} {:>12.1} {:>12.1}",
      measurement.name,
      measurement.retained_kib,
      measurement.steady_kib,
      measurement.peak_kib,
    );
  }
  black_box(measurements);
}
