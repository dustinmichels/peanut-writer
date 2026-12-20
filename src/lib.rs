//! Peanut Writer: a Markdown word processor with typeset pages beside it. The app is `run`; the views are public for tools like the screenshot example.

mod assets;
#[allow(dead_code)]
mod atomicfile;
#[allow(dead_code)]
mod backup;
#[allow(dead_code)]
mod versions;
mod document;
mod preview;
mod recent;
mod settings;
mod settings_dialog;
mod mascot;
pub mod templates;
mod dialogs;
mod citations;
mod stats;
mod stats_dialog;
mod cleanup;
mod updater;
mod text_field;
mod ui;
pub mod workspace;

use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{
    Action, AnyWindowHandle, App, AppContext, Bounds, KeyBinding, Menu, MenuItem,
    PathPromptOptions, SystemMenuType, TitlebarOptions, WindowBounds, WindowHandle,
    WindowOptions, actions, point, px, size,
};
use workspace::Workspace;

actions!(
    app,
    [
        Quit,
        NewDocument,
        NewWindow,
        Open,
        OpenRecentDialog,
        ClearRecent,
        CheckForUpdates
    ]
);

/// File → Open Recent's documents.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = app, no_json)]
pub struct OpenRecent {
    pub path: PathBuf,
}

const WELCOME: &str = include_str!("../assets/starter/welcome.md");
const WELCOME_IMAGES: &[(&str, &[u8])] = &[
    (
        "chart.svg",
        include_bytes!("../assets/starter/images/chart.svg"),
    ),
    (
        "circles.svg",
        include_bytes!("../assets/starter/images/circles.svg"),
    ),
    (
        "peanut.svg",
        include_bytes!("../assets/starter/images/peanut.svg"),
    ),
    (
        "stripes.svg",
        include_bytes!("../assets/starter/images/stripes.svg"),
    ),
];

pub use assets::Assets;

/// Registers key bindings of every view.
pub fn init(cx: &mut App) {
    editor::init(cx);
    text_field::init(cx);
    workspace::init(cx);
}

pub fn run() {
    env_logger::init();
    // Finder's "Open With", double-clicks and drops on the Dock icon arrive as file:// URLs.
    let (opened_tx, mut opened_rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
    let app = gpui_platform::application().with_assets(assets::Assets);
    app.on_open_urls(move |urls| {
        opened_tx.unbounded_send(urls).ok();
    });
    app.run(move |cx: &mut App| {
            init(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-n", NewDocument, None),
                KeyBinding::new("cmd-shift-n", NewWindow, None),
                KeyBinding::new("cmd-o", Open, None),
                KeyBinding::new("cmd-shift-o", OpenRecentDialog, None),
            ]);
            cx.on_action(|_: &Quit, cx| quit(cx));
            cx.on_action(|_: &NewDocument, cx| new_window(None, false, None, cx));
            cx.on_action(|_: &NewWindow, cx| start_window(cx));
            cx.on_action(|_: &Open, cx| open_prompt(cx));
            cx.on_action(|_: &OpenRecentDialog, cx| {
                match cx.active_window().and_then(|w| w.downcast::<Workspace>()) {
                    Some(ws) => {
                        ws.update(cx, |ws, w, cx| ws.open_recent_dialog(w, cx)).ok();
                    }
                    None => start_window(cx),
                }
            });
            cx.on_action(|a: &OpenRecent, cx| open_path(&a.path, cx));
            cx.on_action(|_: &ClearRecent, cx| recent::clear(cx));
            cx.on_action(|_: &CheckForUpdates, cx| updater::check(cx));
            updater::init(cx);
            set_menus(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let mut paths: Vec<PathBuf> =
                std::env::args_os().skip(1).map(PathBuf::from).collect();
            // A launch by Finder to open documents delivers them before this runs.
            while let Ok(urls) = opened_rx.try_recv() {
                paths.extend(file_urls(&urls));
            }
            if paths.is_empty() {
                start_window(cx);
            }
            for path in paths {
                open_path(&path, cx);
            }
            cx.spawn(async move |cx| {
                while let Some(urls) = opened_rx.next().await {
                    cx.update(|cx| {
                        for path in file_urls(&urls) {
                            open_path(&path, cx);
                        }
                    });
                }
            })
            .detach();
            cx.activate(true);
        });
}

/// The paths of the `file://` URLs among `urls`.
fn file_urls(urls: &[String]) -> Vec<PathBuf> {
    urls.iter()
        .filter_map(|u| u.strip_prefix("file://"))
        .map(|p| PathBuf::from(percent_decode(p)))
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (b.get(i + 1).and_then(|&c| hex(c)), b.get(i + 2).and_then(|&c| hex(c)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Help → Welcome Guide: the welcome guide in a window of its own (unsaved).
pub fn open_welcome(cx: &mut App) {
    let (text, base) = welcome();
    new_window(Some((text, None, base, "Welcome".to_string())), false, None, cx);
}

/// A blank window showing the Start dialog.
pub fn start_window(cx: &mut App) {
    new_window(None, true, None, cx);
}

/// The welcome guide, written with its pictures to a temporary folder so the preview finds them: (text, folder).
pub fn welcome() -> (String, Option<PathBuf>) {
    let dir = std::env::temp_dir().join("peanut-writer-welcome");
    let ok = std::fs::create_dir_all(dir.join("images")).is_ok()
        && WELCOME_IMAGES
            .iter()
            .all(|(name, bytes)| std::fs::write(dir.join("images").join(name), bytes).is_ok());
    (WELCOME.to_string(), ok.then_some(dir))
}

/// What a window opens with: (text, path, base folder, name).
pub type Doc = (String, Option<PathBuf>, Option<PathBuf>, String);

/// What runs once a new window is open.
pub type Then = Box<dyn FnOnce(&mut App)>;

/// Opens a window with `doc`, or a blank untitled document (with the Start dialog if `start`);
/// `then` runs once it's open.
pub fn new_window(
    doc: Option<Doc>,
    start: bool,
    then: Option<Then>,
    cx: &mut App,
) {
    let (text, path, base, name) =
        doc.unwrap_or_else(|| (String::new(), None, None, "Untitled".to_string()));
    let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(name.clone().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(15.))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(size(px(760.), px(480.))),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        let ws = cx.new(|cx| {
            let mut ws = Workspace::new(&text, path, base, &name, window, cx);
            if start {
                ws.show_start(cx);
            }
            ws
        });
        let handle = ws.clone();
        window.on_window_should_close(cx, move |window, cx| {
            handle.update(cx, |ws, cx| ws.should_close(window, cx))
        });
        ws
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(_) => {
            if let Some(then) = then {
                cx.update(then);
            }
        }
        Err(e) => eprintln!("pw: can't open a window: {e}"),
    })
    .detach();
}

pub fn open_prompt(cx: &mut App) {
    // Directories too: without the app bundle declaring the type, a `.peanut` package is a folder.
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: true,
        multiple: true,
        prompt: Some("Open".into()),
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = rx.await else {
            return;
        };
        cx.update(|cx| {
            for path in paths {
                open_path(&path, cx);
            }
        });
    })
    .detach();
}

