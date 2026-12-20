//! Peanut Writer: a Markdown word processor with typeset pages beside it. The app is `run`; the views are public for tools like the screenshot example.

mod assets;
mod preview;
mod recent;
mod text_field;
mod ui;
pub mod workspace;

use std::path::{Path, PathBuf};

use gpui::{
    Action, App, AppContext, Bounds, KeyBinding, Menu, MenuItem, PathPromptOptions,
    SystemMenuType, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, actions, point, px,
    size,
};
use workspace::Workspace;

actions!(app, [Quit, NewDocument, Open, ClearRecent]);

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
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            init(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-n", NewDocument, None),
                KeyBinding::new("cmd-o", Open, None),
            ]);
            cx.on_action(|_: &Quit, cx| quit(cx));
            cx.on_action(|_: &NewDocument, cx| new_window(None, cx));
            cx.on_action(|_: &Open, cx| open_prompt(cx));
            cx.on_action(|a: &OpenRecent, cx| open_path(&a.path, cx));
            cx.on_action(|_: &ClearRecent, cx| recent::clear(cx));
            set_menus(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
            if paths.is_empty() {
                let (text, base) = welcome();
                new_window(Some((text, None, base, "Welcome".to_string())), cx);
            }
            for path in paths {
                open_path(&path, cx);
            }
            cx.activate(true);
        });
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

/// Opens a window: (text, path, base folder, name), or a blank untitled document.
pub fn new_window(doc: Option<(String, Option<PathBuf>, Option<PathBuf>, String)>, cx: &mut App) {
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
    cx.open_window(options, move |window, cx| {
        let ws = cx.new(|cx| Workspace::new(&text, path, base, &name, window, cx));
        let handle = ws.clone();
        window.on_window_should_close(cx, move |window, cx| {
            handle.update(cx, |ws, cx| ws.should_close(window, cx))
        });
        ws
    })
    .detach_and_log_err(cx);
}

pub fn open_prompt(cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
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

fn open_path(path: &Path, cx: &mut App) {
    // Already open: bring its window forward.
    for handle in cx.windows() {
        if let Some(ws) = handle.downcast::<Workspace>()
            && ws
                .update(cx, |ws, window, _| {
                    let same = ws.path() == Some(path);
                    if same {
                        window.activate_window();
                    }
                    same
                })
                .unwrap_or(false)
        {
            return;
        }
    }
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let name = path
                .file_stem()
                .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned());
            let base = path.parent().map(Path::to_path_buf);
            new_window(Some((text, Some(path.to_path_buf()), base, name)), cx);
            recent::remember(path, cx);
        }
        Err(e) => eprintln!("pw: can't open {}: {e}", path.display()),
    }
}

/// Quits once every window's unsaved changes are dealt with (each dirty window asks).
fn quit(cx: &mut App) {
    let mut all_clean = true;
    for handle in cx.windows() {
        if let Some(ws) = handle.downcast::<Workspace>() {
            let clean = ws
                .update(cx, |ws, window, cx| ws.should_close(window, cx))
                .unwrap_or(true);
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
        Menu::new("Peanut Writer").items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit Peanut Writer", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New", NewDocument),
            MenuItem::action("Open…", Open),
            MenuItem::submenu(Menu::new("Open Recent").items(open_recent)),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As…", SaveAs),
            MenuItem::separator(),
            MenuItem::action("Export as PDF…", ExportPdf),
            MenuItem::action("Sync Files", SyncFiles),
            MenuItem::action("Show in Finder", RevealInFinder),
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
        ]),
        Menu::new("Format").items([
            MenuItem::action("Bold", Bold),
            MenuItem::action("Italic", Italic),
            MenuItem::action("Strikethrough", Strikethrough),
            MenuItem::action("Highlight", Highlight),
            MenuItem::action("Code", Code),
            MenuItem::action("Link", Link),
            MenuItem::action("Clear Formatting", ClearFormatting),
            MenuItem::separator(),
            MenuItem::action("Normal Text", NormalText),
            MenuItem::action("Heading 1", Heading1),
            MenuItem::action("Heading 2", Heading2),
            MenuItem::action("Heading 3", Heading3),
            MenuItem::action("Quote", Quote),
            MenuItem::action("Bulleted List", BulletList),
            MenuItem::action("Numbered List", NumberedList),
            MenuItem::action("Code Block", CodeBlock),
        ]),
        Menu::new("Insert").items([
            MenuItem::action("Picture…", InsertPicture),
            MenuItem::action("Table", InsertTable),
            MenuItem::action("Equation", InsertEquation),
            MenuItem::action("Footnote", InsertFootnote),
            MenuItem::action("Divider", Divider),
        ]),
        Menu::new("View").items([
            MenuItem::action("Outline", ToggleOutline),
            MenuItem::action("Markdown", ToggleMarkdown),
            MenuItem::action("Focus on Section", ToggleFocus),
            MenuItem::separator(),
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Zoom to Fit", ZoomFit),
        ]),
    ]);
}
