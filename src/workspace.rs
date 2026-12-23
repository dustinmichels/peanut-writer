//! A document window: title bar, ribbon, outline, editor, preview, status bar.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use editor::{BlockStyle, Editor, EditorEvent};
use gpui::{
    AnimationExt, App, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton,
    PromptLevel, SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use render::TemplateInfo;
use theme::{UI_FONT, WRITING_FONT, theme};

use crate::{
    document::{self, Stamp},
    preview::{Preview, PreviewEvent},
    settings_dialog::{SettingsDialog, SettingsEvent},
    stats_dialog::{StatsDialog, StatsEvent},
    text_field::{TextField, TextFieldEvent},
    ui::{
        Disable, big_button, button, group, icon, modal, peanut, ribbon_button, row, stack, tooltip,
    },
};

actions!(
    workspace,
    [
        NewDocument,
        Open,
        Save,
        SaveAs,
        ExportPdf,
        ExportWord,
        ExportWeb,
        SyncFiles,
        RevealInFinder,
        ShowPackageContents,
        Find,
        CommandPalette,
        FindNext,
        FindPrevious,
        GoToLine,
        ToggleOutline,
        ToggleMarkdown,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        Undo,
        Redo,
        NextTab,
        PreviousTab,
        Bold,
        Italic,
        Strikethrough,
        Highlight,
        Code,
        Link,
        ClearFormatting,
        NormalText,
        Heading1,
        Heading2,
        Heading3,
        Quote,
        BulletList,
        NumberedList,
        CodeBlock,
        Divider,
        InsertPicture,
        InsertPictureGrid,
        InsertTable,
        PasteTable,
        InsertEquation,
        InsertCrossRef,
        InsertFootnote,
        Indent,
        Outdent,
        CloseWindow,
        ToggleFocus,
        OpenSettings,
        ToggleVersions,
        WordStats,
        UnusedPictures,
        UnusedSources,
        PeanutControllerOpen,
        ChangeTemplate,
        CustomizeTemplate,
        OpenTemplateStudio,
        ManageTemplatesOpen,
        DocumentProperties,
        TogglePreview,
        HideAllPanes,
        GotoHeading,
        ShowShortcuts,
        CheatSheet,
        WelcomeGuide,
        About,
        ToggleLineNumbers,
        RestoreDefaultView,
        AppearanceLight,
        AppearanceDark,
        AppearanceSystem,
        StartScreen,
        Documentation,
    ]
);

/// A menu bar item for a palette command (by its label) without an action of its own.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = workspace, no_json)]
pub struct RunCommand(pub &'static str);

pub fn init(cx: &mut App) {
    let c = Some("Workspace");
    cx.bind_keys([
        KeyBinding::new("cmd-s", Save, c),
        KeyBinding::new("cmd-shift-s", SaveAs, c),
        KeyBinding::new("cmd-e", ExportPdf, c),
        KeyBinding::new("cmd-shift-e", ExportWord, c),
        KeyBinding::new("alt-cmd-e", ExportWeb, c),
        KeyBinding::new("cmd-shift-y", SyncFiles, c),
        KeyBinding::new("cmd-f", Find, c),
        KeyBinding::new("cmd-shift-p", CommandPalette, c),
        KeyBinding::new("cmd-shift-b", ToggleOutline, c),
        KeyBinding::new("ctrl-cmd-m", ToggleMarkdown, c),
        KeyBinding::new("cmd-=", ZoomIn, c),
        KeyBinding::new("cmd--", ZoomOut, c),
        KeyBinding::new("cmd-0", ZoomFit, c),
        KeyBinding::new("cmd-z", Undo, c),
        KeyBinding::new("cmd-shift-z", Redo, c),
        KeyBinding::new("ctrl-tab", NextTab, c),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, c),
        KeyBinding::new("cmd-shift-h", Highlight, c),
        KeyBinding::new("cmd-\\", ClearFormatting, c),
        KeyBinding::new("alt-cmd-0", NormalText, c),
        KeyBinding::new("alt-cmd-1", Heading1, c),
        KeyBinding::new("alt-cmd-2", Heading2, c),
        KeyBinding::new("alt-cmd-3", Heading3, c),
        KeyBinding::new("cmd-shift-9", Quote, c),
        KeyBinding::new("cmd-shift-8", BulletList, c),
        KeyBinding::new("cmd-shift-7", NumberedList, c),
        KeyBinding::new("cmd-w", CloseWindow, c),
        KeyBinding::new("cmd-g", FindNext, c),
        KeyBinding::new("cmd-shift-g", FindPrevious, c),
        KeyBinding::new("alt-cmd-g", GoToLine, c),
        KeyBinding::new("alt-cmd-f", InsertFootnote, c),
        KeyBinding::new("cmd-shift-f", ToggleFocus, c),
        KeyBinding::new("cmd-,", OpenSettings, c),
        KeyBinding::new("cmd-r", TogglePreview, c),
        KeyBinding::new("alt-cmd-y", HideAllPanes, c),
        KeyBinding::new("cmd-p", GotoHeading, c),
        KeyBinding::new("alt-cmd-/", ShowShortcuts, c),
        KeyBinding::new("tab", NextTab, Some("HelpDialog")),
        KeyBinding::new("shift-tab", PreviousTab, Some("HelpDialog")),
    ]);
    outline::init(cx);
}

mod design;
mod extras;
mod figures;
mod help;
mod history;
mod notes;
mod outline;

use help::Help;
pub use outline::{FocusOutline, FoldOutline, UnfoldOutline};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    File,
    Home,
    Insert,
    Figures,
    Notes,
    Design,
    Versions,
    Cleanup,
    View,
}

/// The editor's share of the width beside the preview stays within these.
const SPLIT_MIN: f32 = 0.28;
const SPLIT_MAX: f32 = 0.75;

const TABS: [(Tab, &str); 9] = [
    (Tab::File, "File"),
    (Tab::Home, "Home"),
    (Tab::Insert, "Insert"),
    (Tab::Figures, "Figures & Tables"),
    (Tab::Notes, "References"),
    (Tab::Design, "Design"),
    (Tab::Versions, "Versions"),
    (Tab::Cleanup, "Cleanup"),
    (Tab::View, "View"),
];

type Cmd = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

/// The command palette's commands: label, shortcut, what it does.
const COMMANDS: &[(&str, &str, Cmd)] = &[
    ("New Document", "⌘N", |_, _, cx| crate::new_document(cx)),
    ("Open…", "⌘O", |_, _, cx| crate::open_prompt(cx)),
    ("Save", "⌘S", |w, win, cx| w.user_save(win, cx)),
    ("Save As…", "⇧⌘S", |w, win, cx| w.save_as(win, cx)),
    ("Export as PDF…", "⌘E", |w, win, cx| {
        w.export_pdf(win, cx)
    }),
    ("Export as Word…", "⇧⌘E", |w, win, cx| {
        w.export_as(Format::Docx, win, cx)
    }),
    ("Export as Web Page", "⌥⌘E", |w, win, cx| {
        w.export_web(win, cx)
    }),
    ("Sync Files", "⇧⌘Y", |w, win, cx| w.sync_files(win, cx)),
    ("New Window", "⇧⌘N", |_, _, cx| crate::start_window(cx)),
    ("Open Recent…", "⇧⌘O", |w, win, cx| {
        w.open_recent_dialog(win, cx)
    }),
    ("Browse Recent Documents…", "", |w, win, cx| {
        w.open_browse_recent(win, cx)
    }),
    ("Show in Finder", "", |w, _, cx| w.reveal(cx)),
    ("Show Package Contents", "", |w, _, cx| {
        w.show_package_contents(cx)
    }),
    ("Settings…", "⌘,", |w, win, cx| w.open_settings(win, cx)),
    ("Peanut Controller", "", |w, win, cx| {
        w.open_peanut_controller(win, cx)
    }),
    ("Check for Updates…", "", |_, _, cx| {
        crate::updater::check(cx)
    }),
    ("Install ‘pw’ Command in PATH", "", |w, _, cx| {
        w.pw_command(crate::cli::install, cx)
    }),
    ("Uninstall ‘pw’ Command", "", |w, _, cx| {
        w.pw_command(crate::cli::uninstall, cx)
    }),
    ("Close Window", "⌘W", |w, win, cx| {
        if w.should_close(win, cx) {
            win.remove_window();
        }
    }),
    ("Unused Pictures…", "", |w, win, cx| {
        w.open_cleanup(crate::cleanup::CleanupTab::Pictures, win, cx)
    }),
    ("Unused Sources…", "", |w, win, cx| {
        w.open_cleanup(crate::cleanup::CleanupTab::Sources, win, cx)
    }),
    ("Find", "⌘F", |w, win, cx| w.open_find(win, cx)),
    ("Undo", "⌘Z", |w, _, cx| w.edit(cx, |e, cx| e.undo(cx))),
    ("Redo", "⇧⌘Z", |w, _, cx| w.edit(cx, |e, cx| e.redo(cx))),
    ("Find Next", "⌘G", |_, win, cx| {
        win.dispatch_action(Box::new(FindNext), cx)
    }),
    ("Find Previous", "⇧⌘G", |_, win, cx| {
        win.dispatch_action(Box::new(FindPrevious), cx)
    }),
    ("Select Line", "⌘L", |w, _, cx| {
        w.edit(cx, |e, cx| e.select_line(cx))
    }),
    ("Move to Start of Block", "⌘←", |w, _, cx| {
        w.edit(cx, |e, cx| e.jump_block(false, false, cx))
    }),
    ("Move to End of Block", "⌘→", |w, _, cx| {
        w.edit(cx, |e, cx| e.jump_block(true, false, cx))
    }),
    ("Move to Previous Heading", "⌘↑", |w, _, cx| {
        w.edit(cx, |e, cx| e.jump_heading(false, false, cx))
    }),
    ("Move to Next Heading", "⌘↓", |w, _, cx| {
        w.edit(cx, |e, cx| e.jump_heading(true, false, cx))
    }),
    ("Delete Line", "⇧⌘K", |w, _, cx| {
        w.edit(cx, |e, cx| e.delete_line(cx))
    }),
    ("Move Line Up", "⌥↑", |w, _, cx| {
        w.edit(cx, |e, cx| e.move_lines(false, cx))
    }),
    ("Move Line Down", "⌥↓", |w, _, cx| {
        w.edit(cx, |e, cx| e.move_lines(true, cx))
    }),
    ("Copy Line Up", "⇧⌥↑", |w, _, cx| {
        w.edit(cx, |e, cx| e.copy_lines(false, cx))
    }),
    ("Copy Line Down", "⇧⌥↓", |w, _, cx| {
        w.edit(cx, |e, cx| e.copy_lines(true, cx))
    }),
    ("Insert Page Break", "⌘↩", |w, _, cx| {
        w.edit(cx, |e, cx| e.insert_page_break(cx))
    }),
    ("Increase All Heading Levels", "", |w, _, cx| {
        w.shift_headings(1, cx)
    }),
    ("Decrease All Heading Levels", "", |w, _, cx| {
        w.shift_headings(-1, cx)
    }),
    ("Bold", "⌘B", |w, _, cx| w.inline("**", cx)),
    ("Italic", "⌘I", |w, _, cx| w.inline("*", cx)),
    ("Strikethrough", "⇧⌘X", |w, _, cx| w.inline("~~", cx)),
    ("Highlight", "⇧⌘H", |w, _, cx| w.inline("==", cx)),
    ("Code", "⌘`", |w, _, cx| w.inline("`", cx)),
    ("Link…", "⌘K", |w, win, cx| w.open_link_dialog(win, cx)),
    ("Clear Formatting", "⌘\\", |w, _, cx| {
        w.edit(cx, |e, cx| e.clear_formatting(cx))
    }),
    ("Normal Text", "⌥⌘0", |w, _, cx| {
        w.block(BlockStyle::Normal, cx)
    }),
    ("Heading 1", "⌥⌘1", |w, _, cx| {
        w.block(BlockStyle::Heading(1), cx)
    }),
    ("Heading 2", "⌥⌘2", |w, _, cx| {
        w.block(BlockStyle::Heading(2), cx)
    }),
    ("Heading 3", "⌥⌘3", |w, _, cx| {
        w.block(BlockStyle::Heading(3), cx)
    }),
    ("Heading 4", "⌥⌘4", |w, _, cx| {
        w.block(BlockStyle::Heading(4), cx)
    }),
    ("Quote", "⇧⌘9", |w, _, cx| {
        w.block(BlockStyle::Quote, cx)
    }),
    ("Bulleted List", "⇧⌘8", |w, _, cx| {
        w.block(BlockStyle::BulletList, cx)
    }),
    ("Numbered List", "⇧⌘7", |w, _, cx| {
        w.block(BlockStyle::NumberedList, cx)
    }),
    ("Code Block", "", |w, _, cx| {
        w.block(BlockStyle::CodeBlock, cx)
    }),
    ("Increase Indent", "⌘]", |w, _, cx| {
        w.edit(cx, |e, cx| e.indent(cx))
    }),
    ("Decrease Indent", "⌘[", |w, _, cx| {
        w.edit(cx, |e, cx| e.outdent(cx))
    }),
    ("Insert Picture…", "", |w, win, cx| {
        w.open_picture_dialog(win, cx)
    }),
    ("Insert Picture Grid…", "", |w, win, cx| {
        w.choose_pictures(true, win, cx)
    }),
    ("Insert Table…", "", |w, win, cx| {
        w.new_table(3, 3, win, cx)
    }),
    ("Paste Table…", "", |w, win, cx| {
        w.open_paste_table(win, cx)
    }),
    ("Insert Equation…", "", |w, win, cx| {
        w.new_equation(win, cx)
    }),
    ("Insert Cross-reference…", "", |w, win, cx| {
        w.open_crossref_dialog(win, cx)
    }),
    ("Footnote…", "⌥⌘F", |w, win, cx| {
        w.open_footnote_dialog(win, cx)
    }),
    ("All Footnotes", "", |w, win, cx| w.open_all_notes(win, cx)),
    ("Citation…", "", |w, win, cx| {
        w.open_citation_dialog(win, cx)
    }),
    ("All Sources", "", |w, win, cx| w.toggle_references(win, cx)),
    ("Citation Style…", "", |w, win, cx| {
        w.open_style_dialog(win, cx)
    }),
    ("Insert Reference List", "", |w, win, cx| {
        w.insert_reference_list(win, cx)
    }),
    ("Sync Zotero", "", |w, win, cx| {
        w.toggle_zotero_sync(win, cx)
    }),
    ("Update Sources from Zotero", "", |w, _, cx| {
        w.update_sources(cx)
    }),
    ("Set Up Zotero…", "", |w, win, cx| w.zotero_setup(win, cx)),
    ("Insert Divider", "", |w, _, cx| {
        w.insert_block("---", cx);
    }),
    ("Insert Table of Contents", "", |w, win, cx| {
        w.insert_item("toc", win, cx)
    }),
    ("Insert Lorem Ipsum", "", |w, win, cx| {
        w.insert_item("lorem", win, cx)
    }),
    ("Insert Note", "", |w, win, cx| {
        w.insert_item("callout-note", win, cx)
    }),
    ("Insert Tip", "", |w, win, cx| {
        w.insert_item("callout-tip", win, cx)
    }),
    ("Insert Important", "", |w, win, cx| {
        w.insert_item("callout-important", win, cx)
    }),
    ("Insert Warning", "", |w, win, cx| {
        w.insert_item("callout-warning", win, cx)
    }),
    ("Insert Caution", "", |w, win, cx| {
        w.insert_item("callout-caution", win, cx)
    }),
    ("Show Outline", "⇧⌘B", |w, _, cx| w.toggle_outline(cx)),
    ("Show Markdown", "⌃⌘M", |w, _, cx| w.toggle_markdown(cx)),
    ("Focus on Section", "⇧⌘F", |w, _, cx| w.toggle_focus(cx)),
    ("Show Versions", "", |w, win, cx| w.toggle_versions(win, cx)),
    ("Show Preview", "⌘R", |w, _, cx| w.toggle_preview(cx)),
    ("Hide All Panes", "⌥⌘Y", |w, _, cx| w.hide_all_panes(cx)),
    ("Toggle Line Numbers", "", |w, _, cx| {
        w.toggle_line_numbers(cx)
    }),
    ("Restore Default View", "", |w, win, cx| {
        w.restore_view(win, cx)
    }),
    ("Appearance: Light", "", |w, win, cx| {
        w.set_appearance("light", win, cx)
    }),
    ("Appearance: Dark", "", |w, win, cx| {
        w.set_appearance("dark", win, cx)
    }),
    ("Appearance: Follow System", "", |w, win, cx| {
        w.set_appearance("system", win, cx)
    }),
    ("Go to Heading…", "⌘P", |w, win, cx| {
        w.open_palette_with(true, win, cx)
    }),
    ("Focus Outline", "⌥⌘O", |w, win, cx| {
        w.focus_outline(win, cx)
    }),
    ("Fold Outline Level", "⌥⌘[", |w, _, cx| {
        w.fold_outline(-1, cx)
    }),
    ("Unfold Outline Level", "⌥⌘]", |w, _, cx| {
        w.fold_outline(1, cx)
    }),
    ("Keyboard Shortcuts", "⌥⌘/", |w, win, cx| {
        w.show_help(Help::Shortcuts { navigation: false }, win, cx)
    }),
    ("Markdown Cheat Sheet", "", |w, win, cx| {
        w.show_help(Help::CheatSheet, win, cx)
    }),
    ("Welcome Guide", "", |_, _, cx| crate::open_welcome(cx)),
    ("Start Screen (New, Open, Recent)", "", |w, _, cx| {
        w.show_start(cx)
    }),
    ("Documentation", "", |_, _, cx| cx.open_url(help::DOCS)),
    ("About Peanut Writer", "", |w, win, cx| {
        w.show_help(Help::About, win, cx)
    }),
    ("New Version", "", |w, win, cx| w.start_new_version(win, cx)),
    ("Word Stats", "", |w, win, cx| w.open_stats(win, cx)),
    ("Zoom In", "⌘=", |w, _, cx| {
        w.preview
            .update(cx, |p, cx| p.zoom_by(crate::preview::ZOOM_STEP, cx))
    }),
    ("Zoom Out", "⌘-", |w, _, cx| {
        w.preview
            .update(cx, |p, cx| p.zoom_by(1. / crate::preview::ZOOM_STEP, cx))
    }),
    ("Zoom to Fit", "⌘0", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_fit(cx))
    }),
    ("Properties…", "", |w, win, cx| w.open_properties(win, cx)),
    ("Indent Paragraphs", "", |w, _, cx| w.toggle_indent(cx)),
    (
        "Change Template (See All Templates)…",
        "",
        |w, win, cx| w.open_templates_dialog(win, cx),
    ),
    ("Customize Template", "", |w, win, cx| {
        w.toggle_customize(win, cx)
    }),
    ("Template Studio", "", |w, win, cx| w.toggle_studio(win, cx)),
    ("Save as Template…", "", |w, win, cx| {
        w.save_as_template(win, cx)
    }),
    ("Manage Templates…", "", |w, win, cx| {
        w.open_manage_templates(win, cx);
    }),
    ("Import Template…", "", |w, win, cx| {
        w.import_template(win, cx)
    }),
    ("Open Templates Folder", "", |w, _, cx| {
        w.open_templates_folder(cx)
    }),
];

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Pdf,
    Docx,
    Html,
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Docx => "docx",
            Format::Html => "html",
        }
    }
}

struct Palette {
    field: Entity<TextField>,
    selected: usize,
    /// ⌘P: only the headings.
    goto: bool,
    _sub: Subscription,
}

