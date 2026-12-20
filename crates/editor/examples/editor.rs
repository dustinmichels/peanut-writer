//! The editor alone, on the welcome document: `cargo run -p editor --example editor [file.md]`.

use editor::Editor;
use gpui::{
    App, AppContext, Bounds, Entity, Focusable, KeyBinding, Window, WindowBounds, WindowOptions,
    actions, div, prelude::*, px, size,
};
use gpui_platform::application;
use std::path::PathBuf;

actions!(example, [Quit]);

struct Root {
    editor: Entity<Editor>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(theme::theme().surface)
            .child(self.editor.clone())
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../peanut-writer/starter/welcome.md")
        });
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| format!("# Couldn't open {}\n\n{e}\n", path.display()));
    application().run(move |cx: &mut App| {
        editor::init(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let bounds = Bounds::centered(None, size(px(820.), px(900.)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let editor = cx.new(|cx| {
                    let mut e = Editor::new(&text, window, cx);
                    e.set_base_dir(path.parent().map(PathBuf::from));
                    e
                });
                window.focus(&editor.focus_handle(cx), cx);
                cx.new(|_| Root { editor })
            },
        );
        cx.activate(true);
        // PEANUT_SCREENSHOT=out.png saves the window after it settles, then quits.
        if let Ok(out) = std::env::var("PEANUT_SCREENSHOT") {
            cx.spawn(async move |cx| {
                let window = opening.await?;
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1500))
                    .await;
                let image = window.update(cx, |_, window, _| window.render_to_image())??;
                image.save(&out)?;
                cx.update(|cx| cx.quit());
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
        } else {
            cx.spawn(async move |_| opening.await)
                .detach_and_log_err(cx);
        }
    });
}
