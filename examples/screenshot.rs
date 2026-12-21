//! Draws the welcome window off screen (real fonts, Metal) into a PNG, to compare with the
//! original's screenshots: `cargo run --example screenshot --features screenshot -- out.png [actions…]`,
//! where actions are workspace actions run first, e.g. `ToggleOutline`, `NextTab`, `CommandPalette`,
//! clicks: `Click:x,y` (`Click:x,y,2` double-clicks), or scrolls: `Scroll:x,y,dy` (negative dy
//! scrolls down), in window pixels.

use std::sync::Arc;

use gpui::{
    Action, AppContext, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    PlatformInput, point, px, size,
};
use peanut_writer::workspace::{self, Workspace};

fn main() -> anyhow::Result<()> {
    if std::env::var_os("PW_APP_DIR").is_none() {
        // SAFETY: no other threads yet. Keeps the actions' layout writes out of the real settings.
        unsafe { std::env::set_var("PW_APP_DIR", std::env::temp_dir().join("pw-screenshot-app")) };
    }
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "screenshot.png".into());
    let actions: Vec<Step> = args
        .map(|name| -> anyhow::Result<Step> {
            if let Some(at) = name.strip_prefix("Move:") {
                let n: Vec<f32> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                return Ok(Step::Move(n[0], n[1]));
            }
            if let Some(at) = name.strip_prefix("Scroll:") {
                let n: Vec<f32> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                return Ok(Step::Scroll(n[0], n[1], n[2]));
            }
            if let Some(at) = name.strip_prefix("Click:") {
                let n: Vec<f32> = at.split(',').map(str::parse).collect::<Result<_, _>>()?;
                return Ok(Step::Click(n[0], n[1], n.get(2).map_or(1, |&c| c as usize)));
            }
            Ok(Step::Action(match name.as_str() {
                "InsertTable" => Box::new(workspace::InsertTable),
                "InsertEquation" => Box::new(workspace::InsertEquation),
                "InsertPicture" => Box::new(workspace::InsertPicture),
                "PasteTable" => Box::new(workspace::PasteTable),
                "InsertCrossRef" => Box::new(workspace::InsertCrossRef),
                "Link" => Box::new(workspace::Link),
                "InsertFootnote" => Box::new(workspace::InsertFootnote),
                "ToggleOutline" => Box::new(workspace::ToggleOutline),
                "ToggleMarkdown" => Box::new(workspace::ToggleMarkdown),
                "NextTab" => Box::new(workspace::NextTab),
                "CommandPalette" => Box::new(workspace::CommandPalette),
                "Find" => Box::new(workspace::Find),
                "ToggleFocus" => Box::new(workspace::ToggleFocus),
                "UnusedPictures" => Box::new(workspace::UnusedPictures),
                "UnusedSources" => Box::new(workspace::UnusedSources),
                "PeanutController" => Box::new(workspace::PeanutControllerOpen),
                "ChangeTemplate" => Box::new(workspace::ChangeTemplate),
                "CustomizeTemplate" => Box::new(workspace::CustomizeTemplate),
                "TemplateStudio" => Box::new(workspace::OpenTemplateStudio),
                "ManageTemplates" => Box::new(workspace::ManageTemplatesOpen),
                "Properties" => Box::new(workspace::DocumentProperties),
                "Settings" => Box::new(workspace::OpenSettings),
                other => anyhow::bail!("unknown action {other}"),
            }))
        })
        .collect::<anyhow::Result<_>>()?;
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(peanut_writer::Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(peanut_writer::init);
    // $PW_DOC: a saved Markdown file to show instead of the welcome guide.
    let doc = std::env::var_os("PW_DOC").map(std::path::PathBuf::from);
    let (text, base) = match &doc {
        Some(md) => (std::fs::read_to_string(md)?, md.parent().map(Into::into)),
        None => peanut_writer::welcome(),
    };
    let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        cx.new(|cx| Workspace::new(&text, doc.clone(), base, "Welcome", window, cx))
    })?;
    cx.run_until_parked();
    for step in actions {
        match step {
            Step::Action(action) => {
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_action(action, cx)
                })?;
            }
            Step::Move(x, y) => {
                for _ in 0..3 {
                    cx.update_window(window.into(), |_, window, _| window.refresh())?;
                    cx.run_until_parked();
                }
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: point(px(x), px(y)),
                            pressed_button: None,
                            modifiers: Modifiers::default(),
                        }),
                        cx,
                    );
                })?;
            }
            Step::Scroll(x, y, dy) => {
                for _ in 0..3 {
                    cx.update_window(window.into(), |_, window, _| window.refresh())?;
                    cx.run_until_parked();
                }
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::Scroll(gpui::ScrollEvent {
                            position: point(px(x), px(y)),
                            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(dy))),
                            modifiers: Modifiers::default(),
                            touch_phase: gpui::TouchPhase::Moved,
                            source: gpui::ScrollSource::Pointer,
                        }),
                        cx,
                    );
                })?;
            }
            Step::Click(x, y, clicks) => {
                // Clicks hit what was drawn: draw first.
                for _ in 0..3 {
                    cx.update_window(window.into(), |_, window, _| window.refresh())?;
                    cx.run_until_parked();
                }
                let position = point(px(x), px(y));
                for click_count in 1..=clicks {
                    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
                    cx.update_window(window.into(), |_, window, cx| {
                        window.dispatch_event(
                            PlatformInput::MouseDown(MouseDownEvent {
                                button,
                                position,
                                modifiers,
                                click_count,
                                first_mouse: false,
                            }),
                            cx,
                        );
                        window.dispatch_event(
                            PlatformInput::MouseUp(MouseUpEvent {
                                button,
                                position,
                                modifiers,
                                click_count,
                            }),
                            cx,
                        );
                    })?;
                }
            }
        }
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

enum Step {
    Action(Box<dyn Action>),
    /// A click (or double click) at window x, y.
    Click(f32, f32, usize),
    /// The mouse moved to window x, y (hovering).
    Move(f32, f32),
    /// A scroll at window x, y by dy pixels.
    Scroll(f32, f32, f32),
}
