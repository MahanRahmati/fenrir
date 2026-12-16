use anyhow::Result;
use gpui::{
  App, AppContext, Bounds, Entity, QuitMode, TaskExt, TitlebarOptions,
  WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;

use crate::gui::Gui;

struct Adapter {
  gui: Entity<Gui>,
}

pub fn run() -> Result<()> {
  let cwd = std::env::current_dir()
    .map(|path| path.display().to_string())
    .unwrap_or_default();
  application()
    .with_quit_mode(QuitMode::LastWindowClosed)
    .run(move |cx: &mut App| {
      let adapter = Adapter {
        gui: cx.new(|_| Gui::new(&cwd)),
      };
      let bounds = Bounds::centered(None, size(px(500.0), px(500.0)), cx);
      cx.open_window(
        WindowOptions {
          window_bounds: Some(WindowBounds::Windowed(bounds)),
          titlebar: Some(TitlebarOptions {
            title: Some("Fenrir".into()),
            ..Default::default()
          }),
          ..Default::default()
        },
        move |_window, _cx| adapter.gui,
      )
      .detach_and_log_err(cx);
      cx.activate(true);
    });
  return Ok(());
}
