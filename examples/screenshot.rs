//! Draws the welcome window off screen (real fonts, Metal) into a PNG, to compare with the
//! original's screenshots: `cargo run --example screenshot --features screenshot -- out.png [actions…]`,
//! where actions are workspace actions run first, e.g. `ToggleOutline`, `NextTab`, `CommandPalette`.

use std::sync::Arc;

use gpui::{Action, AppContext, HeadlessAppContext, px, size};
use peanut_writer::workspace::{self, Workspace};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "screenshot.png".into());
    let actions: Vec<Box<dyn Action>> = args
        .map(|name| -> anyhow::Result<Box<dyn Action>> {
            Ok(match name.as_str() {
                "ToggleOutline" => Box::new(workspace::ToggleOutline),
                "ToggleMarkdown" => Box::new(workspace::ToggleMarkdown),
                "NextTab" => Box::new(workspace::NextTab),
                "CommandPalette" => Box::new(workspace::CommandPalette),
                "Find" => Box::new(workspace::Find),
                "ToggleFocus" => Box::new(workspace::ToggleFocus),
                other => anyhow::bail!("unknown action {other}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(peanut_writer::Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(peanut_writer::init);
    let (text, base) = peanut_writer::welcome();
    let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        cx.new(|cx| Workspace::new(&text, None, base, "Welcome", window, cx))
    })?;
    cx.run_until_parked();
    for action in actions {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_action(action, cx)
        })?;
        cx.run_until_parked();
    }
    // Let the background compile finish and the pages arrive, drawing frames meanwhile.
    for _ in 0..20 {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, _| window.refresh())?;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    cx.capture_screenshot(window.into())?.save(&out)?;
    Ok(())
}