/// The window other than `except` with the document `md` open.
pub fn window_with(
    md: &Path,
    except: Option<AnyWindowHandle>,
    cx: &App,
) -> Option<WindowHandle<Workspace>> {
    cx.windows()
        .into_iter()
        .filter(|h| Some(*h) != except)
        .filter_map(|h| h.downcast::<Workspace>())
        .find(|ws| ws.read(cx).is_ok_and(|ws| ws.path() == Some(md)))
}

/// Opens the document at `path` (a package or a Markdown file) in a window of its own, or brings
/// forward the window it's open in. A blank untitled window it opens from goes away.
pub fn open_path(path: &Path, cx: &mut App) {
    let opened = document::doc_file(path).and_then(|md| {
        let bytes = std::fs::read(&md)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            std::io::Error::other(format!(
                "{} isn't UTF-8 text: save it as UTF-8 in another editor first",
                document::name(&md)
            ))
        })?;
        Ok((md, text))
    });
    let (md, text) = match opened {
        Ok(ok) => ok,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                recent::forget(path, cx);
            }
            report(&format!("Couldn't open {}: {e}", path.display()), cx);
            return;
        }
    };
    if let Some(ws) = window_with(&md, None, cx) {
        ws.update(cx, |_, window, _| window.activate_window()).ok();
        return;
    }
    let blank: Vec<_> = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Workspace>())
        .filter(|ws| ws.read(cx).is_ok_and(|ws| ws.is_blank(cx)))
        .collect();
    let name = document::name(&md);
    let base = md.parent().map(Path::to_path_buf);
    let mut text = text;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    recent::remember(&md, cx);
    // The blank windows go once the document's is open, so the app never has none.
    let close_blank = Box::new(move |cx: &mut App| {
        for ws in blank {
            ws.update(cx, |ws, window, cx| {
                if ws.is_blank(cx) {
                    window.remove_window();
                }
            }).ok();
        }
    });
    new_window(Some((text, Some(md), base, name)), false, Some(close_blank), cx);
}

/// Shows `message` in the active window's status bar (and on stderr, with no window).
fn report(message: &str, cx: &mut App) {
    match cx.active_window().and_then(|w| w.downcast::<Workspace>()) {
        Some(ws) => {
            ws.update(cx, |ws, _, cx| ws.flash(message.to_string(), cx))
                .ok();
        }
        None => eprintln!("pw: {message}"),
    }
}