/// A palette row: a command, a heading to go to, or a template to use.
#[derive(Clone, Copy)]
enum Entry {
    Cmd(usize),
    Goto(usize),
    Template(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Info,
    Success,
    Error,
}

/// A toast's button: its label, and what it does (the toast closes after).
type ToastAction = (
    &'static str,
    Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>,
);

fn toast_action(
    label: &'static str,
    run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> ToastAction {
    (label, Rc::new(run))
}

struct Toast {
    id: usize,
    text: SharedString,
    tone: Tone,
    actions: Vec<ToastAction>,
}

/// The status bar's click-to-read popovers.
#[derive(Clone, Copy, PartialEq)]
enum StatusPopover {
    Notes,
    FormatError,
}

#[derive(Clone, Copy)]
enum AfterSave {
    Stay,
    Sync,
    Close,
}

struct FindBar {
    field: Entity<TextField>,
    replace: Entity<TextField>,
    case: bool,
    regexp: bool,
    word: bool,
    matches: Vec<Range<usize>>,
    current: usize,
    _subs: [Subscription; 2],
}

/// CodeMirror's Go to Line prompt.
struct GotoBar {
    field: Entity<TextField>,
    _sub: Subscription,
}

/// A recently opened document, as Browse Recent Documents lists it.
struct RecentRow {
    path: PathBuf,
    name: String,
    folder: String,
    modified: Option<SystemTime>,
    size: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum RecentSort {
    Name,
    Folder,
    Modified,
    Size,
}

/// Open Recent… (the last few) or Browse Recent Documents (every remembered document,
/// filtered and sorted).
struct RecentDialog {
    browse: bool,
    /// Open from Folder (`pw .`): the folder's documents instead, and New Document there.
    folder: Option<PathBuf>,
    field: Entity<TextField>,
    rows: Vec<RecentRow>,
    /// How many documents are remembered.
    total: usize,
    /// The row (of those shown) ↑↓ move and ↩ opens.
    selected: usize,
    scroll: gpui::ScrollHandle,
    sort: RecentSort,
    descending: bool,
    _sub: Subscription,
}

pub struct Workspace {
    focus: FocusHandle,
    editor: Entity<Editor>,
    preview: Entity<Preview>,
    path: Option<PathBuf>,
    base_dir: Option<PathBuf>,
    /// Untitled: `Untitled.md` in a temporary folder of its own, whose sidecars (`Untitled.bib`,
    /// settings) and pictures Save As carries to the new document (old scratch()).
    scratch: Option<PathBuf>,
    /// The native window title last set (name, plus " — Edited" while dirty).
    shown_title: String,
    name: String,
    dirty: bool,
    tab: Tab,
    collapsed: bool,
    show_outline: bool,
    show_markdown: bool,
    /// The editor's share of the width beside the outline.
    split: f32,
    dragging_split: bool,
    words: usize,
    templates: Vec<TemplateInfo>,
    find: Option<FindBar>,
    goto: Option<GotoBar>,
    palette: Option<Palette>,
    export_open: bool,
    /// The toasts over the bottom right, oldest first.
    toasts: Vec<Toast>,
    toast_id: usize,
    /// "— Auto-saved" shows in the title bar for a moment after an autosave.
    autosaved: bool,
    /// The status bar's open popover.
    status_popover: Option<StatusPopover>,
    /// Narrow (≤ 960 px): the panes that hid for it (outline, preview), shown again on widening.
    narrow: Option<(bool, bool)>,
    /// The document's file and its `Name.bib` as last read or written, to notice outside edits.
    seen: Stamp,
    bib_seen: Stamp,
    autosave: Option<gpui::Task<()>>,
    count_words: Option<gpui::Task<()>>,
    selected_words: usize,
    /// The next text change is a reload, not an edit.
    loading: bool,
    asking_reload: bool,
    start: bool,
    /// The Start dialog's recent document ↑↓ highlight, which ↩ opens.
    start_row: usize,
    recent: Option<RecentDialog>,
    settings: Option<(Entity<SettingsDialog>, Subscription)>,
    show_versions: bool,
    show_preview: bool,
    /// ⌥⌘Y: the panes it hid (outline, versions, preview, ribbon open), to restore.
    hidden_panes: Option<(bool, bool, bool, bool)>,
    sync_scroll: bool,
    outline: outline::OutlineState,
    /// The help dialog shown, and its keyboard focus.
    help: Option<(Help, FocusHandle)>,
    version_name: Option<(Entity<TextField>, Subscription)>,
    history: history::History,
    stats: Option<(Entity<StatsDialog>, Subscription)>,
    /// Auto format is running.
    formatting: bool,
    /// Why Auto format last failed.
    format_error: Option<SharedString>,
    /// How saving formats headings, for the status bar.
    rules: Option<String>,
    /// Saving formats the Markdown (the status bar's "Format on save").
    auto_format: bool,
    /// The window's width when last drawn: narrow windows compact the title bar and ribbon tabs.
    width: f32,
    more_open: bool,
    /// The text the peanOUT copies were last written from.
    synced: Option<String>,
    exports_pending: usize,
    /// The open dialog (figure, table, citation…), drawn over the window; one at a time.
    modal: Option<(gpui::AnyView, Subscription)>,
    /// The references, the References pane and Zotero's status.
    cites: notes::Cites,
    /// Insert → Table's size grid, while open.
    table_picker: Option<(Entity<crate::dialogs::TableSizePicker>, Subscription)>,
    design: design::DesignState,
    extras: extras::Extras,
    _subs: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        text: &str,
        path: Option<PathBuf>,
        base_dir: Option<PathBuf>,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scratch = path.is_none().then(scratch_md).flatten();
        let base_dir = base_dir.or_else(|| scratch.as_deref()?.parent().map(Path::to_path_buf));
        let editor = cx.new(|cx| Editor::new(text, window, cx));
        editor.update(cx, |e, cx| {
            e.set_base_dir(base_dir.clone());
            e.set_math_renderer(figures::math_renderer(), cx);
        });
        let preview = cx.new(|_| Preview::new());
        let design = design::DesignState::new(path.as_deref(), cx);
        let layout = crate::settings::global();
        let subs = vec![
            cx.subscribe_in(&editor, window, Self::on_editor_event),
            cx.subscribe_in(&preview, window, Self::on_preview_event),
        ];
        let mut this = Self {
            focus: cx.focus_handle(),
            editor,
            preview,
            path,
            base_dir,
            scratch,
            shown_title: String::new(),
            name: name.to_string(),
            dirty: false,
            tab: Tab::Home,
            collapsed: false,
            show_outline: layout.outline.unwrap_or(true),
            show_markdown: false,
            split: layout.split.map_or(0.5, |s| s.clamp(SPLIT_MIN, SPLIT_MAX)),
            dragging_split: false,
            words: 0,
            templates: render::templates(),
            find: None,
            goto: None,
            palette: None,
            export_open: false,
            toasts: Vec::new(),
            toast_id: 0,
            autosaved: false,
            status_popover: None,
            narrow: None,
            seen: None,
            bib_seen: None,
            autosave: None,
            count_words: None,
            selected_words: 0,
            loading: false,
            asking_reload: false,
            start: false,
            start_row: 0,
            recent: None,
            settings: None,
            show_versions: false,
            show_preview: layout.preview.unwrap_or(true),
            hidden_panes: None,
            sync_scroll: true,
            outline: outline::OutlineState::new(cx),
            help: None,
            version_name: None,
            history: history::History::default(),
            stats: None,
            formatting: false,
            format_error: None,
            rules: None,
            auto_format: false,
            width: 1440.,
            more_open: false,
            synced: None,
            exports_pending: 0,
            modal: None,
            cites: Default::default(),
            table_picker: None,
            design,
            extras: extras::Extras::new(cx),
            _subs: subs,
        };
        this._subs.push(
            cx.observe_window_appearance(window, |_, window, cx| apply_appearance(window, cx)),
        );
        apply_appearance(window, cx);
        if layout.show_markdown == Some(true) {
            this.show_markdown = true;
            this.edit(cx, |e, cx| e.set_show_markdown(true, cx));
        }
        if layout.line_numbers == Some(true) {
            this.edit(cx, |e, cx| e.set_line_numbers(true, cx));
        }
        if layout.focus_section == Some(true) {
            this.edit(cx, |e, cx| e.focus_section(Some(e.cursor_line()), cx));
        }
        if layout.versions == Some(true) {
            this.set_versions_shown(true, window, cx);
        }
        this.note_files();
        this.init_cites(window, cx);
        this.schedule_count(cx);
        this.refresh_settings(cx);
        if let Some(problem) = crate::settings::problem(this.sidecar_md()) {
            this.toast(problem, Tone::Error, Vec::new(), cx);
        }
        this.sync_peanut(cx);
        this.typeset(window, cx);
        window.set_window_title(&this.name);
        this.editor.focus_handle(cx).focus(window, cx);
        // Outside edits (other editors, AI agents) show within a second; a backup every 10 min.
        if let Some(md) = this.path.clone() {
            this.backup_later(md, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            for tick in 1usize.. {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    this.check_outside_edits(window, cx);
                    this.sync_references(cx);
                    this.check_templates(window, cx);
                    if tick.is_multiple_of(600)
                        && let Some(md) = this.path.clone()
                    {
                        this.backup_later(md, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    /// The Start dialog: Create New, Open…, Open Sample, recent documents.
    pub fn show_start(&mut self, cx: &mut Context<Self>) {
        self.start = true;
        self.start_row = 0;
        cx.notify();
    }

    /// Create New: name a document and choose where it goes.
    fn start_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_start(window, cx);
        self.save_as(window, cx);
    }

    fn close_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start = false;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Open Sample: the welcome guide, as an unsaved document in this window.
    fn open_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, base) = crate::welcome();
        self.base_dir = base.clone();
        self.name = "Welcome".into();
        window.set_window_title(&self.name);
        self.edit(cx, |e, _| e.set_base_dir(base));
        self.load_text(&text, cx);
        self.close_start(window, cx);
    }

    /// Open Recent… (⇧⌘O): the last few documents; New Document, Open Other…, Browse All.
    pub fn open_recent_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_recent(false, window, cx);
    }

    /// Browse Recent Documents: every remembered document, filtered and sorted.
    pub fn open_browse_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_recent(true, window, cx);
    }

    fn show_recent(&mut self, browse: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = crate::recent::load();
        let total = all.len();
        let paths: Vec<PathBuf> = if browse {
            all
        } else {
            all.into_iter()
                .filter(|p| p.exists())
                .take(crate::recent::SHOWN)
                .collect()
        };
        let rows = paths
            .into_iter()
            .map(|path| {
                let meta = std::fs::metadata(&path).ok();
                let folder = document::shown_path(&path)
                    .parent()
                    .map_or(String::new(), home_relative);
                RecentRow {
                    name: document::name(&path),
                    folder,
                    modified: meta.as_ref().and_then(|m| m.modified().ok()),
                    size: meta.map_or(0, |m| m.len()),
                    path,
                }
            })
            .collect();
        self.show_rows(browse, None, rows, total, window, cx);
    }

    /// Open from Folder: the documents in `dir` (packages, Markdown and text files), filtered and
    /// sorted like Browse Recent Documents, or a new one named what's typed, saved there.
    pub fn show_folder(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<RecentRow> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let file = e.file_name().to_string_lossy().into_owned();
                let p = e.path();
                let ext = p.extension()?.to_string_lossy().to_lowercase();
                let doc = if p.is_dir() {
                    ext == "peanut"
                } else {
                    ["md", "markdown", "txt"].contains(&ext.as_str())
                };
                if file.starts_with('.') || !doc {
                    return None;
                }
                let md = document::doc_file(&p).ok()?;
                let meta = std::fs::metadata(&md).ok();
                Some(RecentRow {
                    name: document::name(&md),
                    folder: file,
                    modified: meta.as_ref().and_then(|m| m.modified().ok()),
                    size: meta.map_or(0, |m| m.len()),
                    path: md,
                })
            })
            .collect();
        let total = rows.len();
        self.show_rows(true, Some(dir), rows, total, window, cx);
    }

    fn show_rows(
        &mut self,
        browse: bool,
        folder: Option<PathBuf>,
        rows: Vec<RecentRow>,
        total: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = if folder.is_some() {
            "Filter, or name a new document"
        } else {
            "Filter by name or folder"
        };
        let field = cx.new(|cx| TextField::new(hint, cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, _, e: &TextFieldEvent, window, cx| match e {
                TextFieldEvent::Cancel => this.close_recent(window, cx),
                TextFieldEvent::Submit { .. } => this.recent_submit(window, cx),
                TextFieldEvent::Up => this.recent_step(-1, cx),
                TextFieldEvent::Down => this.recent_step(1, cx),
                TextFieldEvent::Changed => {
                    if let Some(d) = &mut this.recent {
                        d.selected = 0;
                    }
                    cx.notify()
                }
            },
        );
        if browse {
            field.focus_handle(cx).focus(window, cx);
        }
        self.start = false;
        self.recent = Some(RecentDialog {
            browse,
            folder,
            field,
            rows,
            total,
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            sort: RecentSort::Modified,
            descending: true,
            _sub: sub,
        });
        cx.notify();
    }

    /// Moves the recent dialog's selection `by` rows, wrapping round.
    fn recent_step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.recent_shown(cx).len() as isize;
        let Some(d) = &mut self.recent else { return };
        if n > 0 {
            d.selected = (d.selected as isize + by).rem_euclid(n) as usize;
            d.scroll.scroll_to_item(d.selected);
        }
        cx.notify();
    }

    /// ↩ in Browse: the selected document; ⌘↩ is Open Other, or in a folder New Document there
    /// (also ↩ when nothing matches).
    fn recent_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.recent.as_ref().is_some_and(|d| d.folder.is_some());
        let cmd = window.modifiers().platform;
        if folder && (cmd || self.recent_shown(cx).is_empty()) {
            self.create_in_folder(window, cx);
        } else if cmd {
            self.close_recent(window, cx);
            crate::open_prompt(cx);
        } else {
            self.open_recent_selected(window, cx);
        }
    }

