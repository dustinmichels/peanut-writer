//! Peanut Writer: a Markdown word processor with typeset pages beside it. The app is `run`; the views are public for tools like the screenshot example.

mod assets;
#[allow(dead_code)]
mod atomicfile;
#[allow(dead_code)]
mod backup;
mod citations;
mod cleanup;
mod cli;
mod dialogs;
mod document;
mod mascot;
mod preview;
mod recent;
mod settings;
mod settings_dialog;
mod stats;
mod stats_dialog;
pub mod templates;
mod text_field;
mod ui;
mod updater;
#[allow(dead_code)]
mod versions;
pub mod workspace;

use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{
    Action, AnyWindowHandle, App, AppContext, Bounds, KeyBinding, Menu, MenuItem,
    PathPromptOptions, SystemMenuType, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions,
    actions, point, px, size,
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
        BrowseRecent,
        ClearRecent,
        CheckForUpdates,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom,
        ToggleFullScreen,
        BringAllToFront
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
    ui::init(cx);
    workspace::init(cx);
}

pub fn run() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "--convert") {
        std::process::exit(cli::convert(&args[1..]));
    }
    env_logger::init();
    settings::migrate_gpui_dir();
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
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        ]);
        cx.on_action(|_: &Quit, cx| quit(cx));
        cx.on_action(|_: &NewDocument, cx| new_document(cx));
        cx.on_action(|_: &NewWindow, cx| start_window(cx));
        cx.on_action(|_: &Open, cx| open_prompt(cx));
        // Deferred: a key binding runs these while its window is leased, so updating it would fail.
        cx.on_action(|_: &OpenRecentDialog, cx| {
            cx.defer(
                |cx| match cx.active_window().and_then(|w| w.downcast::<Workspace>()) {
                    Some(ws) => {
                        ws.update(cx, |ws, w, cx| ws.open_recent_dialog(w, cx)).ok();
                    }
                    None => start_window(cx),
                },
            )
        });
        cx.on_action(|_: &BrowseRecent, cx| {
            cx.defer(
                |cx| match cx.active_window().and_then(|w| w.downcast::<Workspace>()) {
                    Some(ws) => {
                        ws.update(cx, |ws, w, cx| ws.open_browse_recent(w, cx)).ok();
                    }
                    None => start_window(cx),
                },
            )
        });
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &Minimize, cx| in_active_window(cx, |w| w.minimize_window()));
        cx.on_action(|_: &Zoom, cx| in_active_window(cx, |w| w.zoom_window()));
        cx.on_action(|_: &ToggleFullScreen, cx| in_active_window(cx, |w| w.toggle_fullscreen()));
        cx.on_action(|_: &BringAllToFront, cx| {
            let active = cx.active_window();
            for w in cx.windows() {
                w.update(cx, |_, w, _| w.activate_window()).ok();
            }
            // The window that was in front stays in front.
            if let Some(w) = active {
                w.update(cx, |_, w, _| w.activate_window()).ok();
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

        // Flags (macOS passes `-psn_…`, `-NSDocumentRevisionsDebugMode`) aren't documents.
        let mut paths: Vec<PathBuf> = std::env::args_os()
            .skip(1)
            .filter(|a| !a.to_string_lossy().starts_with('-'))
            .map(PathBuf::from)
            .collect();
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
            && let (Some(h), Some(l)) = (
                b.get(i + 1).and_then(|&c| hex(c)),
                b.get(i + 2).and_then(|&c| hex(c)),
            )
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
    new_window(
        Some((text, None, base, "Welcome".to_string())),
        false,
        None,
        cx,
    );
}

/// A blank window showing the Start dialog.
pub fn start_window(cx: &mut App) {
    new_window(None, true, None, cx);
}

/// What New (⌘N) starts with: a title, author and date already filled in, like the old app's
/// New Document (which then asked where to save; here it stays untitled until saved).
pub fn new_document_text() -> String {
    document::fill_properties(
        "",
        "Untitled",
        &document::default_author(),
        &document::today(),
    )
}

/// New (⌘N): an untitled document in a window of its own, its front matter filled in.
pub fn new_document(cx: &mut App) {
    let doc = (new_document_text(), None, None, "Untitled".to_string());
    new_window(Some(doc), false, None, cx);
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
pub type Then = Box<dyn FnOnce(WindowHandle<Workspace>, &mut App)>;

/// Opens a window with `doc`, or a blank untitled document (with the Start dialog if `start`);
/// `then` runs once it's open.
pub fn new_window(doc: Option<Doc>, start: bool, then: Option<Then>, cx: &mut App) {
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
        Ok(ws) => {
            if let Some(then) = then {
                cx.update(|cx| then(ws, cx));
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
/// forward the window it's open in. A blank untitled window it opens from goes away. A plain
/// folder (`pw .`) shows its documents to pick from.
pub fn open_path(path: &Path, cx: &mut App) {
    let piped = piped_dir().canonicalize().ok();
    if piped.is_some() && path.parent().and_then(|d| d.canonicalize().ok()) == piped {
        return open_piped(path, cx);
    }
    if path.is_dir()
        && !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("peanut"))
    {
        open_folder(path, cx);
        return;
    }
    let known = path.extension().is_some_and(|x| {
        ["peanut", "md", "markdown", "txt"]
            .iter()
            .any(|d| x.eq_ignore_ascii_case(d))
    });
    if !known {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        report(
            &format!("{name} isn't a Peanut Writer, Markdown or text document"),
            cx,
        );
        return;
    }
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
    let name = document::name(&md);
    let base = md.parent().map(Path::to_path_buf);
    let mut text = text;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    recent::remember(&md, cx);
    let close = close_blank(cx);
    new_window(Some((text, Some(md), base, name)), false, Some(close), cx);
}

/// Where `pw` (packaging/pw.sh) leaves text piped into it, for the app to open untitled.
fn piped_dir() -> PathBuf {
    std::env::temp_dir().join("peanut-writer-piped")
}

/// Text piped into `pw`: an untitled document with unsaved changes (its front matter filled in
/// like New's). The file it came in goes.
fn open_piped(path: &Path, cx: &mut App) {
    let text = std::fs::read(path);
    std::fs::remove_file(path).ok();
    let text = match text.map(String::from_utf8) {
        Ok(Ok(t)) => t,
        Ok(Err(_)) => return report("The text piped into pw isn't UTF-8", cx),
        Err(e) => return report(&format!("Couldn't read the text piped into pw: {e}"), cx),
    };
    let text = document::fill_properties(
        text.strip_prefix('\u{feff}').unwrap_or(&text),
        "Untitled",
        &document::default_author(),
        &document::today(),
    );
    let close = close_blank(cx);
    let then: Then = Box::new(move |ws, cx| {
        ws.update(cx, |ws, _, _| ws.mark_unsaved()).ok();
        close(ws, cx);
    });
    new_window(
        Some((text, None, None, "Untitled".to_string())),
        false,
        Some(then),
        cx,
    );
}

/// Closes the blank windows open now, once a document's window is open, so the app never has none.
fn close_blank(cx: &App) -> Then {
    let blank: Vec<_> = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Workspace>())
        .filter(|ws| ws.read(cx).is_ok_and(|ws| ws.is_blank(cx)))
        .collect();
    Box::new(move |_, cx: &mut App| {
        for ws in blank {
            ws.update(cx, |ws, window, cx| {
                if ws.is_blank(cx) {
                    window.remove_window();
                }
            })
            .ok();
        }
    })
}

/// The Open from Folder dialog for `dir`, in the blank window in front or a new one (creating a
/// document there fills the window).
fn open_folder(dir: &Path, cx: &mut App) {
    let dir = match dir.canonicalize() {
        Ok(d) => d,
        Err(e) => return report(&format!("Couldn't open {}: {e}", dir.display()), cx),
    };
    let show = move |ws: WindowHandle<Workspace>, cx: &mut App| {
        ws.update(cx, |ws, w, cx| ws.show_folder(dir, w, cx)).ok();
    };
    match cx
        .active_window()
        .and_then(|w| w.downcast::<Workspace>())
        .filter(|ws| ws.read(cx).is_ok_and(|ws| ws.is_blank(cx)))
    {
        Some(ws) => show(ws, cx),
        None => new_window(None, false, Some(Box::new(show)), cx),
    }
}

/// Runs `f` on the window in front, if there is one.
fn in_active_window(cx: &mut App, f: impl FnOnce(&mut gpui::Window) + 'static) {
    // Deferred for the same reason as OpenRecentDialog: key bindings run with the window leased.
    cx.defer(|cx| {
        if let Some(w) = cx.active_window() {
            w.update(cx, |_, w, _| f(w)).ok();
        }
    });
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

/// Quits once every window's unsaved changes are dealt with: each untitled document with changes
/// asks first, one after another, and a Cancel closes nothing (old shouldQuit); then saved
/// documents save, and the app quits only if all did.
fn quit(cx: &mut App) {
    let windows: Vec<WindowHandle<Workspace>> = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Workspace>())
        .collect();
    cx.spawn(async move |cx| {
        for ws in &windows {
            let Ok(asked) = ws.update(cx, |ws, window, cx| ws.ask_before_quit(window, cx)) else {
                continue;
            };
            if !asked.await {
                return;
            }
        }
        cx.update(|cx| {
            let all = windows.iter().all(|ws| {
                ws.update(cx, |ws, window, cx| ws.should_close(window, cx))
                    .unwrap_or(true)
            });
            if all {
                cx.quit();
            }
        });
    })
    .detach();
}

/// Insert/Format → Callout: the five callout kinds.
fn callouts() -> Menu {
    use workspace::RunCommand;
    Menu::new("Callout").items([
        MenuItem::action("Note", RunCommand("Insert Note")),
        MenuItem::action("Tip", RunCommand("Insert Tip")),
        MenuItem::action("Important", RunCommand("Insert Important")),
        MenuItem::action("Warning", RunCommand("Insert Warning")),
        MenuItem::action("Caution", RunCommand("Insert Caution")),
    ])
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
        Menu::new("Peanut Writer").items([
            MenuItem::action("About Peanut Writer", About),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Peanut Writer", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Peanut Writer", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New", NewDocument),
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("Open…", Open),
            MenuItem::action("Open Recent…", OpenRecentDialog),
            MenuItem::submenu(Menu::new("Open Recent").items(open_recent)),
            MenuItem::action("Browse Recent Documents…", BrowseRecent),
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
            MenuItem::os_action("Cut", editor::Cut, gpui::OsAction::Cut),
            MenuItem::os_action("Copy", editor::Copy, gpui::OsAction::Copy),
            MenuItem::os_action("Paste", editor::Paste, gpui::OsAction::Paste),
            MenuItem::os_action("Select All", editor::SelectAll, gpui::OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Find…", Find),
            MenuItem::action("Find Next", FindNext),
            MenuItem::action("Find Previous", FindPrevious),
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
            MenuItem::separator(),
            MenuItem::submenu(callouts()),
        ]),
        Menu::new("Insert").items([
            MenuItem::action("Picture…", InsertPicture),
            MenuItem::action("Picture Grid…", InsertPictureGrid),
            MenuItem::action("Table…", InsertTable),
            MenuItem::action("Paste Table…", PasteTable),
            MenuItem::action("Equation…", InsertEquation),
            MenuItem::action("Cross-reference…", InsertCrossRef),
            MenuItem::action("Footnote", InsertFootnote),
            MenuItem::action("All Footnotes", RunCommand("All Footnotes")),
            MenuItem::action("Citation…", RunCommand("Citation…")),
            MenuItem::action("Reference List", RunCommand("Insert Reference List")),
            MenuItem::action("Table of Contents", RunCommand("Insert Table of Contents")),
            MenuItem::action("Divider", Divider),
            MenuItem::action("Page Break", editor::InsertPageBreak),
            MenuItem::action("Lorem Ipsum", RunCommand("Insert Lorem Ipsum")),
            MenuItem::separator(),
            MenuItem::submenu(callouts()),
        ]),
        Menu::new("Design").items([
            MenuItem::action("Change Template…", ChangeTemplate),
            MenuItem::action("Customize Template", CustomizeTemplate),
            MenuItem::action("Template Studio", OpenTemplateStudio),
            MenuItem::action("Save as Template…", RunCommand("Save as Template…")),
            MenuItem::separator(),
            MenuItem::action("Manage Templates…", ManageTemplatesOpen),
            MenuItem::action("Import Template…", RunCommand("Import Template…")),
            MenuItem::action("Open Templates Folder", RunCommand("Open Templates Folder")),
        ]),
        Menu::new("Cleanup").items([
            MenuItem::action("Unused Pictures…", UnusedPictures),
            MenuItem::action("Unused Sources…", UnusedSources),
        ]),
        Menu::new("View").items([
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Zoom to Fit", ZoomFit),
            MenuItem::separator(),
            MenuItem::action("Markdown", ToggleMarkdown),
            MenuItem::action("Line Numbers", ToggleLineNumbers),
            MenuItem::action("Outline", ToggleOutline),
            MenuItem::action("Focus Outline", FocusOutline),
            MenuItem::action("Focus on Section", ToggleFocus),
            MenuItem::action("Outline: Fewer Levels", FoldOutline),
            MenuItem::action("Outline: More Levels", UnfoldOutline),
            MenuItem::action("Versions", ToggleVersions),
            MenuItem::action("Preview", TogglePreview),
            MenuItem::action("Hide All Panes", HideAllPanes),
            MenuItem::action("Restore Default View", RestoreDefaultView),
            MenuItem::action("Word Stats", WordStats),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Appearance").items([
                MenuItem::action("Light", AppearanceLight),
                MenuItem::action("Dark", AppearanceDark),
                MenuItem::action("Follow System", AppearanceSystem),
            ])),
            MenuItem::separator(),
            MenuItem::action("Command Palette…", CommandPalette),
            MenuItem::action("Go to Heading…", GotoHeading),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::action("Enter Full Screen", ToggleFullScreen),
            MenuItem::separator(),
            MenuItem::action("Bring All to Front", BringAllToFront),
        ]),
        Menu::new("Help").items([
            MenuItem::action("Welcome Guide", WelcomeGuide),
            MenuItem::action("Markdown Cheat Sheet", CheatSheet),
            MenuItem::action("Keyboard Shortcuts", ShowShortcuts),
            MenuItem::action("Documentation", Documentation),
            MenuItem::action("Start Screen", StartScreen),
            MenuItem::separator(),
            MenuItem::action("About Peanut Writer", About),
        ]),
    ]);
}