/// Quits once every window's unsaved changes are dealt with: saved documents save, untitled ones
/// with changes ask (each window closes once dealt with, and the app quits with the last).
fn quit(cx: &mut App) {
    let mut all_clean = true;
    for handle in cx.windows() {
        if let Some(ws) = handle.downcast::<Workspace>() {
            let clean = ws
                .update(cx, |ws, window, cx| ws.should_close(window, cx))
                .unwrap_or(true);
            if clean {
                ws.update(cx, |_, window, _| window.remove_window()).ok();
            }
            all_clean &= clean;
        }
    }
    if all_clean {
        cx.quit();
    }
}

fn set_menus(cx: &mut App) {
    use workspace::*;
    let recent = recent::shown();
    let mut open_recent: Vec<MenuItem> = recent
        .iter()
        .map(|(label, path)| MenuItem::action(label.clone(), OpenRecent { path: path.clone() }))
        .collect();
    if !open_recent.is_empty() {
        open_recent.push(MenuItem::separator());
    }
    open_recent.push(MenuItem::action("Clear Menu", ClearRecent).disabled(recent.is_empty()));
    cx.set_menus([
        Menu::new("PW").items([
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit PW", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New", NewDocument),
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("Open…", Open),
            MenuItem::submenu(Menu::new("Open Recent").items(open_recent)),
            MenuItem::action("Open Recent…", OpenRecentDialog),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As…", SaveAs),
            MenuItem::separator(),
            MenuItem::action("Export as PDF…", ExportPdf),
            MenuItem::action("Export as Word…", ExportWord),
            MenuItem::action("Export as Web Page", ExportWeb),
            MenuItem::action("Sync Files", SyncFiles),
            MenuItem::action("Show in Finder", RevealInFinder),
            MenuItem::action("Show Package Contents", ShowPackageContents),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::action("Undo", Undo),
            MenuItem::action("Redo", Redo),
            MenuItem::separator(),
            MenuItem::action("Find", Find),
            MenuItem::action("Command Palette", CommandPalette),
            MenuItem::separator(),
            MenuItem::action("Select Line", editor::SelectLine),
            MenuItem::action("Delete Line", editor::DeleteLine),
            MenuItem::action("Move Line Up", editor::MoveLineUp),
            MenuItem::action("Move Line Down", editor::MoveLineDown),
            MenuItem::action("Copy Line Up", editor::CopyLineUp),
            MenuItem::action("Copy Line Down", editor::CopyLineDown),
        ]),
        Menu::new("Format").items([
            MenuItem::action("Bold", Bold),
            MenuItem::action("Italic", Italic),
            MenuItem::action("Strikethrough", Strikethrough),
            MenuItem::action("Highlight", Highlight),
            MenuItem::action("Code", Code),
            MenuItem::action("Link…", Link),
            MenuItem::action("Clear Formatting", ClearFormatting),
            MenuItem::separator(),
            MenuItem::action("Normal Text", NormalText),
            MenuItem::action("Heading 1", Heading1),
            MenuItem::action("Heading 2", Heading2),
            MenuItem::action("Heading 3", Heading3),
            MenuItem::action("Heading 4", editor::Heading4),
            MenuItem::action("Quote", Quote),
            MenuItem::action("Bulleted List", BulletList),
            MenuItem::action("Numbered List", NumberedList),
            MenuItem::action("Code Block", CodeBlock),
            MenuItem::separator(),
            MenuItem::action("Increase All Heading Levels", editor::IncreaseHeadingLevels),
            MenuItem::action("Decrease All Heading Levels", editor::DecreaseHeadingLevels),
        ]),
        Menu::new("Insert").items([
            MenuItem::action("Picture…", InsertPicture),
            MenuItem::action("Picture Grid…", InsertPictureGrid),
            MenuItem::action("Table…", InsertTable),
            MenuItem::action("Paste Table…", PasteTable),
            MenuItem::action("Equation…", InsertEquation),
            MenuItem::action("Cross-reference…", InsertCrossRef),
            MenuItem::action("Footnote", InsertFootnote),
            MenuItem::action("Divider", Divider),
            MenuItem::action("Page Break", editor::InsertPageBreak),
        ]),
        Menu::new("View").items([
            MenuItem::action("Outline", ToggleOutline),
            MenuItem::action("Markdown", ToggleMarkdown),
            MenuItem::action("Focus on Section", ToggleFocus),
            MenuItem::action("Versions", ToggleVersions),
            MenuItem::action("Preview", TogglePreview),
            MenuItem::action("Hide All Panes", HideAllPanes),
            MenuItem::action("Word Stats", WordStats),
            MenuItem::separator(),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Zoom to Fit", ZoomFit),
        ]),
        Menu::new("Help").items([
            MenuItem::action("Keyboard Shortcuts", ShowShortcuts),
            MenuItem::action("Markdown Cheat Sheet", CheatSheet),
            MenuItem::action("Welcome Guide", WelcomeGuide),
            MenuItem::separator(),
            MenuItem::action("About PW", About),
        ]),
    ]);
}