    /// New Document in Open from Folder's folder, named what's typed (in this blank window).
    fn create_in_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.recent else { return };
        let Some(dir) = d.folder.clone() else { return };
        let typed = d.field.read(cx).text().trim().to_string();
        let name = if typed.is_empty() { "Untitled" } else { &typed };
        let text =
            document::fill_properties("", name, &document::default_author(), &document::today());
        self.close_recent(window, cx);
        self.load_text(&text, cx);
        self.save_into_package(
            &dir.join(document::safe_file_name(name)),
            AfterSave::Stay,
            window,
            cx,
        );
    }

    /// Opens the recent dialog's selected document.
    fn open_recent_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.recent_shown(cx);
        let Some(d) = &self.recent else { return };
        if let Some(&i) = shown.get(d.selected) {
            let path = d.rows[i].path.clone();
            self.close_recent(window, cx);
            crate::open_path(&path, cx);
        }
    }

    fn close_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recent = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// The recent dialog's rows that match its filter, in its order.
    fn recent_shown(&self, cx: &App) -> Vec<usize> {
        let Some(d) = &self.recent else {
            return Vec::new();
        };
        // Open Recent's short list keeps the order they were opened in.
        if !d.browse {
            return (0..d.rows.len()).collect();
        }
        let q = d.field.read(cx).text().to_lowercase();
        let mut ix: Vec<usize> = (0..d.rows.len())
            .filter(|&i| {
                let r = &d.rows[i];
                r.name.to_lowercase().contains(&q) || r.folder.to_lowercase().contains(&q)
            })
            .collect();
        ix.sort_by(|&a, &b| {
            let (a, b) = (&d.rows[a], &d.rows[b]);
            let o = match d.sort {
                RecentSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                RecentSort::Folder => a.folder.cmp(&b.folder),
                RecentSort::Modified => a.modified.cmp(&b.modified),
                RecentSort::Size => a.size.cmp(&b.size),
            };
            if d.descending { o.reverse() } else { o }
        });
        ix
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The Markdown file the sidecars (`Name.bib`, settings) go beside: the document's, or while
    /// untitled its scratch `Untitled.md`.
    fn sidecar_md(&self) -> Option<&Path> {
        self.path.as_deref().or(self.scratch.as_deref())
    }

    /// Treats the text as unsaved changes, so closing asks to save it (text piped into `pw`).
    pub fn mark_unsaved(&mut self) {
        self.dirty = true;
    }

    /// An untitled window nobody has typed in: opening a document replaces it.
    pub fn is_blank(&self, cx: &App) -> bool {
        let text = self.editor.read(cx).text();
        self.path.is_none()
            && !self.dirty
            && (text.is_empty() || text == crate::new_document_text())
    }

    /// Records the document's files as they are now (just read or written).
    fn note_files(&mut self) {
        self.seen = self.path.as_deref().and_then(document::stamp);
        self.bib_seen = self
            .path
            .as_deref()
            .and_then(|p| document::stamp(&document::sidecar(p, "bib")));
    }

    /// Takes in another app's changes to the document's file or `Name.bib`. With unsaved edits
    /// here, asks which version to keep.
    fn check_outside_edits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(md) = self.path.clone() else { return };
        if self.asking_reload {
            return;
        }
        let bib = document::stamp(&document::sidecar(&md, "bib"));
        if bib != self.bib_seen {
            self.bib_seen = bib;
            self.typeset(window, cx);
        }
        let now = document::stamp(&md);
        if now.is_none() || now == self.seen {
            return;
        }
        let Ok(mut text) = std::fs::read_to_string(&md) else {
            return;
        };
        if text.starts_with('\u{feff}') {
            text.remove(0);
        }
        self.seen = now;
        if text == self.editor.read(cx).text() {
            return;
        }
        if !self.dirty {
            self.load_text(&text, cx);
            return;
        }
        self.asking_reload = true;
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("“{}” was changed in another app.", self.name),
            Some("Keep your unsaved edits here (they save over the file), or use the file's version (Undo brings your edits back)?"),
            &["Keep My Edits", "Use File's Version"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.await.ok();
            this.update_in(cx, |this, window, cx| {
                this.asking_reload = false;
                if this.path.as_ref() != Some(&md) {
                    return;
                }
                if answer.is_none() {
                    this.seen = None;
                    return;
                }
                if answer == Some(1) {
                    this.load_text(&text, cx);
                    this.dirty = false;
                } else if let Err(e) = crate::backup::backup(&md, chrono::Local::now()) {
                    this.seen = None;
                    this.flash(format!("Couldn't back up the file's version: {e}"), cx);
                } else {
                    this.schedule_autosave(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Replaces the text with `text` read from the file, as one undo step, without marking it edited.
    fn load_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let old = self.editor.read(cx).text().to_string();
        self.loading = true;
        replace_changed(&self.editor, &old, text, cx);
        self.dirty = false;
        cx.notify();
    }

    fn request(&self, cx: &App) -> render::Request {
        self.render_request(self.editor.read(cx).text().to_owned(), None)
    }

    fn render_request(&self, markdown: String, template: Option<String>) -> render::Request {
        render::Request {
            markdown,
            base_dir: self.base_dir.clone(),
            template,
            bibliography: self.sidecar_md().map(|p| p.with_extension("bib")),
            custom: self.design.custom().cloned(),
        }
    }

    fn typeset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let req = self.render_request(self.preview_text(cx), self.design.trying());
        self.preview.update(cx, |p, cx| p.update(req, window, cx));
    }

    fn on_editor_event(
        &mut self,
        editor: &Entity<Editor>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            EditorEvent::Changed => {
                if std::mem::take(&mut self.loading) {
                    self.dirty = false;
                } else {
                    self.dirty = true;
                    self.start = false;
                    self.schedule_autosave(window, cx);
                }
                self.schedule_count(cx);
                self.typeset(window, cx);
                self.refresh_find(false, cx);
                self.show_citations(false, cx);
            }
            EditorEvent::Scrolled if self.sync_scroll => {
                let line = editor.read(cx).top_line();
                self.preview.update(cx, |p, cx| p.scroll_to_line(line, cx));
            }
            EditorEvent::Scrolled => {}
            EditorEvent::SectionFocused => self.typeset(window, cx),
            EditorEvent::SelectionChanged => self.count_selection(cx),
            EditorEvent::SlashCommand(id) => self.slash_command(id, window, cx),
            EditorEvent::EditProperties => self.open_properties(window, cx),
            EditorEvent::ConfirmDeleteBlock {
                range,
                broken,
                name,
            } => self.confirm_delete_block(range.clone(), broken.clone(), name.clone(), window, cx),
            EditorEvent::OpenDocuments(paths) => {
                let paths = paths.clone();
                cx.defer(move |cx| {
                    for path in &paths {
                        crate::open_path(path, cx);
                    }
                });
            }
            EditorEvent::NeedsFolder => {
                self.flash(
                    "Save the document first: pictures go in its images folder".into(),
                    cx,
                );
                self.save_as(window, cx);
            }
            EditorEvent::LinkClicked { range, .. } => self.edit_link(range.clone(), window, cx),
            EditorEvent::EditFigure(r) => self.edit_figure(r.clone(), window, cx),
            EditorEvent::EditTable(r) => self.edit_table(r.clone(), window, cx),
            EditorEvent::EditEquation(r) => self.edit_equation(r.clone(), window, cx),
            EditorEvent::EditCrossRef(r) => self.edit_crossref(r.clone(), window, cx),
            EditorEvent::EditFootnote(r) => self.edit_footnote(r.clone(), window, cx),
            EditorEvent::EditCitation(r) => self.edit_citation(r.clone(), window, cx),
            EditorEvent::CiteAction {
                key,
                locator,
                action,
            } => self.cite_action(key.clone(), locator.clone(), *action, window, cx),
        }
        cx.notify();
    }

    /// Inserts a slash menu item by id (ribbon, palette).
    fn insert_item(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = id.to_string();
        self.edit(cx, |e, cx| {
            e.insert_item(&id, cx);
        });
        self.editor.focus_handle(cx).focus(window, cx);
    }

    /// A slash menu item that needs the app: a dialog or a file panel.
    fn slash_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "picture" => self.open_picture_dialog(window, cx),
            "pictureGrid" => self.choose_pictures(true, window, cx),
            "table" => self.new_table(3, 3, window, cx),
            "pasteTable" => self.open_paste_table(window, cx),
            "link" => self.open_link_dialog(window, cx),
            "equation" => self.new_equation(window, cx),
            "crossref" => self.open_crossref_dialog(window, cx),
            "citation" => self.open_citation_dialog(window, cx),
            "footnote" => self.open_footnote_dialog(window, cx),
            // `[@` with no references: New reference… / Cite from Zotero….
            "newReference" | "citeZotero" => self.cite_action(
                String::new(),
                String::new(),
                editor::CiteAction::Add,
                window,
                cx,
            ),
            other => self.flash(format!("“{other}” isn't available yet"), cx),
        }
    }

    fn on_preview_event(
        &mut self,
        _: &Entity<Preview>,
        event: &PreviewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            PreviewEvent::Scrolled(line) => {
                if self.sync_scroll {
                    self.editor.update(cx, |e, cx| e.scroll_to_line(line, cx));
                }
            }
            // A click on a page shows that spot in the editor, unless the panes scroll together
            // (the editor's already there) or the template is being customized.
            PreviewEvent::Picked(_) if self.sync_scroll || self.design.wants_preview() => {}
            // A table of contents entry: the heading, as from the outline (scrolling linked again).
            PreviewEvent::Clicked(line) => {
                self.sync_scroll = true;
                self.goto_line(line, window, cx);
            }
            PreviewEvent::Picked(at) => {
                // Part way along the line as the click was part way to the next line's mark.
                let text = self.editor.read(cx).text();
                let line = at.max(0.) as usize;
                let start = line_start(text, line);
                let len = text[start..].find('\n').unwrap_or(text.len() - start);
                let mut offset = start + (at.fract() * len as f32).round() as usize;
                while !text.is_char_boundary(offset) {
                    offset -= 1;
                }
                self.editor
                    .update(cx, |e, cx| e.select_range(offset..offset, cx));
                self.editor.focus_handle(cx).focus(window, cx);
            }
            // The new pages are lined up with the editor again.
            PreviewEvent::Updated if self.sync_scroll => {
                let line = self.editor.read(cx).top_line();
                self.preview.update(cx, |p, cx| p.scroll_to_line(line, cx));
            }
            PreviewEvent::Updated => {}
        }
        cx.notify();
    }

    // ── Editing ─────────────────────────────────────────────────────────

    fn edit(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor, &mut Context<Editor>)) {
        self.editor.update(cx, f);
    }

    fn inline(&mut self, marker: &str, cx: &mut Context<Self>) {
        self.edit(cx, |e, cx| e.toggle_inline(marker, cx));
    }

    fn block(&mut self, style: BlockStyle, cx: &mut Context<Self>) {
        self.edit(cx, |e, cx| e.set_block_style(style, cx));
    }

    /// Inserts `block` as paragraphs of its own after the cursor's line; returns where it starts.
    fn insert_block(&mut self, block: &str, cx: &mut Context<Self>) -> usize {
        let text = self.editor.read(cx).text();
        let line = self.editor.read(cx).cursor_line();
        let at = line_start(text, line + 1);
        let end_of_line = if at > 0 && text.as_bytes()[at - 1] == b'\n' {
            at - 1
        } else {
            at
        };
        let insertion = format!("\n\n{block}\n");
        self.edit(cx, |e, cx| {
            e.select_range(end_of_line..end_of_line, cx);
            e.insert_text(&insertion, cx);
        });
        end_of_line + 2
    }

    /// Increase / Decrease All Heading Levels; says why when a heading would pass `#` or `######`.
    fn shift_headings(&mut self, delta: i8, cx: &mut Context<Self>) {
        if !self
            .editor
            .update(cx, |e, cx| e.shift_heading_levels(delta, cx))
        {
            let why = if delta > 0 {
                "a heading is already at level 6"
            } else {
                "a heading is already at level 1"
            };
            self.flash(format!("Heading levels unchanged: {why}"), cx);
        }
    }

    /// Remembers a layout choice (`key` in the global settings) for new windows and launches.
    fn remember(
        &mut self,
        key: &str,
        value: Option<impl serde::Serialize>,
        cx: &mut Context<Self>,
    ) {
        if let Some(f) = crate::settings::global_file()
            && let Err(e) = crate::settings::write(&f, key, value)
        {
            self.flash(format!("Couldn't remember the layout: {e}"), cx);
        }
    }

    fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.show_outline = !self.show_outline;
        self.remember("outline", Some(self.show_outline), cx);
        cx.notify();
    }

    fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        self.show_preview = !self.show_preview;
        self.remember("preview", Some(self.show_preview), cx);
        cx.notify();
    }

    fn toggle_line_numbers(&mut self, cx: &mut Context<Self>) {
        let on = !self.editor.read(cx).line_numbers();
        self.edit(cx, |e, cx| e.set_line_numbers(on, cx));
        self.remember("lineNumbers", Some(on), cx);
    }

    /// Restore Default View: Markdown hidden, the outline and preview shown at an even split, the
    /// versions hidden, no section focused and the preview fit to its pane.
    fn restore_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_markdown {
            self.toggle_markdown(cx);
        }
        if !self.show_outline {
            self.toggle_outline(cx);
        }
        if self.editor.read(cx).section_focused() {
            self.toggle_focus(cx);
        }
        if self.show_versions {
            self.toggle_versions(window, cx);
        }
        if !self.show_preview {
            self.toggle_preview(cx);
        }
        self.hidden_panes = None;
        self.split = 0.5;
        self.remember("split", None::<f32>, cx);
        self.preview.update(cx, |p, cx| p.zoom_fit(cx));
        cx.notify();
    }

    /// Appearance → Light, Dark or Follow System ("system"), for every window.
    fn set_appearance(&mut self, mode: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.remember("appearance", Some(mode), cx);
        apply_appearance(window, cx);
    }

    /// ⌥⌘Y: hides the outline, versions, preview and ribbon for writing alone; again restores them.
    fn hide_all_panes(&mut self, cx: &mut Context<Self>) {
        match self.hidden_panes.take() {
            Some((outline, versions, preview, ribbon)) => {
                self.show_outline = outline;
                self.show_versions = versions;
                self.show_preview = preview;
                self.collapsed = !ribbon;
            }
            // Nothing to hide (a window opened with every pane hidden): show the outline and preview.
            None if !(self.show_outline || self.show_versions || self.show_preview) => {
                self.show_outline = true;
                self.show_preview = true;
                self.collapsed = false;
            }
            None => {
                self.hidden_panes = Some((
                    self.show_outline,
                    self.show_versions,
                    self.show_preview,
                    !self.collapsed,
                ));
                self.show_outline = false;
                self.show_versions = false;
                self.show_preview = false;
                self.collapsed = true;
            }
        }
        self.remember("outline", Some(self.show_outline), cx);
        self.remember("versions", Some(self.show_versions), cx);
        self.remember("preview", Some(self.show_preview), cx);
        cx.notify();
    }

    /// Focus on Section: the editor shows only the section the cursor is in, or everything again.
    fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        let on = !self.editor.read(cx).section_focused();
        self.edit(cx, |e, cx| {
            let line = on.then(|| e.cursor_line());
            e.focus_section(line, cx)
        });
        let focused = self.editor.read(cx).section_focused();
        if on && !focused {
            self.flash("Focus on Section needs a heading".into(), cx);
        }
        self.remember("focusSection", Some(focused), cx);
        cx.notify();
    }

    fn toggle_markdown(&mut self, cx: &mut Context<Self>) {
        self.show_markdown = !self.show_markdown;
        let show = self.show_markdown;
        self.edit(cx, |e, cx| e.set_show_markdown(show, cx));
        self.remember("showMarkdown", Some(show), cx);
        cx.notify();
    }

    // ── Files ───────────────────────────────────────────────────────────

    fn count_selection(&mut self, cx: &App) {
        let e = self.editor.read(cx);
        let s = e.selection();
        self.selected_words = if s.start == s.end {
            0
        } else {
            render::word_count(&e.text()[s.start.min(s.end)..s.start.max(s.end)])
        };
    }

    fn schedule_count(&mut self, cx: &mut Context<Self>) {
        self.count_selection(cx);
        let debounce = self.count_words.is_some();
        self.count_words = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
            }
            let Ok(text) = this.update(cx, |this, cx| this.editor.read(cx).text().to_owned())
            else {
                return;
            };
            let words = cx
                .background_executor()
                .spawn(async move { render::word_count(&text) })
                .await;
            this.update(cx, |this, cx| {
                this.words = words;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Saves 2 s after typing stops (documents with a file only).
    fn schedule_autosave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.path.is_none() {
            return;
        }
        self.autosave = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update_in(cx, |this, window, cx| {
                if this.dirty && !this.asking_reload {
                    this.save(window, cx);
                    this.autosaved = !this.dirty;
                }
            })
            .ok();
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            this.update(cx, |this, cx| {
                this.autosaved = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// The user saving (⌘S): with Auto format on, the Markdown is tidied first (one undo step);
    /// with Sync on save, the peanOUT copies follow. Autosaves don't format, so spaces typed a
    /// moment ago aren't trimmed from under the cursor.
    pub fn user_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.autosaved = false;
        self.format_then(Self::save_then_sync, window, cx);
    }

    /// With Auto format on, tidies the Markdown first; then runs `then`.
    fn format_then(&mut self, then: AfterFormat, window: &mut Window, cx: &mut Context<Self>) {
        let set = crate::settings::effective(self.sidecar_md());
        if set.auto_format() {
            self.auto_format(set, Some(then), window, cx);
        } else {
            then(self, &set, window, cx);
        }
    }

    /// Tidies the Markdown with `set`'s format options (one undo step), then runs `then`.
    fn auto_format(
        &mut self,
        set: crate::settings::Settings,
        then: Option<AfterFormat>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.editor.read(cx).text().to_string();
        let opts = set.format_options();
        self.formatting = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let src = before.clone();
            let result = cx
                .background_executor()
                .spawn(async move { render::mdfmt::format(&src, &opts) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.formatting = false;
                this.format_error = None;
                match result {
                    // Typing meanwhile wins: the format is dropped, the save goes ahead.
                    Ok(formatted) if this.editor.read(cx).text() == before => {
                        if formatted != before {
                            replace_changed(&this.editor, &before, &formatted, cx);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => this.format_error = Some(e.to_string().into()),
                }
                if let Some(then) = then {
                    then(this, &set, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn save_then_sync(
        &mut self,
        set: &crate::settings::Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.path.clone() {
            if self.write_to(&path, window, cx)
                && set.sync_on_save == Some(true)
                && self.unsynced(cx)
            {
                self.sync_saved(cx);
            }
        } else {
            self.prompt_save(AfterSave::Stay, window, cx);
        }
    }

    /// Rereads the settings the status bar shows (on opening, saving elsewhere, changing them).
    fn refresh_settings(&mut self, cx: &mut App) {
        let set = crate::settings::effective(self.sidecar_md());
        self.rules = heading_rules(&set);
        self.auto_format = set.auto_format();
        let h2 = set.auto_format() && set.top_level_h2 == Some(true);
        self.editor.update(cx, |e, _| e.set_top_level_h2(h2));
    }

    /// The peanOUT copies are behind the text.
    fn unsynced(&self, cx: &App) -> bool {
        self.synced.as_deref() != Some(self.editor.read(cx).text())
    }

    /// Word Stats: totals, sections and growth across the backups.
    fn open_stats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().to_string();
        let mut backups: Vec<(i64, String)> = self
            .path
            .as_deref()
            .map(crate::backup::list)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|b| Some((b.saved, std::fs::read_to_string(&b.path).ok()?)))
            .collect();
        backups.reverse();
        let dir = self.path.as_deref().and_then(document::save_dir);
        let name = self.name.clone();
        let dialog = cx.new(|cx| StatsDialog::new(text, backups, dir, window, cx).name(name));
        let sub = cx.subscribe(&dialog, |this, _, e: &StatsEvent, cx| match e {
            StatsEvent::Close => {
                this.stats = None;
                cx.notify();
            }
            StatsEvent::Saved(path) => {
                let path = path.clone();
                this.toast(
                    "Saved the word cloud.".into(),
                    Tone::Success,
                    vec![toast_action("Show in Finder", move |_, _, cx| {
                        cx.reveal_path(&path)
                    })],
                    cx,
                );
            }
        });
        self.stats = Some((dialog, sub));
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let md = self.sidecar_md().map(Path::to_path_buf);
        let dialog = cx.new(|cx| SettingsDialog::new(md, window, cx));
        let sub = cx.subscribe_in(
            &dialog,
            window,
            |this, _, e: &SettingsEvent, window, cx| match e {
                SettingsEvent::Changed { reformat } => {
                    this.refresh_settings(cx);
                    this.sync_peanut(cx);
                    apply_appearance(window, cx);
                    // Like the original: turning formatting on (or changing it) shows what it does.
                    if *reformat {
                        let set = crate::settings::effective(this.sidecar_md());
                        this.auto_format(set, None, window, cx);
                    }
                }
                SettingsEvent::Close => {
                    this.settings = None;
                    this.editor.focus_handle(cx).focus(window, cx);
                    cx.notify();
                }
            },
        );
        self.settings = Some((dialog, sub));
        cx.notify();
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.path.clone() {
            Some(path) => {
                self.write_to(&path, window, cx);
            }
            None => self.save_as(window, cx),
        }
    }

    /// Asks for a name and a place, and saves the document in a `Name.peanut` package there,
    /// bringing its pictures, references, settings and template along (Auto formatted first).
    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.format_then(
            |this, _, window, cx| this.prompt_save(AfterSave::Stay, window, cx),
            window,
            cx,
        );
    }

    /// The name save panels offer: the document's, or while untitled its title's.
    fn suggested_name(&self, cx: &App) -> String {
        if self.path.is_some() {
            return self.name.clone();
        }
        let title = render::doc::parse(self.editor.read(cx).text(), None)
            .meta
            .title;
        document::safe_file_name(if title.trim().is_empty() {
            &self.name
        } else {
            &title
        })
    }

    fn prompt_save(&mut self, after: AfterSave, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.suggested_name(cx);
        let rx = cx.prompt_for_new_path(&self.dir_for_prompts(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(chosen))) = rx.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.save_into_package(&chosen, after, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn save_into_package(
        &mut self,
        chosen: &Path,
        after: AfterSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut md = document::package_for(chosen);
        // Its own package under another spelling: saved as itself.
        if let Some(own) = &self.path
            && let Ok(target) = std::fs::canonicalize(&md)
            && std::fs::canonicalize(own).is_ok_and(|p| p == target)
        {
            md = own.clone();
        }
        if self.path.as_ref() != Some(&md) {
            if crate::window_with(&md, Some(window.window_handle()), cx).is_some() {
                let name = document::name(&md);
                self.flash(
                    format!("“{name}” is open in another window: close it there first"),
                    cx,
                );
                return;
            }
            if md.parent().is_some_and(Path::exists) {
                let rx = window.prompt(
                    PromptLevel::Warning,
                    &format!("“{}” already exists. Do you want to replace it?", document::name(&md)),
                    Some("Its package already holds a document of that name; replacing it overwrites that document."),
                    &["Replace", "Cancel"],
                    cx,
                );
                cx.spawn_in(window, async move |this, cx| {
                    if rx.await.ok() == Some(0) {
                        this.update_in(cx, |this, window, cx| {
                            this.save_copy(&md, after, window, cx)
                        })
                        .ok();
                    }
                })
                .detach();
                return;
            }
        }
        self.save_copy(&md, after, window, cx);
    }

    fn save_copy(
        &mut self,
        md: &Path,
        after: AfterSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = self.path.clone();
        if !self.write_to(md, window, cx) {
            return;
        }
        if let Some(old) = old.filter(|p| p != md) {
            self.backup_later(old, cx);
        }
        match after {
            AfterSave::Close => {
                if self.should_close(window, cx) {
                    window.remove_window();
                }
            }
            AfterSave::Sync => self.sync_saved(cx),
            AfterSave::Stay => {
                if crate::settings::effective(Some(md)).sync_on_save == Some(true)
                    && self.unsynced(cx)
                {
                    self.sync_saved(cx);
                }
            }
        }
    }

    /// Writes the text to `path` (filling in an empty title, author and date first). True when saved.
    fn write_to(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let moved = self.path.as_deref() != Some(path);
        // A deleted or moved file is simply written again (old saving.ts).
        let changed = |seen: &Stamp| {
            let now = document::stamp(path);
            now.is_some() && now != *seen
        };
        if !moved && (self.asking_reload || changed(&self.seen)) {
            self.check_outside_edits(window, cx);
            if self.asking_reload {
                return false;
            }
            if changed(&self.seen) {
                self.flash(
                    "Can't read the original file. Use Save As to keep your edits.".into(),
                    cx,
                );
                return false;
            }
        }
        let old = self.editor.read(cx).text().to_string();
        let text = document::stamp_version(
            &document::fill_properties(
                &old,
                &document::name(path),
                &document::default_author(),
                &document::today(),
            ),
            env!("CARGO_PKG_VERSION"),
        );
        let result = if moved {
            document::save_as(self.sidecar_md(), self.base_dir.as_deref(), path, &text)
        } else {
            crate::atomicfile::write(path, text.as_bytes())
        };
        let ok = match result {
            Ok(()) => {
                if text != old {
                    self.loading = true;
                    replace_changed(&self.editor, &old, &text, cx);
                }
                self.path = Some(path.to_path_buf());
                self.base_dir = path.parent().map(Path::to_path_buf);
                self.name = document::name(path);
                self.dirty = false;
                self.note_files();
                window.set_window_title(&self.name);
                if moved {
                    self.synced = None;
                    self.design_saved_as(window, cx);
                    self.sync_references(cx);
                    self.refresh_settings(cx);
                    crate::recent::remember(path, cx);
                    let base = self.base_dir.clone();
                    self.edit(cx, |e, _| e.set_base_dir(base));
                    self.typeset(window, cx);
                }
                true
            }
            Err(e) => {
                self.toast(format!("Couldn't save: {e}"), Tone::Error, Vec::new(), cx);
                false
            }
        };
        cx.notify();
        ok
    }

    /// Backs up the saved document at `md` in the background, if it changed since its last backup;
    /// a failure is a toast, a new backup shows in the Versions list.
    fn backup_later(&self, md: PathBuf, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel();
        // Detached on its own, so closing the window doesn't cut a backup short.
        cx.background_executor()
            .spawn(async move {
                tx.send(crate::backup::backup(&md, chrono::Local::now()))
                    .ok()
            })
            .detach();
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            this.update(cx, |this, cx| match result {
                Err(e) => this.toast(format!("Backup: {e}"), Tone::Error, Vec::new(), cx),
                Ok(true) if this.show_versions || this.tab == Tab::Versions => {
                    this.refresh_history(cx)
                }
                Ok(_) => {}
            })
            .ok();
        })
        .detach();
    }

    /// Where Save As and exports start: beside the document's package (or file).
    fn dir_for_prompts(&self) -> PathBuf {
        self.path
            .as_deref()
            .and_then(document::save_dir)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents")))
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_as(Format::Pdf, window, cx);
    }

    /// Asks where (an untitled document offers its title as the name), then exports; a name
    /// without the format's extension gets it, asking before replacing a file (old exportTarget).
    fn export_as(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.export_open = false;
        let name = self.suggested_name(cx);
        let rx = cx.prompt_for_new_path(
            &self.dir_for_prompts(),
            Some(&format!("{name}.{}", format.ext())),
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let (path, added) = with_ext(path, format.ext());
            if added && path.exists() {
                let Ok(rx) = this.update_in(cx, |_, window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &format!(
                            "“{}” already exists. Do you want to replace it?",
                            file_name(&path)
                        ),
                        None,
                        &["Replace", "Cancel"],
                        cx,
                    )
                }) else {
                    return;
                };
                if rx.await.ok() != Some(0) {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.write_exports(vec![(format, path)], true, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Web page: written straight to `peanOUT/Name.html` (beside the document; untitled: asks).
    fn export_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(out) = self.peanout(cx) else {
            self.export_as(Format::Html, window, cx);
            return;
        };
        self.export_open = false;
        self.write_exports(
            vec![(Format::Html, out.join(format!("{}.html", self.name)))],
            true,
            cx,
        );
    }

    /// The document's peanOUT folder beside its package (or file), made if need be; `None` while
    /// untitled.
    fn peanout(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let out = peanout_dir(self.path.as_deref()?);
        match std::fs::create_dir_all(&out) {
            Ok(()) => Some(out),
            Err(e) => {
                self.flash(format!("Couldn't make {}: {e}", out.display()), cx);
                None
            }
        }
    }

    /// Writes each (format, path) in the background, then says so with Show in Finder / Open.
    fn write_exports(
        &mut self,
        jobs: Vec<(Format, PathBuf)>,
        offer_open: bool,
        cx: &mut Context<Self>,
    ) {
        let engine = self.preview.read(cx).engine();
        let req = self.request(cx);
        let sync_path = self.path.clone().filter(|_| !offer_open);
        self.exports_pending += 1;
        self.flash("Exporting…".into(), cx);
        cx.spawn(async move |this, cx| {
            let paths: Vec<PathBuf> = jobs.iter().map(|(_, p)| p.clone()).collect();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut engine = engine.lock().unwrap();
                    jobs.iter()
                        .try_for_each(|(f, p)| match f {
                            Format::Pdf => engine.export_pdf(&req, p),
                            Format::Docx => engine.export_docx(&req, p),
                            Format::Html => engine.export_html(&req, p),
                        })
                        .map(|()| req.markdown)
                })
                .await;
            this.update(cx, |this, cx| {
                this.exports_pending -= 1;
                this.toasts.retain(|t| &*t.text != "Exporting…");
                let text = match result {
                    Ok(text) => text,
                    Err(e) => {
                        return this.toast(
                            format!("Export failed: {e}"),
                            Tone::Error,
                            Vec::new(),
                            cx,
                        );
                    }
                };
                if sync_path.is_some() && sync_path == this.path {
                    this.synced = Some(text);
                }
                let names: Vec<String> = paths.iter().map(|p| file_name(p)).collect();
                let Some(last) = paths.last().cloned() else {
                    return;
                };
                let shown = paths[0].clone();
                let mut actions = vec![toast_action("Show in Finder", move |_, _, cx| {
                    cx.reveal_path(&shown)
                })];
                if offer_open {
                    let web = last.extension().is_some_and(|e| e == "html");
                    actions.push(toast_action(
                        if web { "Open in Browser" } else { "Open" },
                        move |_, _, cx| cx.open_with_system(&last),
                    ));
                }
                let verb = if offer_open { "Exported" } else { "Synced" };
                this.toast(
                    format!("{verb} {}", names.join(" and ")),
                    Tone::Success,
                    actions,
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// Auto formats and saves, then writes the PDF and Word copies to the peanOUT folder beside
    /// the document.
    fn sync_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.format_then(
            |this, _, window, cx| match this.path.clone() {
                None => this.prompt_save(AfterSave::Sync, window, cx),
                Some(path) => {
                    if this.write_to(&path, window, cx) {
                        this.sync_saved(cx);
                    }
                }
            },
            window,
            cx,
        );
    }

    fn sync_saved(&mut self, cx: &mut Context<Self>) {
        let Some(out) = self.peanout(cx) else { return };
        let jobs = vec![
            (Format::Pdf, out.join(format!("{}.pdf", self.name))),
            (Format::Docx, out.join(format!("{}.docx", self.name))),
        ];
        self.write_exports(jobs, false, cx);
    }

    /// A toast over the bottom right: 4 s, or 8 s with buttons. The same message again replaces
    /// the one shown rather than stacking up.
    fn toast(
        &mut self,
        text: String,
        tone: Tone,
        actions: Vec<ToastAction>,
        cx: &mut Context<Self>,
    ) {
        self.toasts.retain(|t| !(t.text == text && t.tone == tone));
        self.toast_id += 1;
        let id = self.toast_id;
        let secs = if actions.is_empty() { 4 } else { 8 };
        self.toasts.push(Toast {
            id,
            text: text.into(),
            tone,
            actions,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(secs))
                .await;
            this.update(cx, |this, cx| this.dismiss_toast(id, cx)).ok();
        })
        .detach();
    }

    fn dismiss_toast(&mut self, id: usize, cx: &mut Context<Self>) {
        self.toasts.retain(|t| t.id != id);
        cx.notify();
    }

    fn render_toasts(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.toasts.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .right(px(16.))
                .bottom(px(40.))
                .flex()
                .flex_col()
                .items_end()
                .gap(px(8.))
                .font_family(UI_FONT)
                .text_size(px(13.))
                .children(self.toasts.iter().map(|toast| {
                    let id = toast.id;
                    div()
                        .id(("toast", id))
                        .occlude()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .max_w(px(460.))
                        .pl(px(14.))
                        .pr(px(10.))
                        .py(px(9.))
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(gpui::rgb(match toast.tone {
                            Tone::Error => 0x8f2f22,
                            Tone::Success => 0x4b3322,
                            Tone::Info => 0x2b2118,
                        }))
                        .text_color(gpui::rgb(0xfff8ee))
                        .child(div().flex_1().min_w_0().child(toast.text.clone()))
                        .children(toast.actions.iter().enumerate().map(|(i, (label, run))| {
                            let run = run.clone();
                            div()
                                .id(("toast-action", id * 8 + i))
                                .flex_none()
                                .px(px(10.))
                                .py(px(3.))
                                .rounded_full()
                                .bg(gpui::white().opacity(0.16))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .child(*label)
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    run(this, w, cx);
                                    this.dismiss_toast(id, cx);
                                }))
                        }))
                        .child(
                            div()
                                .id(("toast-x", id))
                                .flex_none()
                                .opacity(0.7)
                                .cursor_pointer()
                                .child(icon("x").size(px(13.)).text_color(gpui::rgb(0xfff8ee)))
                                .tooltip(tooltip("Dismiss"))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx)),
                                ),
                        )
                })),
        )
    }

    /// Show in Finder: the package (or Markdown file) selected in its folder.
    fn reveal(&self, cx: &mut Context<Self>) {
        if let Some(path) = &self.path {
            cx.reveal_path(document::shown_path(path));
        }
    }

    /// Show Package Contents: inside the package, `Name.md` selected.
    fn show_package_contents(&self, cx: &mut Context<Self>) {
        if let Some(path) = &self.path
            && document::in_package(path)
        {
            cx.reveal_path(path);
        }
    }

    /// Install/Uninstall ‘pw’ Command: `change` off the UI thread (it may wait on a password).
    fn pw_command(&mut self, change: fn() -> Result<String, String>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move { change() })
                .await;
            this.update(cx, |this, cx| match done {
                Ok(m) => this.toast(m, Tone::Success, Vec::new(), cx),
                Err(e) => this.toast(e, Tone::Error, Vec::new(), cx),
            })
            .ok();
        })
        .detach();
    }

    /// A short note as a toast.
    pub fn flash(&mut self, message: String, cx: &mut Context<Self>) {
        self.toast(message, Tone::Info, Vec::new(), cx);
    }

    /// Saves a document with a file, or asks about an untitled one's unsaved changes; true when
    /// the window may close now. A saved document gets a last backup.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.exports_pending != 0 {
            self.flash(
                "Export still in progress. Close again after it finishes.".into(),
                cx,
            );
            return false;
        }
        if let Some(path) = self.path.clone() {
            if self.dirty && !self.write_to(&path, window, cx) {
                return false;
            }
            if crate::settings::effective(Some(&path)).sync_on_quit == Some(true)
                && self.unsynced(cx)
            {
                // Written before the window goes, which would drop a background export.
                let engine = self.preview.read(cx).engine();
                let req = self.request(cx);
                let out = peanout_dir(&path);
                let name = self.name.clone();
                let done = std::fs::create_dir_all(&out)
                    .map_err(|e| e.to_string())
                    .and_then(|()| {
                        let mut engine = engine.lock().unwrap();
                        engine.export_pdf(&req, &out.join(format!("{name}.pdf")))?;
                        engine.export_docx(&req, &out.join(format!("{name}.docx")))
                    });
                if let Err(e) = done {
                    eprintln!("pw: can't sync {}: {e}", path.display());
                }
            }
            // The last window can quit the process before a detached backup runs.
            if let Err(e) = crate::backup::backup(&path, chrono::Local::now()) {
                eprintln!("pw: can't back up {}: {e}", path.display());
            }
            return true;
        }
        if !self.dirty {
            return true;
        }
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to “{}”?", self.name),
            Some("Your changes will be lost if you don't save them."),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.await.ok();
            this.update_in(cx, |this, window, cx| match answer {
                Some(0) if this.path.is_some() => {
                    this.save(window, cx);
                    if !this.dirty {
                        window.remove_window();
                    }
                }
                Some(0) => this.prompt_save(AfterSave::Close, window, cx),
                Some(1) => {
                    this.dirty = false;
                    window.remove_window();
                }
                _ => {}
            })
            .ok();
        })
        .detach();
        false
    }

    /// Quitting asks every untitled document with changes first (old shouldQuit), so a Cancel
    /// closes nothing: Save (through the save panel) or Don't Save resolve true, Cancel false.
    pub fn ask_before_quit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<bool> {
        if self.path.is_some() || !self.dirty {
            return gpui::Task::ready(true);
        }
        window.activate_window();
        let rx = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to “{}”?", self.name),
            Some("Your changes will be lost if you don't save them."),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| match rx.await.ok() {
            Some(1) => this
                .update(cx, |this, _| {
                    this.dirty = false;
                    true
                })
                .unwrap_or(false),
            Some(0) => {
                let Ok(rx) = this.update(cx, |this, cx| {
                    let name = this.suggested_name(cx);
                    cx.prompt_for_new_path(&this.dir_for_prompts(), Some(&name))
                }) else {
                    return false;
                };
                let Ok(Ok(Some(chosen))) = rx.await else {
                    return false;
                };
                this.update_in(cx, |this, window, cx| {
                    this.save_into_package(&chosen, AfterSave::Stay, window, cx);
                    this.path.is_some() && !this.dirty
                })
                .unwrap_or(false)
            }
            _ => false,
        })
    }

    // ── Find ────────────────────────────────────────────────────────────

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goto = None;
        // Like CodeMirror: a one-line selection becomes the query.
        let editor = self.editor.read(cx);
        let sel = editor.selection();
        let seed = editor
            .text()
            .get(sel.start.min(sel.end)..sel.start.max(sel.end))
            .filter(|s| !s.is_empty() && !s.contains('\n'))
            .map(str::to_string);
        if self.find.is_none() {
            let field = cx.new(|cx| TextField::new("Find", cx));
            let replace = cx.new(|cx| TextField::new("Replace", cx));
            let find_sub = cx.subscribe_in(
                &field,
                window,
                |this, _, e: &TextFieldEvent, window, cx| match e {
                    TextFieldEvent::Changed => this.refresh_find(true, cx),
                    TextFieldEvent::Submit { shift } => {
                        this.find_step(if *shift { -1 } else { 1 }, cx)
                    }
                    TextFieldEvent::Down => this.find_step(1, cx),
                    TextFieldEvent::Up => this.find_step(-1, cx),
                    TextFieldEvent::Cancel => this.close_find(window, cx),
                },
            );
            let replace_sub = cx.subscribe_in(
                &replace,
                window,
                |this, _, e: &TextFieldEvent, window, cx| match e {
                    TextFieldEvent::Submit { .. } => this.replace_next(cx),
                    TextFieldEvent::Cancel => this.close_find(window, cx),
                    _ => {}
                },
            );
            self.find = Some(FindBar {
                field,
                replace,
                case: false,
                regexp: false,
                word: false,
                matches: Vec::new(),
                current: 0,
                _subs: [find_sub, replace_sub],
            });
        }
        let field = self.find.as_ref().unwrap().field.clone();
        if let Some(seed) = seed {
            field.update(cx, |f, cx| f.set_text(&seed, cx));
            self.refresh_find(true, cx);
        }
        field.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.editor
            .update(cx, |e, cx| e.set_search_highlights(Vec::new(), cx));
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// The query as a regex (None: empty or an invalid regexp).
    fn find_query(&self, cx: &App) -> Option<regex::Regex> {
        let f = self.find.as_ref()?;
        query_regex(f.field.read(cx).text(), f.case, f.regexp)
    }

    fn refresh_find(&mut self, jump: bool, cx: &mut Context<Self>) {
        let re = self.find_query(cx);
        let Some(find) = &mut self.find else { return };
        let matches = re.map_or(Vec::new(), |re| {
            find_matches(self.editor.read(cx).text(), &re, find.word)
        });
        find.matches = matches.clone();
        find.current = find.current.min(find.matches.len().saturating_sub(1));
        self.editor
            .update(cx, |e, cx| e.set_search_highlights(matches, cx));
        if jump {
            // The first match at or after the cursor, as CodeMirror searches from it.
            let from = self.editor.read(cx).selection();
            let from = from.start.min(from.end);
            let find = self.find.as_mut().unwrap();
            find.current = find
                .matches
                .iter()
                .position(|m| m.start >= from)
                .unwrap_or(0);
            self.find_step(0, cx);
        }
        cx.notify();
    }

    fn find_step(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        if find.matches.is_empty() {
            return;
        }
        let n = find.matches.len() as isize;
        find.current = ((find.current as isize + step).rem_euclid(n)) as usize;
        let range = find.matches[find.current].clone();
        self.editor.update(cx, |e, cx| e.select_range(range, cx));
        cx.notify();
    }

    fn toggle_find_option(&mut self, f: fn(&mut FindBar) -> &mut bool, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            let o = f(find);
            *o = !*o;
            self.refresh_find(true, cx);
        }
    }

    /// The replacement for the match at `m` (regexp: `$1`, `$&` expand).
    fn replacement(&self, re: &regex::Regex, hay: &str, m: &Range<usize>, cx: &App) -> String {
        let find = self.find.as_ref().unwrap();
        let with = find.replace.read(cx).text();
        if !find.regexp {
            return unquote(with);
        }
        let mut out = String::new();
        if let Some(caps) = re.captures_at(hay, m.start) {
            caps.expand(&with.replace("$&", "${0}"), &mut out);
        }
        out
    }

    /// Replaces the current match (selecting it first, so Focus on Section follows), then
    /// selects the next one.
    fn replace_next(&mut self, cx: &mut Context<Self>) {
        let Some(re) = self.find_query(cx) else {
            return;
        };
        let Some(m) = self
            .find
            .as_ref()
            .and_then(|f| f.matches.get(f.current).cloned())
        else {
            return;
        };
        let with = self.replacement(&re, self.editor.read(cx).text(), &m, cx);
        self.editor.update(cx, |e, cx| {
            e.select_range(m.clone(), cx);
            e.replace_range(m, &with, cx);
        });
        self.refresh_find(false, cx);
        self.find_step(0, cx);
    }

    /// Replaces every match as one undo step.
    fn replace_all(&mut self, cx: &mut Context<Self>) {
        let Some(re) = self.find_query(cx) else {
            return;
        };
        let matches = self.find.as_ref().map_or(Vec::new(), |f| f.matches.clone());
        let (Some(first), Some(last)) = (matches.first(), matches.last()) else {
            return;
        };
        let span = first.start..last.end;
        let hay = self.editor.read(cx).text();
        let mut out = String::new();
        let mut at = span.start;
        for m in &matches {
            out.push_str(&hay[at..m.start]);
            out.push_str(&self.replacement(&re, hay, m, cx));
            at = m.end;
        }
        self.editor
            .update(cx, |e, cx| e.replace_range(span, &out, cx));
        self.refresh_find(false, cx);
    }

    fn open_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.editor
            .update(cx, |e, cx| e.set_search_highlights(Vec::new(), cx));
        let field = cx.new(|cx| TextField::new("Go to line", cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, field, e: &TextFieldEvent, window, cx| match e {
                TextFieldEvent::Submit { .. } => {
                    let input = field.read(cx).text().to_string();
                    let editor = this.editor.read(cx);
                    let lines = editor.text().split('\n').count();
                    let target = parse_goto(&input, editor.cursor_line(), lines);
                    if let Some((line, col)) = target {
                        this.goto = None;
                        this.goto_line(line, window, cx);
                        if col > 0 {
                            let text = this.editor.read(cx).text();
                            let start = line_start(text, line);
                            let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
                            let at = text[start..end]
                                .char_indices()
                                .nth(col)
                                .map_or(end, |(i, _)| start + i);
                            this.editor.update(cx, |e, cx| e.select_range(at..at, cx));
                        }
                        cx.notify();
                    }
                }
                TextFieldEvent::Cancel => {
                    this.goto = None;
                    this.editor.focus_handle(cx).focus(window, cx);
                    cx.notify();
                }
                _ => {}
            },
        );
        field.focus_handle(cx).focus(window, cx);
        self.goto = Some(GotoBar { field, _sub: sub });
        cx.notify();
    }

    // ── Command palette ─────────────────────────────────────────────────

    /// ⇧⌘P: opens the palette, or closes it when pressed again.
    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.as_ref().is_some_and(|p| !p.goto) {
            self.close_palette(window, cx);
            return;
        }
        self.open_palette_with(false, window, cx);
    }

    fn open_palette_with(&mut self, goto: bool, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = if goto {
            "Go to a heading"
        } else {
            "Search commands and headings"
        };
        let field = cx.new(|cx| TextField::new(placeholder, cx));
        let sub = cx.subscribe_in(&field, window, |this, _, e: &TextFieldEvent, window, cx| {
            let matches = this.palette_matches(cx);
            let n = matches.len();
            let Some(p) = &mut this.palette else { return };
            match e {
                TextFieldEvent::Changed => p.selected = 0,
                TextFieldEvent::Down if n > 0 => p.selected = (p.selected + 1) % n,
                TextFieldEvent::Up if n > 0 => p.selected = (p.selected + n - 1) % n,
                TextFieldEvent::Submit { .. } => {
                    let entry = matches.get(p.selected).copied();
                    // A command that wouldn't do anything now leaves the palette open.
                    if entry.is_some_and(|e| !this.entry_enabled(e, cx)) {
                        return;
                    }
                    this.close_palette(window, cx);
                    if let Some(entry) = entry {
                        this.run_entry(entry, window, cx);
                    }
                }
                TextFieldEvent::Cancel => this.close_palette(window, cx),
                _ => {}
            }
            cx.notify();
        });
        field.focus_handle(cx).focus(window, cx);
        self.palette = Some(Palette {
            field,
            selected: 0,
            goto,
            _sub: sub,
        });
        cx.notify();
    }

    fn run_entry(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        match entry {
            Entry::Cmd(i) => (COMMANDS[i].2)(self, window, cx),
            Entry::Goto(i) => {
                if let Some(line) = self
                    .preview
                    .read(cx)
                    .outline
                    .get(i)
                    .map(|h| h.line.saturating_sub(1) as usize)
                {
                    self.goto_line(line, window, cx);
                }
            }
            Entry::Template(i) => {
                if let Some(id) = self.templates.get(i).map(|t| t.id.clone()) {
                    self.set_template(&id, cx);
                }
            }
        }
    }

    /// A palette row's label and shortcut.
    fn entry_label(&self, entry: Entry, cx: &App) -> (SharedString, &'static str) {
        match entry {
            Entry::Cmd(i) => (COMMANDS[i].0.into(), COMMANDS[i].1),
            Entry::Goto(i) => (
                format!(
                    "Goto: {}",
                    self.preview
                        .read(cx)
                        .outline
                        .get(i)
                        .map_or("", |h| h.title.as_str())
                )
                .into(),
                "",
            ),
            Entry::Template(i) => (format!("Template: {}", self.templates[i].name).into(), ""),
        }
    }

    /// Whether a command would do anything now (the palette dims those that wouldn't).
    fn entry_enabled(&self, entry: Entry, cx: &App) -> bool {
        let Entry::Cmd(i) = entry else { return true };
        let saved = self.path.is_some();
        let e = self.editor.read(cx);
        let headings = !self.preview.read(cx).outline.is_empty();
        let appearance = |mode: &str| {
            let now = match crate::settings::global().appearance.as_deref() {
                Some("light") => "light",
                Some("dark") => "dark",
                _ => "system",
            };
            now != mode
        };
        match COMMANDS[i].0 {
            "Show in Finder" | "Show Versions" | "New Version" => saved,
            "Show Package Contents" => self.path.as_deref().is_some_and(document::in_package),
            "Sync Files" => self.unsynced(cx),
            "Focus Outline" | "Fold Outline Level" | "Unfold Outline Level" | "Go to Heading…" => {
                headings
            }
            "Appearance: Light" => appearance("light"),
            "Appearance: Dark" => appearance("dark"),
            "Appearance: Follow System" => appearance("system"),
            "Undo" => e.can_undo(),
            "Redo" => e.can_redo(),
            "Save" => self.dirty || !saved,
            "Find Next" | "Find Previous" => self.find.is_some(),
            "Focus on Section" => headings,
            "Save as Template…" => self.design.custom().is_some(),
            _ => true,
        }
    }

    /// Puts the cursor at the start of 0-based `line` and shows it in both panes.
    fn goto_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let offset = line_start(self.editor.read(cx).text(), line);
        self.editor.update(cx, |e, cx| {
            if e.section_focused() {
                e.focus_section(Some(line), cx);
            }
            e.select_range(offset..offset, cx);
            e.flash_line(line, cx);
            e.scroll_to_line(line as f32, cx);
        });
        self.preview
            .update(cx, |p, cx| p.scroll_to_line(line as f32, cx));
        self.editor.focus_handle(cx).focus(window, cx);
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn palette_matches(&self, cx: &App) -> Vec<Entry> {
        let Some(p) = &self.palette else {
            return Vec::new();
        };
        let query = p.field.read(cx).text();
        // Only the top-level headings, like the old palette's Goto commands.
        let outline = &self.preview.read(cx).outline;
        let top = outline.iter().map(|h| h.level).min().unwrap_or(0);
        let headings = (0..outline.len())
            .filter(|&i| outline[i].level == top)
            .map(Entry::Goto);
        let all: Vec<Entry> = if p.goto {
            headings.collect()
        } else {
            (0..COMMANDS.len())
                .map(Entry::Cmd)
                .chain((0..self.templates.len()).map(Entry::Template))
                .chain(headings)
                .collect()
        };
        let mut ranked: Vec<(u8, Entry)> = all
            .into_iter()
            .filter_map(|e| {
                let label = self.entry_label(e, cx).0;
                let group = match e {
                    Entry::Cmd(i) => command_group(COMMANDS[i].0),
                    Entry::Template(_) => "Template",
                    Entry::Goto(_) => "",
                };
                palette_rank(group, &label, query).map(|r| (r, e))
            })
            .collect();
        // Stable: equal ranks keep the list's order.
        ranked.sort_by_key(|&(r, _)| r);
        ranked.into_iter().map(|(_, e)| e).collect()
    }

    fn run(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        cmd(self, window, cx);
    }

    // ── Rendering ───────────────────────────────────────────────────────

    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let dirty = self.dirty;
        let icon_button = |id: &'static str, name: &str, tip: &str| {
            button(id, name)
                .h(px(26.))
                .w(px(28.))
                .tooltip(tooltip(tip.to_string()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let can_undo = self.editor.read(cx).can_undo();
        let can_redo = self.editor.read(cx).can_redo();
        let can_save = dirty || self.path.is_none();
        let can_sync = self.unsynced(cx);
        let in_package = self.path.as_deref().is_some_and(document::in_package);
        div()
            .id("titlebar")
            .flex()
            .flex_none()
            .items_center()
            .h(px(44.))
            .pl(px(84.))
            .pr(px(12.))
            .bg(t.bg)
            .font_family(UI_FONT)
            .relative()
            .child(extras::grain())
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        icon_button("save", "save", if dirty { "Save unsaved changes (⌘S)" } else { "Save (⌘S)" })
                            .when(dirty, |d| {
                                d.bg(t.active).child(
                                    div().absolute().top(px(3.)).right(px(4.)).size(px(6.)).rounded_full().bg(t.accent),
                                )
                            })
                            .when(!can_save, |d| d.opacity(0.4))
                            .relative()
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if can_save {
                                    this.user_save(w, cx)
                                }
                            })),
                    )
                    .child(
                        icon_button("undo", "undo-2", "Undo (⌘Z)")
                            .when(!can_undo, |d| d.opacity(0.4))
                            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |e, cx| e.undo(cx)))),
                    )
                    .child(
                        icon_button("redo", "redo-2", "Redo (⇧⌘Z)")
                            .when(!can_redo, |d| d.opacity(0.4))
                            .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |e, cx| e.redo(cx)))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(14.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.roast)
                    .child(crate::mascot::animated_logo())
                    .child(self.name.clone())
                    .when(dirty, |d| {
                        d.child(div().font_weight(gpui::FontWeight::MEDIUM).text_color(t.accent_ink).child("— Edited"))
                    })
                    .when(!dirty && self.autosaved, |d| {
                        d.child(div().font_weight(gpui::FontWeight::MEDIUM).text_color(t.accent_ink).child("— Auto-saved"))
                    })
                    .when(!dirty && !self.autosaved && self.path.is_some(), |d| {
                        d.child(div().font_weight(gpui::FontWeight::MEDIUM).text_color(t.muted).child("— Saved"))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .justify_end()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .gap(px(2.))
                            .child(self.commands_button(cx))
                            .child(
                                icon_button("reveal", "folder", "Show in Finder: the folder holding this document")
                                    .when(self.path.is_none(), |d| d.opacity(0.4))
                                    .on_click(cx.listener(|this, _, _, cx| this.reveal(cx))),
                            )
                            .child(
                                icon_button("contents", "folder-open", "Show Package Contents: the files inside this document's package")
                                    .when(!in_package, |d| d.opacity(0.4))
                                    .on_click(cx.listener(|this, _, _, cx| this.show_package_contents(cx))),
                            )
                            .child(
                                icon_button("title-settings", "sliders-horizontal", "Settings (⌘,)")
                                    .on_click(cx.listener(|this, _, w, cx| this.open_settings(w, cx))),
                            ),
                    )
                    .child(
                        pill("sync", "refresh-cw", if self.width < 1000. { "" } else { "Sync files" }, false)
                            .tooltip(tooltip(if can_sync {
                                "Sync Files: save, then write PDF and Word copies to the peanOUT folder (⇧⌘Y)"
                            } else {
                                "Sync Files: the PDF and Word copies are up to date"
                            }))
                            .when(!can_sync, |d| d.opacity(0.4))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if can_sync {
                                    this.sync_files(w, cx)
                                }
                            })),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                pill("export", "file-down", if self.width < 1000. { "" } else { "Export" }, true)
                                    .child(icon("chevron-down").size(px(13.)).text_color(gpui::white()))
                                    .tooltip(tooltip("Export: PDF, Word or web page"))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_open = !this.export_open;
                                        cx.notify();
                                    })),
                            )
                            .when(self.export_open, |d| {
                                d.child(
                                    gpui::deferred(
                                        menu()
                                            .absolute()
                                            .right_0()
                                            .top(px(34.))
                                            .w(px(250.))
                                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                                this.export_open = false;
                                                cx.notify();
                                            }))
                                            .child(
                                                menu_item("export-pdf", "file-down", "PDF", "Exactly as previewed · ⌘E")
                                                    .on_click(cx.listener(|this, _, w, cx| this.export_pdf(w, cx))),
                                            )
                                            .child(
                                                menu_item("export-docx", "file-text", "Word", "Editable, with Word styles · ⇧⌘E")
                                                    .on_click(cx.listener(|this, _, w, cx| this.export_as(Format::Docx, w, cx))),
                                            )
                                            .child(
                                                menu_item("export-html", "file-code", "Web page", "One .html file, into peanOUT · ⌥⌘E")
                                                    .on_click(cx.listener(|this, _, w, cx| this.export_web(w, cx))),
                                            ),
                                    )
                                    .with_priority(1),
                                )
                            }),
                    ),
            )
    }

    fn render_ribbon(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        // Tabs that don't fit go under More: each is about its label plus padding wide.
        let room = self.tab_room() - 90.;
        let mut used = 0.;
        let fits = TABS
            .iter()
            .take_while(|(_, label)| {
                used += label.len() as f32 * 8. + 38.;
                used <= room
            })
            .count();
        let (shown, more) = TABS.split_at(fits.max(1));
        let more_on = more.iter().any(|&(tab, _)| tab == self.tab) && !self.collapsed;
        let more_tab = (!more.is_empty()).then(|| {
            div()
                .relative()
                .child(
                    div()
                        .id("more-tabs")
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .h(px(27.))
                        .px(px(12.))
                        .mb(px(-1.))
                        .rounded_t(px(8.))
                        .text_size(px(13.5))
                        .text_color(if more_on { t.roast } else { t.quote })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.tab_back))
                        .child(if more_on {
                            TABS.iter()
                                .find(|(tab, _)| *tab == self.tab)
                                .map_or("More", |(_, l)| l)
                        } else {
                            "More"
                        })
                        .child(icon("chevron-down").size(px(12.)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_open = !this.more_open;
                            cx.notify();
                        })),
                )
                .when(self.more_open, |d| {
                    d.child(
                        gpui::deferred(
                            menu()
                                .absolute()
                                .top(px(30.))
                                .w(px(160.))
                                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                    this.more_open = false;
                                    cx.notify();
                                }))
                                .children(more.iter().map(|&(tab, label)| {
                                    div()
                                        .id(label)
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .hover(|d| d.bg(t.hover))
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.more_open = false;
                                            this.collapsed = false;
                                            this.tab = tab;
                                            history::on_tab(this, tab, cx);
                                            cx.notify();
                                        }))
                                })),
                        )
                        .with_priority(1),
                    )
                })
        });
        let tabs = div()
            .flex()
            .flex_none()
            .items_end()
            .gap(px(10.))
            .h(px(33.))
            .px(px(18.))
            .bg(t.bg)
            .border_b_1()
            .border_color(t.border_strong)
            .relative()
            .child(extras::grain())
            .children(shown.iter().map(|&(tab, label)| {
                let on = !self.collapsed && self.tab == tab;
                crate::ui::keyboard(div().id(label))
                    .flex()
                    .items_center()
                    .h(px(27.))
                    .px(px(14.))
                    .mb(px(-1.))
                    .rounded_t(px(8.))
                    .text_size(px(13.5))
                    .font_weight(if on || tab == Tab::File {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if tab == Tab::File {
                        t.accent
                    } else if on {
                        t.roast
                    } else {
                        t.quote
                    })
                    .cursor_pointer()
                    .relative()
                    .child(extras::folder_tab(on))
                    .when(!on, |d| d.hover(|s| s.text_color(t.ink)))
                    .child(label)
                    .tooltip(tooltip(format!(
                        "{label} tab: click again to collapse the ribbon; ⌃⇥ moves to the next tab"
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.collapsed = this.tab == tab && !this.collapsed;
                        this.tab = tab;
                        history::on_tab(this, tab, cx);
                        cx.notify();
                    }))
            }))
            .children(more_tab)
            .children(self.peanut_strip());
        div()
            .key_context("Ribbon")
            .on_action(|_: &crate::ui::FocusNext, w, cx| w.focus_next(cx))
            .on_action(|_: &crate::ui::FocusPrevious, w, cx| w.focus_prev(cx))
            .flex()
            .flex_col()
            .flex_none()
            .font_family(UI_FONT)
            .text_size(px(13.))
            .child(tabs)
            .when(!self.collapsed, |d| {
                d.child(
                    div()
                        .id("ribbon-panel")
                        .flex()
                        .items_stretch()
                        .h(px(92.))
                        .pt(px(6.))
                        .px(px(8.))
                        .bg(t.surface)
                        .border_b_1()
                        .border_color(t.border)
                        .overflow_x_scroll()
                        .child(match self.tab {
                            Tab::File => self.panel_file(cx).into_any_element(),
                            Tab::Home => self.panel_home(cx).into_any_element(),
                            Tab::Insert => self.panel_insert(cx).into_any_element(),
                            Tab::Figures => self.panel_figures(cx).into_any_element(),
                            Tab::Notes => self.panel_notes(cx).into_any_element(),
                            Tab::Design => self.panel_design(cx).into_any_element(),
                            Tab::View => self.panel_view(cx).into_any_element(),
                            Tab::Versions => self.panel_versions(cx).into_any_element(),
                            Tab::Cleanup => self.panel_cleanup(cx).into_any_element(),
                        }),
                )
            })
    }

    fn cmd_button(
        &self,
        id: &'static str,
        icon_name: &str,
        tip: &str,
        active: bool,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        ribbon_button(
            id,
            icon_name,
            tip,
            active,
            cx.listener(move |this, _, w, cx| this.run(cmd, w, cx)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn big(
        &self,
        id: &'static str,
        icon_name: &str,
        label: &str,
        tip: &str,
        active: bool,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        big_button(
            id,
            icon_name,
            label,
            tip,
            active,
            cx.listener(move |this, _, w, cx| this.run(cmd, w, cx)),
        )
    }

    fn panel_file(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let can_save = self.dirty || self.path.is_none();
        let can_sync = self.unsynced(cx);
        div()
            .flex()
            .child(group(
                "Document",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "new",
                        "file-plus",
                        "New",
                        "New document (⌘N)",
                        false,
                        |_, _, cx| crate::new_document(cx),
                        cx,
                    ))
                    .child(self.big(
                        "open",
                        "folder-open",
                        "Open",
                        "Open a document (⌘O)",
                        false,
                        |_, _, cx| crate::open_prompt(cx),
                        cx,
                    ))
                    .child(
                        big_button(
                            "save-b",
                            "save",
                            "Save",
                            if self.dirty { "Save unsaved changes (⌘S)" } else { "Save (⌘S)" },
                            false,
                            cx.listener(move |w, _, win, cx| {
                                if can_save {
                                    w.user_save(win, cx)
                                }
                            }),
                        )
                        .when(self.dirty, |d| d.bg(t.active).border_color(t.shell.opacity(0.7)))
                        .disabled(!can_save),
                    )
                    .child(self.big(
                        "save-as",
                        "file-text",
                        "Save As",
                        "Save a copy under a new name (⇧⌘S)",
                        false,
                        |w, win, cx| w.save_as(win, cx),
                        cx,
                    )),
            ))
            .child(group(
                "Share",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "pdf",
                        "file-down",
                        "PDF",
                        "Export as PDF (⌘E)",
                        false,
                        |w, win, cx| w.export_pdf(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "word",
                        "file-text",
                        "Word",
                        "Export as Word (⇧⌘E)",
                        false,
                        |w, win, cx| w.export_as(Format::Docx, win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "web",
                        "globe",
                        "Web",
                        "Export as Web Page (⌥⌘E)",
                        false,
                        |w, win, cx| w.export_web(win, cx),
                        cx,
                    ))
                    .child(
                        big_button(
                            "sync-b",
                            "refresh-cw",
                            "Sync",
                            if can_sync {
                                "Sync Files: save, then write PDF and Word copies to the peanOUT folder (⇧⌘Y)"
                            } else {
                                "Sync Files: the PDF and Word copies are up to date (⇧⌘Y)"
                            },
                            false,
                            cx.listener(move |w, _, win, cx| {
                                if can_sync {
                                    w.sync_files(win, cx)
                                }
                            }),
                        )
                        .disabled(!can_sync),
                    )
                    .child(self.big(
                        "finder",
                        "folder",
                        "Finder",
                        "Show in Finder",
                        false,
                        |w, _, cx| w.reveal(cx),
                        cx,
                    )),
            ))
            .child(group("Recent", self.recent_columns(cx)))
            .child(group(
                "Help",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "welcome",
                        "sparkles",
                        "Welcome",
                        "Welcome: open the getting-started guide",
                        false,
                        |_, _, cx| crate::open_welcome(cx),
                        cx,
                    ))
                    .child(self.big(
                        "cheat-sheet",
                        "book-open",
                        "Cheat Sheet",
                        "Cheat Sheet: the Markdown syntax and keyboard shortcuts",
                        false,
                        |w, win, cx| w.show_help(Help::CheatSheet, win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "about",
                        "info",
                        "About",
                        "About: version and credits",
                        false,
                        |w, win, cx| w.show_help(Help::About, win, cx),
                        cx,
                    )),
            ))
    }

    /// File → Recent: the newest documents in columns of three, and Browse….
    fn recent_columns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let docs = crate::recent::shown();
        let mut cols = row().gap(px(8.)).items_start();
        for (c, chunk) in docs.chunks(3).enumerate() {
            cols = cols.child(stack().gap(px(1.)).children(chunk.iter().enumerate().map(
                |(r, (label, path))| {
                    let path = path.clone();
                    div()
                        .id(("ribbon-recent", c * 3 + r))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .w(px(150.))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.hover))
                        .child(icon("file-text").size(px(13.)).text_color(t.muted))
                        .child(div().truncate().child(label.clone()))
                        .tooltip(tooltip(path.display().to_string()))
                        .on_click(move |_, _, cx| crate::open_path(&path, cx))
                },
            )));
        }
        cols.child(self.big(
            "browse-recent",
            "file-clock",
            "Browse…",
            "Browse Recent Documents: all of them, with when they changed",
            false,
            |w, win, cx| w.open_browse_recent(win, cx),
            cx,
        ))
    }

    fn panel_home(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let style = self.editor.read(cx).block_style();
        let marks = self.editor.read(cx).active_marks();
        let font = stack()
            .child(
                row()
                    .child(self.cmd_button(
                        "b",
                        "bold",
                        "Bold (⌘B)",
                        marks.bold,
                        |w, _, cx| w.inline("**", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "i",
                        "italic",
                        "Italic (⌘I)",
                        marks.italic,
                        |w, _, cx| w.inline("*", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "s",
                        "strikethrough",
                        "Strikethrough (⇧⌘X)",
                        marks.strike,
                        |w, _, cx| w.inline("~~", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "h",
                        "highlighter",
                        "Highlight (⇧⌘H)",
                        marks.highlight,
                        |w, _, cx| w.inline("==", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "c",
                        "code",
                        "Code (⌘`)",
                        marks.code,
                        |w, _, cx| w.inline("`", cx),
                        cx,
                    )),
            )
            .child(
                row()
                    .child(self.cmd_button(
                        "l",
                        "link",
                        "Link: add or edit a link (⌘K)",
                        false,
                        |w, win, cx| w.open_link_dialog(win, cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "x",
                        "remove-formatting",
                        "Clear Formatting: remove bold, italic and other marks (⌘\\)",
                        false,
                        |w, _, cx| w.edit(cx, |e, cx| e.clear_formatting(cx)),
                        cx,
                    )),
            );
        let paragraph = stack()
            .child(
                row()
                    .child(self.cmd_button(
                        "ul",
                        "list",
                        "Bullets: start or end a bulleted list (⇧⌘8)",
                        style == BlockStyle::BulletList,
                        |w, _, cx| w.block(BlockStyle::BulletList, cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "ol",
                        "list-ordered",
                        "Numbering: start or end a numbered list (⇧⌘7)",
                        style == BlockStyle::NumberedList,
                        |w, _, cx| w.block(BlockStyle::NumberedList, cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "out",
                        "indent-decrease",
                        "Decrease indent (⇧⇥)",
                        false,
                        |w, _, cx| w.edit(cx, |e, cx| e.outdent(cx)),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "in",
                        "indent-increase",
                        "Increase indent (⇥)",
                        false,
                        |w, _, cx| w.edit(cx, |e, cx| e.indent(cx)),
                        cx,
                    )),
            )
            .child(
                row()
                    .child(self.cmd_button(
                        "q",
                        "text-quote",
                        "Quote: set the paragraph off as a quotation (⇧⌘9)",
                        style == BlockStyle::Quote,
                        |w, _, cx| w.block(BlockStyle::Quote, cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "cb",
                        "code-xml",
                        "Code block",
                        style == BlockStyle::CodeBlock,
                        |w, _, cx| w.block(BlockStyle::CodeBlock, cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "hr",
                        "minus",
                        "Divider: a horizontal rule",
                        false,
                        |w, _, cx| { w.insert_block("---", cx); },
                        cx,
                    ))
                    .child(self.cmd_button(
                        "indent-paragraphs",
                        "pilcrow",
                        "Indent Paragraphs: start each with an indented first line rather than a gap",
                        self.paragraphs_indented(cx).0,
                        |w, _, cx| w.toggle_indent(cx),
                        cx,
                    )),
            );
        let styles: [(BlockStyle, &str, f32, gpui::FontWeight, bool, &str); 6] = [
            (
                BlockStyle::Normal,
                "Normal",
                15.,
                gpui::FontWeight::NORMAL,
                false,
                "Normal text (⌥⌘0)",
            ),
            (
                BlockStyle::Heading(1),
                "Heading 1",
                18.,
                gpui::FontWeight::BOLD,
                false,
                "Heading 1 (⌥⌘1)",
            ),
            (
                BlockStyle::Heading(2),
                "Heading 2",
                16.5,
                gpui::FontWeight::BOLD,
                false,
                "Heading 2 (⌥⌘2)",
            ),
            (
                BlockStyle::Heading(3),
                "Heading 3",
                15.,
                gpui::FontWeight::SEMIBOLD,
                false,
                "Heading 3 (⌥⌘3)",
            ),
            (
                BlockStyle::Heading(4),
                "Heading 4",
                14.,
                gpui::FontWeight::SEMIBOLD,
                false,
                "Heading 4 (⌥⌘4)",
            ),
            (
                BlockStyle::Quote,
                "Quote",
                15.,
                gpui::FontWeight::NORMAL,
                true,
                "Quote: set the paragraph off as a quotation (⇧⌘9)",
            ),
        ];
        let gallery = row().gap(px(6.)).children(styles.into_iter().map(
            |(s, label, size, weight, italic, tip)| {
                let on = style == s;
                let heading = matches!(s, BlockStyle::Heading(_));
                div()
                    .id(label)
                    .flex()
                    .flex_col()
                    .justify_center()
                    .w(px(88.))
                    .h(px(62.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if on { t.accent } else { t.border })
                    .bg(t.field)
                    .cursor_pointer()
                    .hover(|d| d.border_color(t.shell))
                    .when(on, |d| d.shadow_sm())
                    .child(
                        div()
                            .font_family(WRITING_FONT)
                            .text_size(px(size))
                            .whitespace_nowrap()
                            .font_weight(weight)
                            .text_color(if heading {
                                t.roast
                            } else if italic {
                                t.quote
                            } else {
                                t.ink
                            })
                            .when(italic, |d| d.italic())
                            .child("AaBbCc"),
                    )
                    .child(div().text_size(px(11.)).text_color(t.muted).child(label))
                    .tooltip(tooltip(tip))
                    .on_click(cx.listener(move |this, _, _, cx| this.block(s, cx)))
            },
        ));
        div()
            .flex()
            .child(group("Font", font))
            .child(group("Paragraph", paragraph))
            .child(group("Styles", gallery))
            .child(group(
                "Editing",
                self.big(
                    "find",
                    "search",
                    "Find",
                    "Find in document (⌘F)",
                    self.find.is_some(),
                    |w, win, cx| w.open_find(win, cx),
                    cx,
                ),
            ))
            .child(group(
                "Document",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "home-properties",
                        "settings-2",
                        "Properties",
                        "Properties: title, author, date and other document details",
                        false,
                        |w, win, cx| w.open_properties(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "home-settings",
                        "sliders-horizontal",
                        "Settings",
                        "Settings: global and for this document, e.g. auto format, title case (⌘,)",
                        false,
                        |w, win, cx| w.open_settings(win, cx),
                        cx,
                    )),
            ))
    }

    fn panel_insert(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(group(
                "Figures & Tables",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "pic",
                        "image",
                        "Picture",
                        "Picture: insert one, or drag one in",
                        false,
                        |w, win, cx| w.choose_pictures(false, win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "grid",
                        "layout-grid",
                        "Picture Grid",
                        "Picture Grid: insert several pictures side by side, sharing one caption",
                        false,
                        |w, win, cx| w.choose_pictures(true, win, cx),
                        cx,
                    ))
                    .child(self.table_button("tbl", cx))
                    .child(self.big(
                        "paste-tbl",
                        "import",
                        "Paste Table",
                        "Paste Table: make a table from CSV or cells copied from Excel or Google Sheets",
                        false,
                        |w, win, cx| w.open_paste_table(win, cx),
                        cx,
                    )),
            ))
            .child(group(
                "Text",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "fn",
                        "footprints",
                        "Footnote",
                        "Footnote: add a note at the cursor (⌥⌘F)",
                        false,
                        |w, win, cx| w.open_footnote_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "lnk",
                        "link",
                        "Link",
                        "Link: add or edit a link (⌘K)",
                        false,
                        |w, win, cx| w.open_link_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "cite",
                        "quote",
                        "Citation",
                        "Citation: cite a source, or add one to the document's references",
                        false,
                        |w, win, cx| w.open_citation_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "xref",
                        "at-sign",
                        "Cross-reference",
                        "Cross-reference: refer to a figure, table or equation by its number",
                        false,
                        |w, win, cx| w.open_crossref_dialog(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "eq",
                        "sigma",
                        "Equation",
                        "Equation: insert one; selected text becomes inline math",
                        false,
                        |w, win, cx| w.new_equation(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "code-block",
                        "code-xml",
                        "Code",
                        "Code Block: start or end a block of code",
                        false,
                        |w, _, cx| w.block(BlockStyle::CodeBlock, cx),
                        cx,
                    ))
                    .child(self.big(
                        "div",
                        "separator-horizontal",
                        "Divider",
                        "Divider: a horizontal rule",
                        false,
                        |w, _, cx| { w.insert_block("---", cx); },
                        cx,
                    ))
                    .child(self.big(
                        "pb",
                        "file-down",
                        "Page Break",
                        "Page Break: start a new page here (⌘↩)",
                        false,
                        |w, _, cx| w.edit(cx, |e, cx| e.insert_page_break(cx)),
                        cx,
                    )),
            ))
            .child(group(
                "Blocks",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "toc",
                        "table-of-contents",
                        "Contents",
                        "Table of Contents: the headings, with page numbers",
                        false,
                        |w, win, cx| w.insert_item("toc", win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "callout",
                        "text-quote",
                        "Note",
                        "Note: a callout set off from the text (type / for Tip, Warning…)",
                        false,
                        |w, win, cx| w.insert_item("callout-note", win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "lorem",
                        "pilcrow",
                        "Lorem Ipsum",
                        "Lorem Ipsum: sample headings, text, footnotes, math, figures and tables",
                        false,
                        |w, win, cx| w.insert_item("lorem", win, cx),
                        cx,
                    )),
            ))
    }

    fn panel_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().child(group(
            "Show",
            row()
                .gap(px(4.))
                .child(self.big(
                    "md",
                    "file-code",
                    "Markdown",
                    "Markdown: show the Markdown marks everywhere (⌃⌘M)",
                    self.show_markdown,
                    |w, _, cx| w.toggle_markdown(cx),
                    cx,
                ))
                .child(self.big(
                    "outline",
                    "table-of-contents",
                    "Outline",
                    "Outline: the document's headings (⇧⌘B)",
                    self.show_outline,
                    |w, _, cx| w.toggle_outline(cx),
                    cx,
                ))
                .child(self.big(
                    "focus",
                    "focus",
                    "Focus",
                    "Focus on Section: show only the section you're in (⇧⌘F)",
                    self.editor.read(cx).section_focused(),
                    |w, _, cx| w.toggle_focus(cx),
                    cx,
                ))
                .child(self.big(
                    "versions",
                    "file-clock",
                    "Versions",
                    "Versions: named versions and backups of this document",
                    self.show_versions,
                    |w, win, cx| w.toggle_versions(win, cx),
                    cx,
                ))
                .child(self.big(
                    "preview",
                    "file-text",
                    "Preview",
                    "Preview: the typeset pages beside the text (⌘R)",
                    self.show_preview,
                    |w, _, cx| w.toggle_preview(cx),
                    cx,
                ))
                .child(self.big(
                    "panes",
                    "panel-left-close",
                    "Hide Panes",
                    "Hide all panes to write alone; again restores them (⌥⌘Y)",
                    self.hidden_panes.is_some(),
                    |w, _, cx| w.hide_all_panes(cx),
                    cx,
                )),
        ))
        .child(group(
            "Reset",
            self.big(
                "restore-view",
                "rotate-ccw",
                "Restore Defaults",
                "Restore Defaults: hide the Markdown, show the outline and preview at an even split, and hide the versions",
                false,
                |w, win, cx| w.restore_view(win, cx),
                cx,
            ),
        ))
    }

    fn render_start(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.start {
            return None;
        }
        let t = theme();
        let action = |id: &'static str, icon_name: &str, title: &str, detail: &str| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .pt(px(14.))
                .pb(px(12.))
                .px(px(8.))
                .rounded(px(12.))
                .border_1()
                .border_color(t.border)
                .cursor_pointer()
                .hover(|d| d.bg(t.hover))
                .child(icon(icon_name).size(px(22.)).text_color(t.accent))
                .child(
                    div()
                        .mt(px(4.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(t.roast)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.muted)
                        .child(detail.to_string()),
                )
        };
        let recent = crate::recent::shown();
        let all = crate::recent::load().len();
        let row = self.start_row.min(recent.len().saturating_sub(1));
        let paths: Vec<PathBuf> = recent.iter().map(|(_, p)| p.clone()).collect();
        let link = |id: &'static str, icon_name: &str, label: &str, url: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(5.))
                .text_color(t.accent)
                .cursor_pointer()
                .hover(|d| d.underline())
                .child(icon(icon_name).size(px(14.)).text_color(t.accent))
                .child(label.to_string())
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        Some(
            modal(
                "start",
                "Welcome to Peanut Writer",
                cx.listener(|this, _: &(), w, cx| this.close_start(w, cx)),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(
                                action(
                                    "start-new",
                                    "file-plus",
                                    "Create New",
                                    "Name it and choose where it goes",
                                )
                                .tooltip(tooltip(
                                    "Create New: name a document and choose where it goes (⌘↩)",
                                ))
                                .on_click(cx.listener(|this, _, w, cx| this.start_create(w, cx))),
                            )
                            .child(
                                action(
                                    "start-open",
                                    "folder-open",
                                    "Open…",
                                    "A document or a Markdown file",
                                )
                                .on_click(cx.listener(
                                    |this, _, w, cx| {
                                        this.close_start(w, cx);
                                        crate::open_prompt(cx);
                                    },
                                )),
                            )
                            .child(
                                action(
                                    "start-sample",
                                    "book-open",
                                    "Open Sample",
                                    "The welcome guide, to poke at",
                                )
                                .on_click(cx.listener(|this, _, w, cx| this.open_sample(w, cx))),
                            ),
                    )
                    .when(!recent.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .mb(px(6.))
                                        .text_size(px(12.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(t.quote)
                                        .child("OPEN RECENT"),
                                )
                                .children(recent.into_iter().enumerate().map(|(i, (_, path))| {
                                    let folder = document::shown_path(&path)
                                        .parent()
                                        .map_or(String::new(), home_relative);
                                    div()
                                        .id(("start-recent", i))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .px(px(10.))
                                        .py(px(6.))
                                        .rounded(px(8.))
                                        .cursor_pointer()
                                        .when(i == row, |d| d.bg(t.hover))
                                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                            if this.start_row != i {
                                                this.start_row = i;
                                                cx.notify();
                                            }
                                        }))
                                        .child(icon("file-text").size(px(15.)).text_color(t.muted))
                                        .child(
                                            div()
                                                .flex_none()
                                                .max_w(px(260.))
                                                .truncate()
                                                .child(document::name(&path)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(12.))
                                                .text_color(t.muted)
                                                .child(folder),
                                        )
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.close_start(w, cx);
                                            crate::open_path(&path, cx);
                                        }))
                                }))
                                .when(all > crate::recent::SHOWN, |d| {
                                    d.child(
                                        div()
                                            .id("start-browse")
                                            .ml(px(10.))
                                            .mt(px(4.))
                                            .text_color(t.accent)
                                            .cursor_pointer()
                                            .child(format!("Browse all {all}…"))
                                            .on_click(cx.listener(|this, _, w, cx| {
                                                this.open_browse_recent(w, cx)
                                            })),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .pt(px(12.))
                            .border_t_1()
                            .border_color(t.border)
                            .child(link(
                                "docs",
                                "book-open",
                                "Documentation",
                                "https://dustinmichels.github.io/peanut-writer/",
                            ))
                            .child(link(
                                "github",
                                "link",
                                "GitHub",
                                "https://github.com/dustinmichels/peanut-writer",
                            ))
                            .child(
                                link("gpui", "rust", "Made with Rust", help::GPUI).tooltip(
                                    tooltip("Built in Rust with GPUI, Zed's UI framework"),
                                ),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id("start-blank")
                                    .px(px(14.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(t.border_strong)
                                    .cursor_pointer()
                                    .hover(|d| d.bg(t.hover))
                                    .child("Blank Document")
                                    .tooltip(tooltip(
                                        "Blank Document: start writing right away (Esc)",
                                    ))
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.close_start(w, cx)),
                                    ),
                            ),
                    ),
            )
            // ↩ opens the recent document picked (like the original's focused row), else creates
            // a new one; ⌘↩ always creates one.
            .on_submit({
                let paths = paths.clone();
                cx.listener(move |this, _: &(), w, cx| match paths.get(row) {
                    Some(p) if !w.modifiers().platform => {
                        this.close_start(w, cx);
                        crate::open_path(p, cx);
                    }
                    _ => this.start_create(w, cx),
                })
            })
            .on_key_down(cx.listener(move |this, e: &gpui::KeyDownEvent, _, cx| {
                let n = paths.len();
                let by = match e.keystroke.key.as_str() {
                    "down" => 1,
                    "up" => n.saturating_sub(1),
                    _ => return,
                };
                if n > 0 {
                    this.start_row = (row + by) % n;
                    cx.notify();
                }
            })),
        )
    }

    /// Open Recent…: the last few documents (↑↓, ↩ opens one), and what else to open.
    fn render_open_recent(&self, d: &RecentDialog, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = theme();
        let n = d.rows.len();
        let selected = d.selected;
        let more = d.total > crate::recent::SHOWN;
        let total = d.total;
        let button = |id: &'static str, label: String, primary: bool| {
            div()
                .id(id)
                .px(px(14.))
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .cursor_pointer()
                .map(|e| {
                    if primary {
                        e.bg(t.accent)
                            .border_color(t.accent)
                            .text_color(gpui::white())
                    } else {
                        e.border_color(t.border_strong).hover(|e| e.bg(t.hover))
                    }
                })
                .child(label)
        };
        let other = |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            this.close_recent(w, cx);
            crate::open_prompt(cx);
        };
        let new_doc = |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            this.close_recent(w, cx);
            cx.dispatch_action(&crate::NewDocument);
        };
        modal(
            "open-recent",
            "Open Recent",
            cx.listener(|this, _: &(), w, cx| this.close_recent(w, cx)),
            div()
                .flex()
                .flex_col()
                .w(px(480.))
                .gap(px(8.))
                .when(n == 0, |e| {
                    e.child(
                        div().text_color(t.muted).child(
                            "No recent documents yet. Documents you open or save show up here.",
                        ),
                    )
                })
                .children(d.rows.iter().enumerate().map(|(i, r)| {
                    let open = r.path.clone();
                    let forget = r.path.clone();
                    div()
                        .id(("open-recent-row", i))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .when(i == selected, |e| e.bg(t.hover))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if let Some(d) = this.recent.as_mut().filter(|d| d.selected != i) {
                                d.selected = i;
                                cx.notify();
                            }
                        }))
                        .child(icon("file-text").size(px(18.)).text_color(t.muted))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(r.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(t.muted)
                                        .truncate()
                                        .child(r.folder.clone()),
                                ),
                        )
                        .child(ribbon_button(
                            ("open-recent-forget", i),
                            "x",
                            &format!("Remove: take {} off this list", r.name),
                            false,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                crate::recent::forget(&forget, cx);
                                if let Some(d) = &mut this.recent {
                                    d.rows.retain(|r| r.path != forget);
                                    d.selected = d.selected.min(d.rows.len().saturating_sub(1));
                                }
                                cx.notify();
                            }),
                        ))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.close_recent(w, cx);
                            crate::open_path(&open, cx);
                        }))
                }))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(8.))
                        .when(more, |e| {
                            e.child(
                                button(
                                    "open-recent-browse",
                                    format!("Browse All ({total})…"),
                                    false,
                                )
                                .tooltip(tooltip(
                                    "Browse Recent Documents: all of them, with when they changed",
                                ))
                                .on_click(
                                    cx.listener(|this, _, w, cx| this.open_browse_recent(w, cx)),
                                ),
                            )
                        })
                        .child(
                            button("open-recent-other", "Open Other…".into(), false)
                                .tooltip(tooltip("Open Other: choose a file"))
                                .on_click(cx.listener(move |this, _, w, cx| other(this, w, cx))),
                        )
                        .child(
                            button("open-recent-new", "New Document".into(), true)
                                .tooltip(tooltip("New Document (⌘↩)"))
                                .on_click(cx.listener(move |this, _, w, cx| new_doc(this, w, cx))),
                        ),
                ),
        )
        // ↩ opens the picked document; ⌘↩ is New Document.
        .on_submit(cx.listener(move |this, _: &(), w, cx| {
            if w.modifiers().platform || n == 0 {
                new_doc(this, w, cx)
            } else {
                this.open_recent_selected(w, cx)
            }
        }))
        .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, _, cx| {
            match e.keystroke.key.as_str() {
                "down" => this.recent_step(1, cx),
                "up" => this.recent_step(-1, cx),
                _ => {}
            }
        }))
        .into_any_element()
    }

    fn render_recent(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let t = theme();
        let d = self.recent.as_ref()?;
        if !d.browse {
            return Some(self.render_open_recent(d, cx));
        }
        let shown = self.recent_shown(cx);
        let count = format!("{} of {}", shown.len(), d.rows.len());
        let selected = d.selected;
        let header = |id: &'static str, label: &str, sort: RecentSort, w: Option<f32>| {
            let on = d.sort == sort;
            div()
                .id(id)
                .when_some(w, |e, w| e.w(px(w)).flex_none())
                .when(w.is_none(), |e| e.flex_1().min_w_0())
                .flex()
                .gap(px(3.))
                .cursor_pointer()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if on { t.roast } else { t.quote })
                .child(label.to_string())
                .when(on, |e| {
                    e.child(
                        icon(if d.descending {
                            "chevron-down"
                        } else {
                            "chevron-up"
                        })
                        .size(px(13.))
                        .text_color(t.roast),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(d) = &mut this.recent {
                        d.descending = if d.sort == sort {
                            !d.descending
                        } else {
                            sort != RecentSort::Name && sort != RecentSort::Folder
                        };
                        d.sort = sort;
                        d.selected = 0;
                    }
                    cx.notify();
                }))
        };
        let folder = d.folder.is_some();
        let title = d
            .folder
            .as_deref()
            .map_or("Browse Recent Documents".into(), |dir| {
                format!("Open from {}", home_relative(dir))
            });
        Some(
            modal(
                "recent",
                &title,
                cx.listener(|this, _: &(), w, cx| this.close_recent(w, cx)),
                div()
                    .flex()
                    .flex_col()
                    .w(px(720.))
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(10.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.field)
                            .child(icon("search").size(px(14.)).text_color(t.muted))
                            .child(div().flex_1().child(d.field.clone()))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(t.muted)
                                    .child(count),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .px(px(10.))
                            .text_size(px(12.))
                            .child(header("h-name", "Name", RecentSort::Name, Some(190.)))
                            .child(header(
                                "h-folder",
                                if folder { "File" } else { "Folder" },
                                RecentSort::Folder,
                                None,
                            ))
                            .child(header(
                                "h-mod",
                                "Last changed",
                                RecentSort::Modified,
                                Some(150.),
                            ))
                            .child(header("h-size", "Size", RecentSort::Size, Some(64.)))
                            .child(div().w(px(20.)).flex_none()),
                    )
                    .child(
                        div()
                            .id("recent-list")
                            .flex()
                            .flex_col()
                            .h(px(360.))
                            .overflow_y_scroll()
                            .track_scroll(&d.scroll)
                            .when(shown.is_empty(), |e| {
                                e.child(div().p(px(10.)).text_color(t.muted).child(if folder {
                                    "No documents here: type a name and press ↩ to create one"
                                } else {
                                    "No documents"
                                }))
                            })
                            .children(shown.into_iter().enumerate().map(|(at, i)| {
                                let r = &d.rows[i];
                                let open = r.path.clone();
                                let forget = r.path.clone();
                                let gone = r.modified.is_none();
                                div()
                                    .id(("recent-row", i))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .px(px(10.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .when(at == selected, |e| e.bg(t.hover))
                                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                        if let Some(d) =
                                            this.recent.as_mut().filter(|d| d.selected != at)
                                        {
                                            d.selected = at;
                                            cx.notify();
                                        }
                                    }))
                                    .when(gone, |e| e.opacity(0.5))
                                    .child(
                                        div()
                                            .w(px(190.))
                                            .flex_none()
                                            .truncate()
                                            .text_color(t.ink)
                                            .child(r.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(t.muted)
                                            .child(r.folder.clone()),
                                    )
                                    .child(
                                        div()
                                            .w(px(150.))
                                            .flex_none()
                                            .text_color(t.muted)
                                            .child(r.modified.map_or("Missing".into(), when)),
                                    )
                                    .child(
                                        div()
                                            .w(px(64.))
                                            .flex_none()
                                            .text_color(t.muted)
                                            .child(size_label(r.size)),
                                    )
                                    .when(!folder, |e| {
                                        e.child(
                                            ribbon_button(
                                                ("recent-forget", i),
                                                "x",
                                                "Remove from Recent Documents",
                                                false,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    crate::recent::forget(&forget, cx);
                                                    if let Some(d) = &mut this.recent {
                                                        d.rows.retain(|r| r.path != forget);
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .w(px(20.)),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.close_recent(w, cx);
                                        crate::open_path(&open, cx);
                                    }))
                            })),
                    )
                    .when(folder, |e| {
                        e.child(
                            div().flex().justify_end().pt(px(8.)).child(
                                div()
                                    .id("folder-new")
                                    .px(px(14.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .bg(t.accent)
                                    .border_color(t.accent)
                                    .text_color(gpui::white())
                                    .cursor_pointer()
                                    .child("New Document Here")
                                    .tooltip(tooltip(
                                        "New Document: named what's typed above, saved in this folder (⌘↩)",
                                    ))
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.create_in_folder(w, cx)),
                                    ),
                            ),
                        )
                    }),
            )
            .on_submit(cx.listener(|this, _: &(), w, cx| this.recent_submit(w, cx)))
            .into_any_element(),
        )
    }

    fn render_find(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let find = self.find.as_ref()?;
        let count = if find.field.read(cx).text().is_empty() {
            String::new()
        } else if find.matches.is_empty() {
            "No results".into()
        } else {
            format!("{} of {}", find.current + 1, find.matches.len())
        };
        let toggle = |id: &'static str,
                      label: &'static str,
                      tip: &str,
                      on: bool,
                      f: fn(&mut FindBar) -> &mut bool| {
            div()
                .id(id)
                .flex_none()
                .px(px(6.))
                .h(px(22.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(gpui::transparent_black())
                .text_size(px(11.5))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .when(on, |d| d.bg(t.active).border_color(t.shell.opacity(0.5)))
                .tooltip(tooltip(tip.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_find_option(f, cx)))
                .child(label)
        };
        let text_button =
            |id: &'static str, label: &'static str, on_click: fn(&mut Self, &mut Context<Self>)| {
                div()
                    .id(id)
                    .flex_none()
                    .px(px(8.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(t.border)
                    .text_size(px(12.))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover))
                    .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
                    .child(label)
            };
        let field = |f: &Entity<TextField>| {
            div()
                .flex_1()
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(t.field)
                .border_1()
                .border_color(t.border)
                .child(f.clone())
        };
        Some(
            div()
                .absolute()
                .top(px(12.))
                .right(px(16.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .w(px(440.))
                .p(px(8.))
                .rounded(px(10.))
                .bg(t.surface)
                .border_1()
                .border_color(t.border_strong)
                .shadow_lg()
                .font_family(UI_FONT)
                .text_size(px(13.))
                .text_color(t.ink)
                .child(
                    row()
                        .gap(px(6.))
                        .child(icon("search").size(px(14.)).text_color(t.muted))
                        .child(field(&find.field))
                        .child(div().text_size(px(11.5)).text_color(t.muted).child(count))
                        .child(ribbon_button(
                            "find-prev",
                            "chevron-up",
                            "Previous (⇧↩, ⇧⌘G)",
                            false,
                            cx.listener(|this, _, _, cx| this.find_step(-1, cx)),
                        ))
                        .child(ribbon_button(
                            "find-next",
                            "chevron-down",
                            "Next (↩, ⌘G)",
                            false,
                            cx.listener(|this, _, _, cx| this.find_step(1, cx)),
                        ))
                        .child(ribbon_button(
                            "find-close",
                            "x",
                            "Close (Esc)",
                            false,
                            cx.listener(|this, _, w, cx| this.close_find(w, cx)),
                        )),
                )
                .child(
                    row()
                        .gap(px(4.))
                        .pl(px(20.))
                        .child(toggle("find-case", "Aa", "Match case", find.case, |f| {
                            &mut f.case
                        }))
                        .child(toggle("find-regexp", ".*", "Regexp", find.regexp, |f| {
                            &mut f.regexp
                        }))
                        .child(toggle("find-word", "W", "By word", find.word, |f| {
                            &mut f.word
                        })),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .pl(px(20.))
                        .child(field(&find.replace))
                        .child(text_button("find-replace", "Replace", Self::replace_next))
                        .child(text_button(
                            "find-replace-all",
                            "Replace All",
                            Self::replace_all,
                        )),
                ),
        )
    }

    fn render_goto(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let goto = self.goto.as_ref()?;
        Some(
            div()
                .absolute()
                .top(px(12.))
                .right(px(16.))
                .flex()
                .items_center()
                .gap(px(6.))
                .w(px(260.))
                .h(px(36.))
                .px(px(10.))
                .rounded(px(10.))
                .bg(t.surface)
                .border_1()
                .border_color(t.border_strong)
                .shadow_lg()
                .font_family(UI_FONT)
                .text_size(px(13.))
                .text_color(t.ink)
                .child(div().text_color(t.muted).child("Go to line"))
                .child(div().flex_1().child(goto.field.clone()))
                .child(ribbon_button(
                    "goto-close",
                    "x",
                    "Close (Esc)",
                    false,
                    cx.listener(|this, _, w, cx| {
                        this.goto = None;
                        this.editor.focus_handle(cx).focus(w, cx);
                        cx.notify();
                    }),
                )),
        )
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let palette = self.palette.as_ref()?;
        let matches = self.palette_matches(cx);
        Some(
            div()
                .id("palette-overlay")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(90.))
                .bg(t.overlay)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, w, cx| this.close_palette(w, cx)),
                )
                .child(
                    div()
                        .id("palette")
                        .flex()
                        .flex_col()
                        .w(px(520.))
                        .max_h(px(440.))
                        .rounded(px(12.))
                        .bg(t.surface)
                        .border_1()
                        .border_color(t.border)
                        .shadow_lg()
                        .font_family(UI_FONT)
                        .text_size(px(14.))
                        .text_color(t.ink)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .px(px(14.))
                                .h(px(44.))
                                .border_b_1()
                                .border_color(t.border)
                                .child(icon("command").text_color(t.muted))
                                .child(palette.field.clone()),
                        )
                        .child(
                            div()
                                .id("palette-list")
                                .flex_1()
                                .overflow_y_scroll()
                                .p(px(6.))
                                .children(matches.into_iter().enumerate().map(
                                    |(row_ix, entry)| {
                                        let (label, keys) = self.entry_label(entry, cx);
                                        let enabled = self.entry_enabled(entry, cx);
                                        div()
                                            .id(("cmd", row_ix))
                                            .flex()
                                            .justify_between()
                                            .px(px(10.))
                                            .py(px(7.))
                                            .rounded(px(8.))
                                            .cursor_pointer()
                                            .when(!enabled, |d| d.opacity(0.45))
                                            .when(row_ix == palette.selected, |d| d.bg(t.active))
                                            .hover(|d| d.bg(t.hover))
                                            .child(label)
                                            .child(
                                                div()
                                                    .text_color(t.muted)
                                                    .text_size(px(12.))
                                                    .child(keys),
                                            )
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                if this.entry_enabled(entry, cx) {
                                                    this.close_palette(w, cx);
                                                    this.run_entry(entry, w, cx);
                                                }
                                            }))
                                    },
                                )),
                        ),
                ),
        )
    }

    fn render_status(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let section = self.picked_section_words(window, cx);
        let preview = self.preview.read(cx);
        let pages = preview.page_count();
        let template = self.template_name(cx);
        let state = if preview.rendering {
            "Typesetting…"
        } else if preview.error.is_some() {
            "Preview is out of date"
        } else {
            "Up to date"
        };
        let warnings = preview.warnings.len() + usize::from(preview.error.is_some());
        let notes: Vec<String> = preview
            .error
            .iter()
            .chain(preview.warnings.iter())
            .cloned()
            .collect();
        let popover = |content: gpui::AnyElement, cx: &Context<Self>| {
            gpui::deferred(
                div()
                    .id("status-popover")
                    .absolute()
                    .bottom(px(22.))
                    .left_0()
                    .w(px(380.))
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .text_color(t.ink)
                    .line_height(gpui::relative(1.6))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.status_popover = None;
                        cx.notify();
                    }))
                    .child(content),
            )
            .with_priority(1)
        };
        let format_error = self.format_error.clone().filter(|_| !self.formatting);
        let warn: gpui::Hsla = gpui::rgb(0xa46a10).into();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(18.))
            .h(px(26.))
            .px(px(12.))
            .bg(t.bg)
            .border_t_1()
            .border_color(t.border_strong)
            .font_family(UI_FONT)
            .text_size(px(11.5))
            .text_color(t.quote)
            .relative()
            .child(extras::grain())
            .child(format!(
                "{pages} {}",
                if pages == 1 { "page" } else { "pages" }
            ))
            .child({
                let e = self.editor.read(cx);
                let sel = e.selection();
                let (a, b) = (sel.start.min(sel.end), sel.start.max(sel.end));
                let unit = if self.words == 1 { "word" } else { "words" };
                let words = div().id("status-words");
                if a != b {
                    let picked = self.selected_words;
                    words.child(format!(
                        "{} of {} words",
                        thousands(picked),
                        thousands(self.words)
                    ))
                } else if let Some((title, n)) = section {
                    words
                        .child(format!(
                            "{} of {} words in section",
                            thousands(n),
                            thousands(self.words)
                        ))
                        .tooltip(tooltip(format!("Words in “{title}” and its subsections")))
                } else {
                    words.child(format!("{} {unit}", thousands(self.words)))
                }
            })
            .child(
                div()
                    .id("status-template")
                    .flex()
                    .gap(px(4.))
                    .cursor_pointer()
                    .child("Template:")
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.roast)
                            .child(template),
                    )
                    .tooltip(tooltip("See All Templates: choose a template"))
                    .on_click(cx.listener(|this, _, w, cx| this.open_templates_dialog(w, cx))),
            )
            .child(
                div()
                    .id("status-mode")
                    .flex()
                    .gap(px(4.))
                    .cursor_pointer()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.roast)
                            .child(if self.show_markdown {
                                "Markdown"
                            } else {
                                "Writer"
                            }),
                    )
                    .child("mode ⌃⌘M")
                    .tooltip(tooltip(if self.show_markdown {
                        "Switch to Writer mode (⌃⌘M)"
                    } else {
                        "Switch to Markdown mode (⌃⌘M)"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_markdown(cx))),
            )
            .when_some(self.rules.clone(), |d, rules| {
                // Just the gear until hovered, so the bar stays quiet.
                d.child(
                    div()
                        .id("heading-rules")
                        .group("heading-rules")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .child(icon("settings-2").size(px(12.)).text_color(t.quote))
                        .child(
                            div()
                                .max_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .group_hover("heading-rules", |s| s.max_w(px(320.)))
                                .child(rules),
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.open_settings(w, cx))),
                )
            })
            .when(self.auto_format, |d| {
                let failed = format_error.is_some();
                let open = self.status_popover == Some(StatusPopover::FormatError);
                d.child(
                    div()
                        .id("format-state")
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .when(failed, |d| {
                            d.text_color(warn)
                                .child(icon("triangle-alert").size(px(13.)).text_color(warn))
                        })
                        .child("Format on save")
                        .when(self.formatting, |d| {
                            d.child(
                                icon("loader-circle")
                                    .size(px(12.))
                                    .text_color(t.quote)
                                    .with_animation(
                                        "format-spin",
                                        gpui::Animation::new(Duration::from_millis(800)).repeat(),
                                        |s, delta| {
                                            s.with_transformation(gpui::Transformation::rotate(
                                                gpui::percentage(delta),
                                            ))
                                        },
                                    ),
                            )
                        })
                        .tooltip(tooltip(if self.formatting {
                            "Auto formatting…"
                        } else if failed {
                            "Auto format failed: show why"
                        } else {
                            "Auto format on save is on (Settings)"
                        }))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if !failed {
                                return this.open_settings(w, cx);
                            }
                            this.status_popover = (!open).then_some(StatusPopover::FormatError);
                            cx.notify();
                        }))
                        .when_some(format_error.filter(|_| open), |d, e| {
                            d.child(popover(
                                div().whitespace_normal().child(e).into_any_element(),
                                cx,
                            ))
                        }),
                )
            })
            .when(warnings > 0, |d| {
                let open = self.status_popover == Some(StatusPopover::Notes);
                d.child(
                    div()
                        .id("notes")
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_color(warn)
                        .child(icon("triangle-alert").size(px(13.)).text_color(warn))
                        .child(format!(
                            "{warnings} {}",
                            if warnings == 1 { "note" } else { "notes" }
                        ))
                        .tooltip(tooltip("Notes: show problems found while typesetting"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.status_popover = (!open).then_some(StatusPopover::Notes);
                            cx.notify();
                        }))
                        .when(open, |d| {
                            d.child(popover(
                                div()
                                    .children(notes.into_iter().map(|n| div().child(n)))
                                    .into_any_element(),
                                cx,
                            ))
                        }),
                )
            })
            .child(div().flex_1())
            .children(self.update_banner(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        peanut()
                            .w(px(10.))
                            .h(px(15.))
                            .when(preview.rendering, |d| d.opacity(0.5)),
                    )
                    .child(state),
            )
            .child(
                ribbon_button(
                    "status-outline",
                    "table-of-contents",
                    if self.show_outline {
                        "Hide Outline (⇧⌘B)"
                    } else {
                        "Show Outline (⇧⌘B)"
                    },
                    self.show_outline,
                    cx.listener(|this, _, _, cx| this.toggle_outline(cx)),
                )
                .h(px(20.)),
            )
            .child(
                ribbon_button(
                    "status-preview",
                    "panel-right-open",
                    if self.show_preview {
                        "Hide Preview (⌘R)"
                    } else {
                        "Show Preview (⌘R)"
                    },
                    self.show_preview,
                    cx.listener(|this, _, _, cx| this.toggle_preview(cx)),
                )
                .h(px(20.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        ribbon_button(
                            "zoom-out",
                            "minus",
                            "Zoom out (⌘-)",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.preview.update(cx, |p, cx| {
                                    p.zoom_by(1. / crate::preview::ZOOM_STEP, cx)
                                })
                            }),
                        )
                        .h(px(20.)),
                    )
                    .child(
                        div()
                            .id("zoom-fit")
                            .w(px(40.))
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .child(preview.zoom_label())
                            .tooltip(tooltip("Fit the page to the pane (⌘0)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.preview.update(cx, |p, cx| p.zoom_fit(cx))
                            })),
                    )
                    .child(
                        ribbon_button(
                            "zoom-in",
                            "plus",
                            "Zoom in (⌘=)",
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.preview
                                    .update(cx, |p, cx| p.zoom_by(crate::preview::ZOOM_STEP, cx))
                            }),
                        )
                        .h(px(20.)),
                    ),
            )
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let title = if self.dirty {
            format!("{} — Edited", self.name)
        } else {
            self.name.clone()
        };
        if title != self.shown_title {
            window.set_window_title(&title);
            self.shown_title = title;
        }
        self.width = f32::from(window.viewport_size().width);
        // Half a screen only fits the editor: the outline and preview hide (not remembered), and
        // what hid comes back on widening.
        match (self.width <= 960., self.narrow) {
            (true, None) => {
                self.narrow = Some((self.show_outline, self.show_preview));
                self.show_outline = false;
                self.show_preview = false;
            }
            (false, Some((outline, preview))) => {
                self.narrow = None;
                self.show_outline |= outline;
                self.show_preview |= preview;
            }
            _ => {}
        }
        let outline_w = if self.show_outline { 250. } else { RAIL_W }
            + if self.show_versions { 270. } else { 0. }
            + self.references_width();
        let main_w = self.width - outline_w;
        let editor_w = (main_w * self.split).max(280.);
        let sync = self.sync_scroll;
        let show_preview = self.show_preview || self.design.wants_preview();
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.ink)
            .font_family(UI_FONT)
            .on_action(cx.listener(|this, _: &Save, w, cx| this.user_save(w, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, w, cx| this.open_settings(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleVersions, w, cx| this.toggle_versions(w, cx)))
            .on_action(cx.listener(|this, _: &WordStats, w, cx| this.open_stats(w, cx)))
            .on_action(cx.listener(|this, _: &UnusedPictures, w, cx| {
                this.open_cleanup(crate::cleanup::CleanupTab::Pictures, w, cx)
            }))
            .on_action(cx.listener(|this, _: &UnusedSources, w, cx| {
                this.open_cleanup(crate::cleanup::CleanupTab::Sources, w, cx)
            }))
            .on_action(cx.listener(|this, _: &PeanutControllerOpen, w, cx| this.open_peanut_controller(w, cx)))
            .on_action(cx.listener(|this, _: &ChangeTemplate, w, cx| this.open_templates_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &CustomizeTemplate, w, cx| this.toggle_customize(w, cx)))
            .on_action(cx.listener(|this, _: &OpenTemplateStudio, w, cx| this.toggle_studio(w, cx)))
            .on_action(cx.listener(|this, _: &ManageTemplatesOpen, w, cx| {
                this.open_manage_templates(w, cx);
            }))
            .on_action(cx.listener(|this, _: &DocumentProperties, w, cx| this.open_properties(w, cx)))
            .on_action(cx.listener(|this, _: &TogglePreview, _, cx| this.toggle_preview(cx)))
            .on_action(cx.listener(|this, _: &HideAllPanes, _, cx| this.hide_all_panes(cx)))
            .on_action(cx.listener(|this, _: &ToggleLineNumbers, _, cx| this.toggle_line_numbers(cx)))
            .on_action(cx.listener(|this, _: &RestoreDefaultView, w, cx| this.restore_view(w, cx)))
            .on_action(cx.listener(|this, _: &AppearanceLight, w, cx| this.set_appearance("light", w, cx)))
            .on_action(cx.listener(|this, _: &AppearanceDark, w, cx| this.set_appearance("dark", w, cx)))
            .on_action(cx.listener(|this, _: &AppearanceSystem, w, cx| this.set_appearance("system", w, cx)))
            .on_action(cx.listener(|this, _: &StartScreen, _, cx| this.show_start(cx)))
            .on_action(cx.listener(|_, _: &Documentation, _, cx| cx.open_url(help::DOCS)))
            .on_action(cx.listener(|this, _: &GotoHeading, w, cx| this.open_palette_with(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowShortcuts, w, cx| {
                // Pressed again: closes.
                if matches!(this.help, Some((Help::Shortcuts { .. }, _))) {
                    this.help = None;
                    this.editor.focus_handle(cx).focus(w, cx);
                    cx.notify();
                } else {
                    this.show_help(Help::Shortcuts { navigation: false }, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &CheatSheet, w, cx| this.show_help(Help::CheatSheet, w, cx)))
            .on_action(cx.listener(|this, _: &About, w, cx| this.show_help(Help::About, w, cx)))
            .on_action(cx.listener(|_, _: &WelcomeGuide, _, cx| crate::open_welcome(cx)))
            .on_action(cx.listener(|this, _: &outline::FocusOutline, w, cx| this.focus_outline(w, cx)))
            .on_action(cx.listener(|this, a: &RunCommand, w, cx| {
                if let Some(c) = COMMANDS.iter().find(|c| c.0 == a.0) {
                    (c.2)(this, w, cx);
                }
            }))
            // Esc the editor had no use for focuses the outline (old EditorPane).
            .on_action(cx.listener(|this, _: &editor::Cancel, w, cx| this.focus_outline(w, cx)))
            .on_action(cx.listener(|this, _: &outline::FoldOutline, _, cx| this.fold_outline(-1, cx)))
            .on_action(cx.listener(|this, _: &outline::UnfoldOutline, _, cx| this.fold_outline(1, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, w, cx| this.save_as(w, cx)))
            .on_action(cx.listener(|this, _: &ExportPdf, w, cx| this.export_pdf(w, cx)))
            .on_action(cx.listener(|this, _: &ExportWord, w, cx| this.export_as(Format::Docx, w, cx)))
            .on_action(cx.listener(|this, _: &ExportWeb, w, cx| this.export_web(w, cx)))
            .on_action(cx.listener(|this, _: &SyncFiles, w, cx| this.sync_files(w, cx)))
            .on_action(cx.listener(|this, _: &RevealInFinder, _, cx| this.reveal(cx)))
            .on_action(cx.listener(|this, _: &ShowPackageContents, _, cx| {
                this.show_package_contents(cx)
            }))
            .on_action(cx.listener(|this, _: &Find, w, cx| this.open_find(w, cx)))
            .on_action(cx.listener(|this, _: &FindNext, w, cx| {
                if this.find.is_some() {
                    this.find_step(1, cx)
                } else {
                    this.open_find(w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, w, cx| {
                if this.find.is_some() {
                    this.find_step(-1, cx)
                } else {
                    this.open_find(w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &GoToLine, w, cx| this.open_goto(w, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, w, cx| this.open_palette(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleOutline, _, cx| this.toggle_outline(cx)))
            .on_action(cx.listener(|this, _: &ToggleMarkdown, _, cx| this.toggle_markdown(cx)))
            .on_action(cx.listener(|this, _: &ToggleFocus, _, cx| this.toggle_focus(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.preview.update(cx, |p, cx| p.zoom_by(crate::preview::ZOOM_STEP, cx))
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.preview.update(cx, |p, cx| p.zoom_by(1. / crate::preview::ZOOM_STEP, cx))
            }))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| {
                this.preview.update(cx, |p, cx| p.zoom_fit(cx))
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.edit(cx, |e, cx| e.undo(cx))))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.edit(cx, |e, cx| e.redo(cx))))
            .on_action(cx.listener(|this, _: &Bold, _, cx| this.inline("**", cx)))
            .on_action(cx.listener(|this, _: &Italic, _, cx| this.inline("*", cx)))
            .on_action(cx.listener(|this, _: &Strikethrough, _, cx| this.inline("~~", cx)))
            .on_action(cx.listener(|this, _: &Highlight, _, cx| this.inline("==", cx)))
            .on_action(cx.listener(|this, _: &Code, _, cx| this.inline("`", cx)))
            .on_action(cx.listener(|this, _: &Link, w, cx| this.open_link_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &ClearFormatting, _, cx| {
                this.edit(cx, |e, cx| e.clear_formatting(cx))
            }))
            .on_action(
                cx.listener(|this, _: &NormalText, _, cx| this.block(BlockStyle::Normal, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Heading1, _, cx| this.block(BlockStyle::Heading(1), cx)),
            )
            .on_action(
                cx.listener(|this, _: &Heading2, _, cx| this.block(BlockStyle::Heading(2), cx)),
            )
            .on_action(
                cx.listener(|this, _: &Heading3, _, cx| this.block(BlockStyle::Heading(3), cx)),
            )
            .on_action(cx.listener(|this, _: &Quote, _, cx| this.block(BlockStyle::Quote, cx)))
            .on_action(
                cx.listener(|this, _: &BulletList, _, cx| this.block(BlockStyle::BulletList, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NumberedList, _, cx| {
                    this.block(BlockStyle::NumberedList, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &CodeBlock, _, cx| this.block(BlockStyle::CodeBlock, cx)),
            )
            .on_action(cx.listener(|this, _: &Divider, _, cx| { this.insert_block("---", cx); }))
            .on_action(cx.listener(|this, _: &InsertPicture, w, cx| this.open_picture_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &InsertPictureGrid, w, cx| this.choose_pictures(true, w, cx)))
            .on_action(cx.listener(|this, _: &InsertTable, w, cx| this.new_table(3, 3, w, cx)))
            .on_action(cx.listener(|this, _: &PasteTable, w, cx| this.open_paste_table(w, cx)))
            .on_action(cx.listener(|this, _: &InsertEquation, w, cx| this.new_equation(w, cx)))
            .on_action(cx.listener(|this, _: &InsertCrossRef, w, cx| this.open_crossref_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &InsertFootnote, w, cx| this.open_footnote_dialog(w, cx)))
            .on_action(cx.listener(|this, _: &Indent, _, cx| this.edit(cx, |e, cx| e.indent(cx))))
            .on_action(cx.listener(|this, _: &Outdent, _, cx| this.edit(cx, |e, cx| e.outdent(cx))))
            .on_action(cx.listener(|this, _: &CloseWindow, w, cx| {
                if this.should_close(w, cx) {
                    w.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.cycle_tab(1, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousTab, _, cx| this.cycle_tab(TABS.len() - 1, cx)),
            )
            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                if this.dragging_split && e.dragging() {
                    let x = f32::from(e.position.x) - outline_w;
                    this.split = (x / main_w).clamp(SPLIT_MIN, SPLIT_MAX);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if std::mem::take(&mut this.dragging_split) {
                        this.remember("split", Some(this.split), cx);
                    }
                    cx.notify();
                }),
            )
            .child(self.render_title_bar(cx))
            .child(self.render_ribbon(cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_outline, |d| d.child(self.render_outline(window, cx)))
                    .when(!self.show_outline, |d| {
                        d.child(pane_rail("Outline", true, cx.listener(|this, _, _, cx| this.toggle_outline(cx))))
                    })
                    .when(self.show_versions, |d| d.child(self.render_versions(cx)))
                    .children(self.render_references())
                    .child(
                        div()
                            .relative()
                            .when(show_preview, |d| d.flex_none().w(px(editor_w)))
                            .when(!show_preview, |d| d.flex_1())
                            .h_full()
                            .bg(t.surface)
                            .child(self.editor.clone())
                            .when(self.show_markdown, |d| {
                                d.child(
                                    div()
                                        .id("exit-markdown")
                                        .absolute()
                                        .top(px(10.))
                                        .right(px(20.))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .px(px(10.))
                                        .py(px(5.))
                                        .rounded_full()
                                        .bg(t.danger)
                                        .text_color(gpui::white())
                                        .text_size(px(12.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .shadow_sm()
                                        .cursor_pointer()
                                        .child(icon("x").size(px(13.)).text_color(gpui::white()))
                                        .child("Exit Markdown mode")
                                        .tooltip(tooltip("Hide Markdown (⌃⌘M)"))
                                        .on_click(cx.listener(|this, _, _, cx| this.toggle_markdown(cx))),
                                )
                            })
                            .children(self.render_find(cx))
                            .children(self.render_goto(cx))
                            .children(self.render_customize()),
                    )
                    .when(show_preview, |d| {
                        d.child(
                            div()
                                .id("splitter")
                                .flex_none()
                                .w(px(7.))
                                .h_full()
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(t.surface)
                                .border_l_1()
                                .border_r_1()
                                .border_color(t.border)
                                .cursor_col_resize()
                                .child(
                                    div()
                                        .w(px(2.))
                                        .h(px(32.))
                                        .rounded_full()
                                        .bg(t.border_strong),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, e: &gpui::MouseDownEvent, _, cx| {
                                        if e.click_count == 2 {
                                            this.split = 0.5;
                                            this.remember("split", None::<f32>, cx);
                                        } else {
                                            this.dragging_split = true;
                                        }
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .h_full()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .justify_between()
                                        .h(px(32.))
                                        .px(px(12.))
                                        .bg(t.surface)
                                        .border_b_1()
                                        .border_color(t.border)
                                        .child(
                                            div()
                                                .text_size(px(13.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(t.accent)
                                                .child("Preview"),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.))
                                                .child(
                                                    ribbon_button(
                                                        "scroll-link",
                                                        "link",
                                                        if sync {
                                                            "Scroll sync is on: click to scroll the panes separately"
                                                        } else {
                                                            "Scroll sync is off: click to link the panes again"
                                                        },
                                                        sync,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.sync_scroll = !this.sync_scroll;
                                                            if this.sync_scroll {
                                                                let line = this.editor.read(cx).top_line();
                                                                this.preview
                                                                    .update(cx, |p, cx| p.scroll_to_line(line, cx));
                                                            }
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .when(!sync, |d| d.opacity(0.6)),
                                                )
                                                // Customizing needs the preview, so it can't be hidden then.
                                                .when(!self.design.wants_preview(), |d| {
                                                    d.child(ribbon_button(
                                                        "hide-preview",
                                                        "panel-right-close",
                                                        "Hide Preview (⌘R)",
                                                        false,
                                                        cx.listener(|this, _, _, cx| this.toggle_preview(cx)),
                                                    ))
                                                }),
                                        ),
                                )
                                .child(div().flex_1().min_h_0().child(self.preview.clone())),
                        )
                    })
                    .when(!show_preview, |d| {
                        d.child(pane_rail("Preview", false, cx.listener(|this, _, _, cx| this.toggle_preview(cx))))
                    })
                    .children(self.render_studio()),
            )
            .child(self.render_status(window, cx))
            .children(self.render_palette(cx))
            .children(self.render_start(cx))
            .children(self.render_recent(cx))
            .children(self.settings.as_ref().map(|(d, _)| d.clone()))
            .children(self.stats.as_ref().map(|(d, _)| d.clone()))
            .children(self.render_help(cx))
            .children(self.modal.as_ref().map(|(v, _)| v.clone()))
            .children(self.render_toasts(cx))
    }
}

/// A hidden side pane's thin strip: the button to show it again, with its name down it.
const RAIL_W: f32 = 26.;

fn pane_rail(
    label: &'static str,
    left: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let t = theme();
    div()
        .id(label)
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .w(px(RAIL_W))
        .h_full()
        .py(px(8.))
        .bg(t.panel)
        .when(left, |d| d.border_r_1())
        .when(!left, |d| d.border_l_1())
        .border_color(t.border)
        .text_color(t.quote)
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|d| d.bg(t.hover).text_color(t.roast))
        .child(
            icon(if left {
                "panel-left-open"
            } else {
                "panel-right-open"
            })
            .size(px(14.)),
        )
        // No vertical writing in gpui: the name's letters, one under another.
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .line_height(px(13.))
                .children(label.chars().map(|c| div().child(c.to_string()))),
        )
        .tooltip(tooltip(format!("Show {label}")))
        .on_click(on_click)
}

impl Workspace {
    /// Shows `view` as the window's dialog (replacing any other); `sub` is its event subscription.
    fn set_modal(
        &mut self,
        view: impl Into<gpui::AnyView>,
        sub: Subscription,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some((view.into(), sub));
        cx.notify();
    }

    /// Closes the dialog and gives the editor the keyboard back.
    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Shows one of `crate::dialogs` (it emits [`DialogEvent`]s) and focuses it.
    fn show_dialog<V>(&mut self, view: Entity<V>, window: &mut Window, cx: &mut Context<Self>)
    where
        V: Render + gpui::EventEmitter<crate::dialogs::DialogEvent>,
    {
        let sub = cx.subscribe_in(&view, window, Self::on_dialog_event);
        // Keys go to the dialog (they focus their fields themselves), not the editor behind it.
        if self.editor.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        self.set_modal(view, sub, cx);
    }

    fn on_dialog_event<V: 'static>(
        &mut self,
        dialog: &Entity<V>,
        event: &crate::dialogs::DialogEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::dialogs::DialogEvent;
        match event {
            DialogEvent::Apply {
                range,
                text,
                cursor,
            } => {
                let (range, text, cursor) = (range.clone(), text.clone(), *cursor);
                self.edit(cx, |e, cx| {
                    e.replace_range(range, &text, cx);
                    if let Some(c) = cursor {
                        e.select_range(c..c, cx);
                    }
                });
            }
            DialogEvent::Insert { text, cursor } => {
                let at = self.insert_block(text, cx);
                if let Some(c) = cursor {
                    let c = at + c;
                    self.edit(cx, |e, cx| e.select_range(c..c, cx));
                }
            }
            DialogEvent::GoTo(at) => {
                let at = *at;
                self.edit(cx, |e, cx| e.select_range(at..at, cx));
            }
            DialogEvent::NewFootnote => self.open_footnote_dialog(window, cx),
            DialogEvent::NewCitation => self.open_citation_dialog(window, cx),
            DialogEvent::EditCitation => {
                let at = self.editor.read(cx).selection().start;
                self.edit_citation(at..at, window, cx)
            }
            DialogEvent::EditNote(label) => self.open_note_dialog(label.clone(), window, cx),
            DialogEvent::EditTable(table) => self.open_table_dialog(table.clone(), window, cx),
            // A dialog that opened another (Footnote… in a caption) closes after: keep the new one.
            DialogEvent::Close => {
                if self
                    .modal
                    .as_ref()
                    .is_some_and(|(v, _)| v.entity_id() == dialog.entity_id())
                {
                    self.close_modal(window, cx)
                }
            }
        }
    }

    fn cycle_tab(&mut self, step: usize, cx: &mut Context<Self>) {
        let i = TABS.iter().position(|&(t, _)| t == self.tab).unwrap_or(0);
        self.tab = TABS[(i + step) % TABS.len()].0;
        self.collapsed = false;
        history::on_tab(self, self.tab, cx);
        cx.notify();
    }
}

fn pill(
    id: &'static str,
    icon_name: &str,
    label: &str,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(30.))
        .px(px(14.))
        .rounded_full()
        .border_1()
        .text_size(px(14.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .when(primary, |d| {
            d.bg(t.accent)
                .border_color(t.accent_ink)
                .text_color(gpui::white())
                .hover(|s| s.bg(t.accent_ink))
                .child(icon(icon_name).size(px(15.)).text_color(gpui::white()))
        })
        .when(!primary, |d| {
            d.bg(t.surface)
                .border_color(t.border_strong)
                .text_color(t.ink)
                .hover(|s| s.bg(t.cream))
                .child(icon(icon_name).size(px(15.)).text_color(t.ink))
        })
        .child(label.to_string())
}

fn menu() -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id("menu")
        .p(px(6.))
        .rounded(px(12.))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .shadow_lg()
        .occlude()
}

fn menu_item(
    id: &'static str,
    icon_name: &str,
    title: &str,
    detail: &str,
) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .child(icon(icon_name))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(t.ink)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(t.muted)
                        .child(detail.to_string()),
                ),
        )
}

/// The find query as a regex: CodeMirror's literal mode unquotes `\n`, `\t`, `\r`, `\\`;
/// case-insensitive matching is Unicode-aware.
fn query_regex(needle: &str, case: bool, regexp: bool) -> Option<regex::Regex> {
    if needle.is_empty() {
        return None;
    }
    let pattern = if regexp {
        needle.to_string()
    } else {
        regex::escape(&unquote(needle))
    };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!case)
        .multi_line(true)
        .build()
        .ok()
}

/// Non-empty matches of `re`; `word` keeps those that start and end at word boundaries.
fn find_matches(hay: &str, re: &regex::Regex, word: bool) -> Vec<Range<usize>> {
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    re.find_iter(hay)
        .map(|m| m.range())
        .filter(|m| !m.is_empty())
        .filter(|m| {
            !word || {
                let (before, first) = (
                    hay[..m.start].chars().next_back(),
                    hay[m.clone()].chars().next(),
                );
                let (last, after) = (
                    hay[m.clone()].chars().next_back(),
                    hay[m.end..].chars().next(),
                );
                !(is_word(before) && is_word(first)) && !(is_word(last) && is_word(after))
            }
        })
        .collect()
}

/// CodeMirror's unquoting of a literal query or replacement.
fn unquote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// CodeMirror's Go to Line input: `line[:col]`, `+n`/`-n` (relative), or `n%`. Returns a
/// 0-based line (clamped) and column; `current` is the 0-based cursor line.
fn parse_goto(input: &str, current: usize, lines: usize) -> Option<(usize, usize)> {
    let input = input.trim();
    let (line, col) = match input.split_once(':') {
        Some((l, c)) => (l, c.trim().parse::<usize>().ok()?.saturating_sub(1)),
        None => (input, 0),
    };
    let line = line.trim();
    let target = if let Some(p) = line.strip_suffix('%') {
        let p: f64 = p.trim().parse().ok()?;
        (p / 100. * lines as f64).round() as isize
    } else if let Some(n) = line.strip_prefix('+') {
        current as isize + 1 + n.parse::<isize>().ok()?
    } else if let Some(n) = line.strip_prefix('-') {
        current as isize + 1 - n.parse::<isize>().ok()?
    } else {
        line.parse().ok()?
    };
    Some(((target.clamp(1, lines.max(1) as isize) - 1) as usize, col))
}

/// Byte offset where 0-based `line` starts (the end, past the last line).
fn line_start(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line - 1)
        .map_or(text.len(), |(i, _)| i + 1)
}

/// The status bar's note of how saving formats headings, when it does.
fn heading_rules(set: &crate::settings::Settings) -> Option<String> {
    if !set.auto_format() {
        return None;
    }
    let case = match set.heading_case.as_deref() {
        Some("title") => Some("Title Case"),
        Some("sentence") => Some("Sentence case"),
        _ => None,
    };
    match (case, set.top_level_h2 == Some(true)) {
        (None, false) => None,
        (Some(c), false) => Some(format!("Headings: {c}")),
        (None, true) => Some("Headings: ## top level".into()),
        (Some(c), true) => Some(format!("Headings: {c}, ## top level")),
    }
}

/// Light or dark, as the Appearance setting says (System: the window's).
fn apply_appearance(window: &mut Window, cx: &mut App) {
    let dark = match crate::settings::global().appearance.as_deref() {
        Some("dark") => true,
        Some("light") => false,
        _ => matches!(
            window.appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        ),
    };
    if dark != theme::is_dark() {
        theme::set_dark(dark);
        cx.refresh_windows();
    }
}

/// `dir` with `~` for the home folder.
fn home_relative(dir: &Path) -> String {
    let s = dir.display().to_string();
    match std::env::var("HOME")
        .ok()
        .and_then(|h| s.strip_prefix(&h).map(str::to_string))
    {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => s,
    }
}

/// `when` of a time in Unix milliseconds.
fn when_ms(ms: i64) -> String {
    when(SystemTime::UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64))
}

/// "Mar 4, 2026, 3:07 PM".
fn when(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%b %-d, %Y, %-I:%M %p")
        .to_string()
}

fn size_label(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or(String::new(), |s| s.to_string_lossy().into_owned())
}

/// What runs once Auto format is done (or straight away with it off).
type AfterFormat =
    fn(&mut Workspace, &crate::settings::Settings, &mut Window, &mut Context<Workspace>);

/// A new untitled document's `Untitled.md`, in a temporary folder of its own (made here).
fn scratch_md() -> Option<PathBuf> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir()
        .join("peanut-writer-untitled")
        .join(format!("{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("Untitled.md"))
}

/// The peanOUT folder beside the document's package (or Markdown file), as the old app put it.
fn peanout_dir(md: &Path) -> PathBuf {
    document::shown_path(md).with_file_name("peanOUT")
}

/// `path` ending in `.ext` (case aside), appending it when missing: (path, appended).
fn with_ext(path: PathBuf, ext: &str) -> (PathBuf, bool) {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return (path, false);
    }
    let mut s = path.into_os_string();
    s.push(".");
    s.push(ext);
    (PathBuf::from(s), true)
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The words (runs of letters and digits) of `s`, lowercased.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether every word of `query` begins a word of `group` and `label` (old commands.ts
/// matches(): "ex wo" finds Export as Word…), and how well: 0 the label starts with the query,
/// 1 the label alone matches, 2 only with the group. A query of only punctuation matches
/// nothing; a blank one, everything.
fn palette_rank(group: &str, label: &str, query: &str) -> Option<u8> {
    let qs = words(query);
    if qs.is_empty() {
        return query.trim().is_empty().then_some(1);
    }
    let all = |ws: &[String]| {
        qs.iter()
            .all(|q| ws.iter().any(|w| w.starts_with(q.as_str())))
    };
    let label_words = words(label);
    if all(&label_words) {
        let starts = label_words[0].starts_with(qs[0].as_str());
        return Some(if starts { 0 } else { 1 });
    }
    all(&words(&format!("{group} {label}"))).then_some(2)
}

/// The palette group of a command (the old app's), which typing also finds it by.
fn command_group(label: &str) -> &'static str {
    match label {
        "Check for Updates…" => "App",
        "Peanut Controller" => "Peanut",
        "Unused Pictures…" | "Unused Sources…" => "Cleanup",
        "Find" | "Undo" | "Redo" | "Find Next" | "Find Previous" => "Edit",
        "Select Line"
        | "Move to Start of Block"
        | "Move to End of Block"
        | "Move to Previous Heading"
        | "Move to Next Heading"
        | "Delete Line"
        | "Move Line Up"
        | "Move Line Down"
        | "Copy Line Up"
        | "Copy Line Down" => "Selection",
        "Increase All Heading Levels"
        | "Decrease All Heading Levels"
        | "Bold"
        | "Italic"
        | "Strikethrough"
        | "Highlight"
        | "Code"
        | "Clear Formatting"
        | "Normal Text"
        | "Heading 1"
        | "Heading 2"
        | "Heading 3"
        | "Heading 4"
        | "Quote"
        | "Bulleted List"
        | "Numbered List"
        | "Increase Indent"
        | "Decrease Indent"
        | "Indent Paragraphs" => "Format",
        "Link…"
        | "Code Block"
        | "Paste Table…"
        | "Footnote…"
        | "Citation…"
        | "All Sources"
        | "Citation Style…"
        | "Sync Zotero"
        | "Update Sources from Zotero"
        | "Set Up Zotero…" => "Insert",
        "Change Template…"
        | "Customize Template"
        | "Template Studio"
        | "Save as Template…"
        | "Manage Templates…"
        | "Import Template…"
        | "Open Templates Folder" => "Design",
        "Keyboard Shortcuts"
        | "Markdown Cheat Sheet"
        | "Welcome Guide"
        | "Start Screen (New, Open, Recent)"
        | "Documentation"
        | "About Peanut Writer" => "Help",
        l if l.starts_with("Insert ") => "Insert",
        l if l.starts_with("Show ") && !matches!(l, "Show in Finder" | "Show Package Contents") => {
            "View"
        }
        "All Footnotes"
        | "Focus on Section"
        | "Hide All Panes"
        | "Toggle Line Numbers"
        | "Restore Default View"
        | "Go to Heading…"
        | "Focus Outline"
        | "Fold Outline Level"
        | "Unfold Outline Level"
        | "Word Stats"
        | "Zoom In"
        | "Zoom Out"
        | "Zoom to Fit" => "View",
        l if l.starts_with("Appearance") => "View",
        _ => "File",
    }
}

/// Edits the editor from `old` to `new` by replacing only the changed middle, so it's one undo
/// step. The selection stays on the same text.
fn replace_changed(editor: &Entity<Editor>, old: &str, new: &str, cx: &mut App) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((i, _), _)| i);
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let range = prefix..old.len() - suffix;
    let insert = new[prefix..new.len() - suffix].to_string();
    let map = |p: usize| {
        if p < range.start || (p == range.start && !range.is_empty()) {
            p
        } else if p >= range.end {
            p - range.len() + insert.len()
        } else {
            range.start + insert.len()
        }
    };
    editor.update(cx, |e, cx| {
        let sel = e.selection();
        // Not insert_text: it won't type into the front matter's card, which this may change.
        e.replace_range(range.clone(), &insert, cx);
        e.select_range(map(sel.start)..map(sel.end), cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_word_prefixes_of_group_and_label() {
        // Old commands.test.ts: "ex wo" finds Export as Word…; a group name finds its commands.
        assert_eq!(palette_rank("File", "Export as Word…", "ex wo"), Some(0));
        assert_eq!(palette_rank("File", "Export as Word…", "word"), Some(1));
        assert_eq!(palette_rank("Design", "Template Studio", "design"), Some(2));
        assert_eq!(palette_rank("Template", "Academic", "acad"), Some(0));
        // Letters in order aren't enough: each word must start a word.
        assert_eq!(palette_rank("File", "Export as Word…", "xprt"), None);
        assert_eq!(palette_rank("", "Goto: Intro", "goto"), Some(0));
        assert_eq!(palette_rank("File", "Save", ""), Some(1));
        assert_eq!(palette_rank("File", "Save", "…"), None);
    }

    #[test]
    fn export_paths_get_their_extension() {
        assert_eq!(
            with_ext("/a/b".into(), "pdf"),
            (PathBuf::from("/a/b.pdf"), true)
        );
        assert_eq!(
            with_ext("/a/b.PDF".into(), "pdf"),
            (PathBuf::from("/a/b.PDF"), false)
        );
        assert_eq!(
            with_ext("/a/b.v2".into(), "docx"),
            (PathBuf::from("/a/b.v2.docx"), true)
        );
    }

    #[test]
    fn peanout_is_beside_the_package() {
        assert_eq!(
            peanout_dir(Path::new("/d/Essay.peanut/Essay.md")),
            Path::new("/d/peanOUT")
        );
        assert_eq!(
            peanout_dir(Path::new("/d/Notes.md")),
            Path::new("/d/peanOUT")
        );
    }

    #[test]
    fn line_starts() {
        assert_eq!(line_start("a\nbb\nc", 0), 0);
        assert_eq!(line_start("a\nbb\nc", 2), 5);
        assert_eq!(line_start("a\nbb\nc", 9), 6);
    }

    fn matches(hay: &str, needle: &str, case: bool, regexp: bool, word: bool) -> Vec<Range<usize>> {
        query_regex(needle, case, regexp).map_or(Vec::new(), |re| find_matches(hay, &re, word))
    }

    #[test]
    fn find_matching() {
        // Case: insensitive by default, Unicode-aware.
        assert_eq!(matches("Ab ab AB", "ab", false, false, false).len(), 3);
        assert_eq!(matches("Ab ab AB", "ab", true, false, false), vec![3..5]);
        assert_eq!(
            matches("ÉTÉ été", "été", false, false, false),
            vec![0..5, 6..11]
        );
        // Literal queries escape regex syntax but unquote \n.
        assert_eq!(matches("a.b axb", "a.b", false, false, false), vec![0..3]);
        assert_eq!(matches("a\nb", "a\\nb", false, false, false), vec![0..3]);
        // Regexp; an invalid one matches nothing; empty matches are skipped.
        assert_eq!(
            matches("a1 b22", r"\d+", false, true, false),
            vec![1..2, 4..6]
        );
        assert!(matches("abc", "(", false, true, false).is_empty());
        assert!(matches("abc", "x*", false, true, false).is_empty());
        // By word.
        assert_eq!(
            matches("cat concat cats cat_", "cat", false, false, true),
            vec![0..3]
        );
        assert_eq!(
            matches("über überall", "über", false, false, true),
            vec![0..5]
        );
    }

    #[test]
    fn goto_parsing() {
        assert_eq!(parse_goto("5", 0, 10), Some((4, 0)));
        assert_eq!(parse_goto("5:3", 0, 10), Some((4, 2)));
        assert_eq!(parse_goto("+2", 3, 10), Some((5, 0)));
        assert_eq!(parse_goto("-9", 3, 10), Some((0, 0)));
        assert_eq!(parse_goto("50%", 0, 10), Some((4, 0)));
        assert_eq!(parse_goto("99", 0, 10), Some((9, 0)));
        assert_eq!(parse_goto("x", 0, 10), None);
    }
}

#[cfg(test)]
mod pipeline_tests {
    use super::*;

    #[gpui::test]
    fn palette_enter_skips_commands_that_cannot_run(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let (ws, cx) = cx
            .add_window_view(|window, cx| Workspace::new("Text.\n", None, None, "Doc", window, cx));
        let run = |query: &str, cx: &mut gpui::VisualTestContext| {
            ws.update_in(cx, |ws, window, cx| {
                // ⇧⌘P again would close it.
                if ws.palette.is_none() {
                    ws.open_palette(window, cx);
                }
                let field = ws.palette.as_ref().unwrap().field.clone();
                field.update(cx, |f, cx| f.set_text(query, cx));
            });
            cx.simulate_keystrokes("enter");
        };
        // Untitled: Show in Finder can't run, so ↩ leaves the palette open.
        run("show in finder", cx);
        assert!(ws.read_with(cx, |ws, _| ws.palette.is_some() && ws.help.is_none()));
        run("keyboard shortcuts", cx);
        assert!(ws.read_with(cx, |ws, _| ws.palette.is_none() && ws.help.is_some()));
    }

    #[gpui::test]
    fn template_search_applies_the_visible_match(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let (ws, cx) = cx
            .add_window_view(|window, cx| Workspace::new("Text.\n", None, None, "Doc", window, cx));
        cx.run_until_parked();
        cx.dispatch_action(ChangeTemplate);
        cx.simulate_keystrokes("c o m m o n space g r o u n d enter");
        cx.run_until_parked();
        ws.read_with(cx, |ws, cx| {
            assert!(
                ws.editor
                    .read(cx)
                    .text()
                    .contains("template: common-ground")
            );
            assert_eq!(ws.preview.read(cx).template, "common-ground");
        });
    }

    #[gpui::test]
    fn replace_changed_edits_front_matter(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let old = "---\ntitle: T\nheader: Old\n---\n\nText.\n";
        let (ws, cx) =
            cx.add_window_view(|window, cx| Workspace::new(old, None, None, "Doc", window, cx));
        cx.run_until_parked();
        let new = "---\ntitle: T\nheader: HIST 101\n---\n\nText.\n";
        ws.update(cx, |ws, cx| replace_changed(&ws.editor, old, new, cx));
        ws.read_with(cx, |ws, cx| assert_eq!(ws.editor.read(cx).text(), new));
    }

    #[gpui::test]
    fn edits_mark_dirty_and_retypeset(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let (ws, cx) = cx.add_window_view(|window, cx| {
            Workspace::new("# First\n\nText.\n", None, None, "Doc", window, cx)
        });
        cx.run_until_parked();
        let titles = |cx: &mut gpui::VisualTestContext| {
            ws.read_with(cx, |ws, cx| {
                ws.preview
                    .read(cx)
                    .outline
                    .iter()
                    .map(|h| h.title.clone())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(titles(cx), ["First"]);
        assert!(!ws.read_with(cx, |ws, _| ws.dirty));
        assert!(ws.read_with(cx, |ws, _| ws.words > 0));

        ws.update(cx, |ws, cx| {
            let end = ws.editor.read(cx).text().len();
            ws.edit(cx, |e, cx| {
                e.select_range(end..end, cx);
                e.insert_text("\n# Second\n", cx);
            });
        });
        cx.run_until_parked();
        assert_eq!(titles(cx), ["First", "Second"]);
        assert!(ws.read_with(cx, |ws, _| ws.dirty));
        assert_eq!(
            ws.read_with(cx, |ws, cx| ws.preview.read(cx).page_count()),
            1
        );
        ws.update(cx, |ws, cx| {
            ws.edit(cx, |e, cx| e.focus_section(Some(0), cx))
        });
        ws.read_with(cx, |ws, cx| {
            assert!(!ws.preview_text(cx).contains("# Second"));
            assert!(ws.request(cx).markdown.contains("# Second"));
        });
    }
}
