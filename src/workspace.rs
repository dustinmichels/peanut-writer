//! A document window: title bar, ribbon, outline, editor, preview, status bar.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use editor::{BlockStyle, Editor, EditorEvent};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, PromptLevel,
    SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use render::TemplateInfo;
use theme::{UI_FONT, WRITING_FONT, theme};

use crate::{
    document::{self, Stamp},
    preview::{Preview, PreviewEvent},
    settings_dialog::{SettingsDialog, SettingsEvent},
    stats_dialog::{StatsDialog, StatsEvent},
    text_field::{TextField, TextFieldEvent},
    ui::{big_button, button, group, icon, modal, peanut, ribbon_button, row, stack, tooltip},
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
    ]
);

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
        KeyBinding::new("cmd-/", ToggleMarkdown, c),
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
        KeyBinding::new("alt-cmd-f", InsertFootnote, c),
        KeyBinding::new("cmd-shift-f", ToggleFocus, c),
        KeyBinding::new("cmd-,", OpenSettings, c),
        KeyBinding::new("cmd-r", TogglePreview, c),
        KeyBinding::new("alt-cmd-y", HideAllPanes, c),
        KeyBinding::new("cmd-p", GotoHeading, c),
        KeyBinding::new("alt-cmd-/", ShowShortcuts, c),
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

const TABS: [(Tab, &str); 9] = [
    (Tab::File, "File"),
    (Tab::Home, "Home"),
    (Tab::Insert, "Insert"),
    (Tab::Figures, "Figures & Tables"),
    (Tab::Notes, "Citations & Footnotes"),
    (Tab::Design, "Design"),
    (Tab::Versions, "Versions"),
    (Tab::Cleanup, "Cleanup"),
    (Tab::View, "View"),
];

type Cmd = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

/// The command palette's commands: label, shortcut, what it does.
const COMMANDS: &[(&str, &str, Cmd)] = &[
    ("New Document", "⌘N", |_, _, cx| {
        crate::new_window(None, false, None, cx)
    }),
    ("Open…", "⌘O", |_, _, cx| crate::open_prompt(cx)),
    ("Save", "⌘S", |w, win, cx| w.user_save(win, cx)),
    ("Save As…", "⇧⌘S", |w, win, cx| w.save_as(win, cx)),
    ("Export as PDF…", "⌘E", |w, win, cx| {
        w.export_pdf(win, cx)
    }),
    ("Export as Word…", "⇧⌘E", |w, _, cx| {
        w.export_as(Format::Docx, cx)
    }),
    ("Export as Web Page", "⌥⌘E", |w, _, cx| w.export_web(cx)),
    ("Sync Files", "⇧⌘Y", |w, win, cx| w.sync_files(win, cx)),
    ("New Window", "⇧⌘N", |_, _, cx| crate::start_window(cx)),
    ("Open Recent…", "⇧⌘O", |w, win, cx| {
        w.open_recent_dialog(win, cx)
    }),
    ("Browse Recent Documents…", "", |w, win, cx| {
        w.open_recent_dialog(win, cx)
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
    ("Unused Pictures…", "", |w, win, cx| {
        w.open_cleanup(crate::cleanup::CleanupTab::Pictures, win, cx)
    }),
    ("Unused Sources…", "", |w, win, cx| {
        w.open_cleanup(crate::cleanup::CleanupTab::Sources, win, cx)
    }),
    ("Find", "⌘F", |w, win, cx| w.open_find(win, cx)),
    ("Select Line", "⌘L", |w, _, cx| {
        w.edit(cx, |e, cx| e.select_line(cx))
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
    ("Show Markdown", "⌘/", |w, _, cx| w.toggle_markdown(cx)),
    ("Focus on Section", "⇧⌘F", |w, _, cx| w.toggle_focus(cx)),
    ("Show Versions", "", |w, win, cx| w.toggle_versions(win, cx)),
    ("Show Preview", "⌘R", |w, _, cx| w.toggle_preview(cx)),
    ("Hide All Panes", "⌥⌘Y", |w, _, cx| w.hide_all_panes(cx)),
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
    ("Keyboard Shortcuts", "⌥⌘/", |w, _, cx| {
        w.show_help(Help::Shortcuts, cx)
    }),
    ("Markdown Cheat Sheet", "", |w, _, cx| {
        w.show_help(Help::CheatSheet, cx)
    }),
    ("Welcome Guide", "", |_, _, cx| crate::open_welcome(cx)),
    ("About PW", "", |w, _, cx| w.show_help(Help::About, cx)),
    ("New Version", "", |w, win, cx| {
        if !w.show_versions {
            w.toggle_versions(win, cx);
        }
        w.save_version(win, cx)
    }),
    ("Word Stats", "", |w, win, cx| w.open_stats(win, cx)),
    ("Zoom In", "⌘=", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_by(1.1, cx))
    }),
    ("Zoom Out", "⌘-", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_by(1. / 1.1, cx))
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

#[derive(Clone, Copy)]
enum AfterSave {
    Stay,
    Sync,
    Close,
}

struct FindBar {
    field: Entity<TextField>,
    matches: Vec<Range<usize>>,
    current: usize,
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

/// Open Recent… / Browse Recent Documents: every remembered document, filtered and sorted.
struct RecentDialog {
    field: Entity<TextField>,
    rows: Vec<RecentRow>,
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
    palette: Option<Palette>,
    export_open: bool,
    message: Option<SharedString>,
    /// The file the message is about (an export): Show in Finder / Open beside it.
    toast_file: Option<PathBuf>,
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
    recent: Option<RecentDialog>,
    settings: Option<(Entity<SettingsDialog>, Subscription)>,
    show_versions: bool,
    show_preview: bool,
    /// ⌥⌘Y: the panes it hid (outline, versions, preview, ribbon open), to restore.
    hidden_panes: Option<(bool, bool, bool, bool)>,
    sync_scroll: bool,
    outline: outline::OutlineState,
    help: Option<Help>,
    version_name: Option<(Entity<TextField>, Subscription)>,
    history: history::History,
    stats: Option<(Entity<StatsDialog>, Subscription)>,
    /// Auto format: running, or why it last failed.
    format_state: Option<SharedString>,
    /// How saving formats headings, for the status bar.
    rules: Option<String>,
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
        let editor = cx.new(|cx| Editor::new(text, window, cx));
        editor.update(cx, |e, cx| {
            e.set_base_dir(base_dir.clone());
            e.set_math_renderer(figures::math_renderer(), cx);
        });
        let preview = cx.new(|_| Preview::new());
        let design = design::DesignState::new(path.as_deref(), cx);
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
            name: name.to_string(),
            dirty: false,
            tab: Tab::Home,
            collapsed: false,
            show_outline: false,
            show_markdown: false,
            split: 0.5,
            dragging_split: false,
            words: 0,
            templates: render::templates(),
            find: None,
            palette: None,
            export_open: false,
            message: None,
            toast_file: None,
            seen: None,
            bib_seen: None,
            autosave: None,
            count_words: None,
            selected_words: 0,
            loading: false,
            asking_reload: false,
            start: false,
            recent: None,
            settings: None,
            show_versions: false,
            show_preview: true,
            hidden_panes: None,
            sync_scroll: true,
            outline: outline::OutlineState::new(cx),
            help: None,
            version_name: None,
            history: history::History::default(),
            stats: None,
            format_state: None,
            rules: None,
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
        this.note_files();
        this.init_cites(window, cx);
        this.schedule_count(cx);
        this.refresh_settings();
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
        cx.notify();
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

    pub fn open_recent_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = crate::recent::load()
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
        let field = cx.new(|cx| TextField::new("Filter by name or folder", cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, _, e: &TextFieldEvent, window, cx| match e {
                TextFieldEvent::Cancel => this.close_recent(window, cx),
                TextFieldEvent::Submit { .. } => {
                    if let Some(&i) = this.recent_shown(cx).first() {
                        let path = this.recent.as_ref().unwrap().rows[i].path.clone();
                        this.close_recent(window, cx);
                        crate::open_path(&path, cx);
                    }
                }
                _ => cx.notify(),
            },
        );
        field.focus_handle(cx).focus(window, cx);
        self.start = false;
        self.recent = Some(RecentDialog {
            field,
            rows,
            sort: RecentSort::Modified,
            descending: true,
            _sub: sub,
        });
        cx.notify();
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

    /// An untitled window nobody has typed in: opening a document replaces it.
    pub fn is_blank(&self, cx: &App) -> bool {
        self.path.is_none() && !self.dirty && self.editor.read(cx).text().is_empty()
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
        let Ok(text) = std::fs::read_to_string(&md) else {
            return;
        };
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
            bibliography: self.path.as_ref().map(|p| p.with_extension("bib")),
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
            EditorEvent::ConfirmDeleteBlock { range, broken } => {
                self.confirm_delete_block(range.clone(), broken.clone(), window, cx)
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
            PreviewEvent::Clicked(line) => {
                let offset = line_start(self.editor.read(cx).text(), line);
                self.editor
                    .update(cx, |e, cx| e.select_range(offset..offset, cx));
                self.editor.focus_handle(cx).focus(window, cx);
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

    fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.show_outline = !self.show_outline;
        cx.notify();
    }

    fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        self.show_preview = !self.show_preview;
        cx.notify();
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
        cx.notify();
    }

    /// Focus on Section: the editor shows only the section the cursor is in, or everything again.
    fn toggle_focus(&mut self, cx: &mut Context<Self>) {
        let on = !self.editor.read(cx).section_focused();
        self.edit(cx, |e, cx| {
            let line = on.then(|| e.cursor_line());
            e.focus_section(line, cx)
        });
        if on && !self.editor.read(cx).section_focused() {
            self.flash("Focus on Section needs a heading".into(), cx);
        }
        cx.notify();
    }

    fn toggle_markdown(&mut self, cx: &mut Context<Self>) {
        self.show_markdown = !self.show_markdown;
        let show = self.show_markdown;
        self.edit(cx, |e, cx| e.set_show_markdown(show, cx));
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
                }
            })
            .ok();
        }));
    }

    /// The user saving (⌘S): with Auto format on, the Markdown is tidied first (one undo step);
    /// with Sync on save, the peanOUT copies follow. Autosaves don't format, so spaces typed a
    /// moment ago aren't trimmed from under the cursor.
    pub fn user_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let set = crate::settings::effective(self.path.as_deref());
        if !set.auto_format() {
            self.save_then_sync(&set, window, cx);
            return;
        }
        let before = self.editor.read(cx).text().to_string();
        let opts = set.format_options();
        self.format_state = Some("Formatting…".into());
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let src = before.clone();
            let result = cx
                .background_executor()
                .spawn(async move { render::mdfmt::format(&src, &opts) })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.format_state = None;
                match result {
                    // Typing meanwhile wins: the format is dropped, the save goes ahead.
                    Ok(formatted) if this.editor.read(cx).text() == before => {
                        if formatted != before {
                            replace_changed(&this.editor, &before, &formatted, cx);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => this.format_state = Some(format!("Auto format failed: {e}").into()),
                }
                this.save_then_sync(&set, window, cx);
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
            self.save_as(window, cx);
        }
    }

    /// Rereads the settings the status bar shows (on opening, saving elsewhere, changing them).
    fn refresh_settings(&mut self) {
        self.rules = heading_rules(&crate::settings::effective(self.path.as_deref()));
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
        });
        self.stats = Some((dialog, sub));
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let md = self.path.clone();
        let dialog = cx.new(|cx| SettingsDialog::new(md, window, cx));
        let sub = cx.subscribe_in(
            &dialog,
            window,
            |this, _, e: &SettingsEvent, window, cx| match e {
                SettingsEvent::Changed => {
                    this.refresh_settings();
                    this.sync_peanut(cx);
                    apply_appearance(window, cx);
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
    /// bringing its pictures, references, settings and template along.
    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_save(AfterSave::Stay, window, cx);
    }

    fn prompt_save(&mut self, after: AfterSave, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.path {
            Some(_) => self.name.clone(),
            None => {
                let text = self.editor.read(cx).text();
                let title = render::doc::parse(text, None).meta.title;
                document::safe_file_name(if title.trim().is_empty() {
                    &self.name
                } else {
                    &title
                })
            }
        };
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
        if !moved && (self.asking_reload || document::stamp(path) != self.seen) {
            self.check_outside_edits(window, cx);
            if self.asking_reload {
                return false;
            }
            if document::stamp(path) != self.seen {
                self.flash(
                    "Can't read the original file. Use Save As to keep your edits.".into(),
                    cx,
                );
                return false;
            }
        }
        let old = self.editor.read(cx).text().to_string();
        let text = document::fill_properties(
            &old,
            &document::name(path),
            &document::default_author(),
            &document::today(),
        );
        let result = if moved {
            document::save_as(self.path.as_deref(), self.base_dir.as_deref(), path, &text)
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
                    self.refresh_settings();
                    crate::recent::remember(path, cx);
                    let base = self.base_dir.clone();
                    self.edit(cx, |e, _| e.set_base_dir(base));
                    self.typeset(window, cx);
                }
                true
            }
            Err(e) => {
                self.flash(format!("Couldn't save: {e}"), cx);
                false
            }
        };
        cx.notify();
        ok
    }

    /// Backs up the saved document at `md` in the background, if it changed since its last backup.
    fn backup_later(&self, md: PathBuf, cx: &mut Context<Self>) {
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = crate::backup::backup(&md, chrono::Local::now()) {
                    eprintln!("pw: can't back up {}: {e}", md.display());
                }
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

    fn export_pdf(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.export_as(Format::Pdf, cx);
    }

    /// Asks where, then exports.
    fn export_as(&mut self, format: Format, cx: &mut Context<Self>) {
        self.export_open = false;
        let rx = cx.prompt_for_new_path(
            &self.dir_for_prompts(),
            Some(&format!("{}.{}", self.name, format.ext())),
        );
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            this.update(cx, |this, cx| {
                this.write_exports(vec![(format, path)], true, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Web page: written straight to `peanOUT/Name.html` (beside the document; untitled: asks).
    fn export_web(&mut self, cx: &mut Context<Self>) {
        let Some(out) = self.peanout(cx) else {
            self.export_as(Format::Html, cx);
            return;
        };
        self.export_open = false;
        self.write_exports(
            vec![(Format::Html, out.join(format!("{}.html", self.name)))],
            true,
            cx,
        );
    }

    /// The document's peanOUT folder, made if need be; `None` while untitled.
    fn peanout(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let out = self.path.as_ref()?.with_file_name("peanOUT");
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
                let text = match result {
                    Ok(text) => text,
                    Err(e) => return this.flash(format!("Export failed: {e}"), cx),
                };
                if sync_path.is_some() && sync_path == this.path {
                    this.synced = Some(text);
                }
                let names: Vec<String> = paths.iter().map(|p| file_name(p)).collect();
                let last = paths.last().cloned();
                this.toast(
                    format!("Exported {}", names.join(" and ")),
                    last.filter(|_| offer_open),
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// Saves, then writes the PDF and Word copies to the peanOUT folder beside the document.
    fn sync_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            self.prompt_save(AfterSave::Sync, window, cx);
            return;
        };
        if self.write_to(&path, window, cx) {
            self.sync_saved(cx);
        }
    }

    fn sync_saved(&mut self, cx: &mut Context<Self>) {
        let Some(out) = self.peanout(cx) else { return };
        let jobs = vec![
            (Format::Pdf, out.join(format!("{}.pdf", self.name))),
            (Format::Docx, out.join(format!("{}.docx", self.name))),
        ];
        self.write_exports(jobs, false, cx);
    }

    /// A message with buttons to show `file` in Finder and open it.
    fn toast(&mut self, message: String, file: Option<PathBuf>, cx: &mut Context<Self>) {
        self.toast_file = file;
        self.flash(message, cx);
    }

    /// Show in Finder: the package (or Markdown file) selected in its folder.
    fn reveal(&self, cx: &mut Context<Self>) {
        if let Some(path) = &self.path {
            cx.reveal_path(document::shown_path(path));
        }
    }

    /// Show Package Contents: inside the package, `Name.md` selected.
    fn show_package_contents(&self, cx: &mut Context<Self>) {
        if let Some(path) = &self.path {
            cx.reveal_path(path);
        }
    }

    pub fn flash(&mut self, message: String, cx: &mut Context<Self>) {
        self.message = Some(message.clone().into());
        cx.notify();
        // An export's message stays longer: it has buttons.
        let secs = if self.toast_file.is_some() { 10 } else { 4 };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(secs))
                .await;
            this.update(cx, |this, cx| {
                if this.message.as_deref() == Some(message.as_str()) {
                    this.message = None;
                    this.toast_file = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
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
                let out = path.with_file_name("peanOUT");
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

    // ── Find ────────────────────────────────────────────────────────────

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            let field = cx.new(|cx| TextField::new("Find in document", cx));
            let sub =
                cx.subscribe_in(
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
            self.find = Some(FindBar {
                field,
                matches: Vec::new(),
                current: 0,
                _sub: sub,
            });
        }
        let find = self.find.as_ref().unwrap();
        find.field.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn refresh_find(&mut self, jump: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        let needle = find.field.read(cx).text().to_ascii_lowercase();
        let hay = self.editor.read(cx).text().to_ascii_lowercase();
        find.matches = if needle.is_empty() {
            Vec::new()
        } else {
            hay.match_indices(&needle)
                .map(|(i, m)| i..i + m.len())
                .collect()
        };
        find.current = find.current.min(find.matches.len().saturating_sub(1));
        if jump {
            find.current = 0;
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

    // ── Command palette ─────────────────────────────────────────────────

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                    "Go to: {}",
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
        match COMMANDS[i].0 {
            "Show in Finder" | "Show Package Contents" | "Show Versions" | "New Version" => saved,
            "Undo" => e.can_undo(),
            "Redo" => e.can_redo(),
            "Save" => self.dirty || !saved,
            "Find Next" | "Find Previous" => self.find.is_some(),
            "Focus on Section" => !self.preview.read(cx).outline.is_empty(),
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
        let query = p.field.read(cx).text().to_lowercase();
        let headings = (0..self.preview.read(cx).outline.len()).map(Entry::Goto);
        let all: Vec<Entry> = if p.goto {
            headings.collect()
        } else {
            (0..COMMANDS.len())
                .map(Entry::Cmd)
                .chain((0..self.templates.len()).map(Entry::Template))
                .chain(headings)
                .collect()
        };
        all.into_iter()
            .filter(|&e| fuzzy(&self.entry_label(e, cx).0.to_lowercase(), &query))
            .collect()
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
                            .relative()
                            .on_click(cx.listener(|this, _, w, cx| this.user_save(w, cx))),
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
                    .when(!dirty && self.path.is_some(), |d| {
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
                            .when(self.path.as_deref().is_none_or(document::in_package), |d| {
                                d.child(
                                    icon_button("contents", "folder-open", "Show Package Contents: the files inside this document's package")
                                        .when(self.path.is_none(), |d| d.opacity(0.4))
                                        .on_click(cx.listener(|this, _, _, cx| this.show_package_contents(cx))),
                                )
                            }),
                    )
                    .child(
                        pill("sync", "refresh-cw", if self.width < 1000. { "" } else { "Sync files" }, false)
                            .tooltip(tooltip("Sync Files: save, then write PDF and Word copies to the peanOUT folder (⇧⌘Y)"))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, w, cx| this.sync_files(w, cx))),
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
                                                    .on_click(cx.listener(|this, _, _, cx| this.export_as(Format::Docx, cx))),
                                            )
                                            .child(
                                                menu_item("export-html", "file-code", "Web page", "One .html file, into peanOUT · ⌥⌘E")
                                                    .on_click(cx.listener(|this, _, _, cx| this.export_web(cx))),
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
                div()
                    .id(label)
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
                        |_, _, cx| crate::new_window(None, false, None, cx),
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
                    .child(self.big(
                        "save-b",
                        "save",
                        "Save",
                        "Save (⌘S)",
                        false,
                        |w, win, cx| w.user_save(win, cx),
                        cx,
                    ))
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
                        "sync-b",
                        "refresh-cw",
                        "Sync",
                        "Save, then write PDF and Word copies to the peanOUT folder (⇧⌘Y)",
                        false,
                        |w, win, cx| w.sync_files(win, cx),
                        cx,
                    ))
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
            "Browse Recent Documents: all of them, with when they changed (⇧⌘O)",
            false,
            |w, win, cx| w.open_recent_dialog(win, cx),
            cx,
        ))
    }

    fn panel_home(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let style = self.editor.read(cx).block_style();
        let font = stack()
            .child(
                row()
                    .child(self.cmd_button(
                        "b",
                        "bold",
                        "Bold (⌘B)",
                        false,
                        |w, _, cx| w.inline("**", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "i",
                        "italic",
                        "Italic (⌘I)",
                        false,
                        |w, _, cx| w.inline("*", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "s",
                        "strikethrough",
                        "Strikethrough (⇧⌘X)",
                        false,
                        |w, _, cx| w.inline("~~", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "h",
                        "highlighter",
                        "Highlight (⇧⌘H)",
                        false,
                        |w, _, cx| w.inline("==", cx),
                        cx,
                    ))
                    .child(self.cmd_button(
                        "c",
                        "code",
                        "Code (⌘`)",
                        false,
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
                    "Markdown: show the Markdown marks everywhere (⌘/)",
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
        Some(modal(
            "start",
            "Welcome to PW",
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
                                "Create New: name a document and choose where it goes",
                            ))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.close_start(w, cx);
                                this.save_as(w, cx);
                            })),
                        )
                        .child(
                            action(
                                "start-open",
                                "folder-open",
                                "Open…",
                                "A document or a Markdown file",
                            )
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.close_start(w, cx);
                                crate::open_prompt(cx);
                            })),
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
                            .children(recent.into_iter().enumerate().map(|(i, (label, path))| {
                                div()
                                    .id(("start-recent", i))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .px(px(10.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(t.hover))
                                    .child(icon("file-text").size(px(15.)).text_color(t.muted))
                                    .child(div().flex_1().truncate().child(label))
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
                                            this.open_recent_dialog(w, cx)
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
                                .tooltip(tooltip("Blank Document: start writing right away (Esc)"))
                                .on_click(cx.listener(|this, _, w, cx| this.close_start(w, cx))),
                        ),
                ),
        ))
    }

    fn render_recent(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let d = self.recent.as_ref()?;
        let shown = self.recent_shown(cx);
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
                    }
                    cx.notify();
                }))
        };
        Some(modal(
            "recent",
            "Recent Documents",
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
                        .child(div().flex_1().child(d.field.clone())),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .px(px(10.))
                        .text_size(px(12.))
                        .child(header("h-name", "Name", RecentSort::Name, Some(190.)))
                        .child(header("h-folder", "Folder", RecentSort::Folder, None))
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
                        .when(shown.is_empty(), |e| {
                            e.child(div().p(px(10.)).text_color(t.muted).child("No documents"))
                        })
                        .children(shown.into_iter().map(|i| {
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
                                .hover(|e| e.bg(t.hover))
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
                                .child(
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
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.close_recent(w, cx);
                                    crate::open_path(&open, cx);
                                }))
                        })),
                ),
        ))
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
        Some(
            div()
                .absolute()
                .top(px(12.))
                .right(px(16.))
                .flex()
                .items_center()
                .gap(px(6.))
                .w(px(360.))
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
                .child(icon("search").size(px(14.)).text_color(t.muted))
                .child(div().flex_1().child(find.field.clone()))
                .child(div().text_size(px(11.5)).text_color(t.muted).child(count))
                .child(ribbon_button(
                    "find-prev",
                    "chevron-up",
                    "Previous (⇧↩)",
                    false,
                    cx.listener(|this, _, _, cx| this.find_step(-1, cx)),
                ))
                .child(ribbon_button(
                    "find-next",
                    "chevron-down",
                    "Next (↩)",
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
                                                this.close_palette(w, cx);
                                                this.run_entry(entry, w, cx);
                                            }))
                                    },
                                )),
                        ),
                ),
        )
    }

    fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let action = self.design_toast_action(cx);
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
        let notes = preview
            .error
            .iter()
            .chain(preview.warnings.iter())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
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
                if a == b {
                    format!("{} {unit}", thousands(self.words))
                } else {
                    let picked = self.selected_words;
                    format!("{} of {} {unit}", thousands(picked), thousands(self.words))
                }
            })
            .when_some(self.rules.clone(), |d, rules| {
                d.child(
                    div()
                        .id("heading-rules")
                        .cursor_pointer()
                        .child(rules)
                        .tooltip(tooltip(
                            "Saving formats headings: click to change it in Settings (⌘,)",
                        ))
                        .on_click(cx.listener(|this, _, w, cx| this.open_settings(w, cx))),
                )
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
            .when(warnings > 0, |d| {
                d.child(
                    div()
                        .id("notes")
                        .text_color(gpui::rgb(0xa46a10))
                        .child(format!(
                            "⚠ {warnings} {}",
                            if warnings == 1 { "note" } else { "notes" }
                        ))
                        .tooltip(tooltip(notes)),
                )
            })
            .when_some(self.message.clone(), |d, m| {
                d.child(div().text_color(t.accent_ink).child(m))
            })
            .children(action)
            .when_some(self.toast_file.clone(), |d, file| {
                let open = file.clone();
                let link = |id: &'static str, label: &'static str| {
                    div()
                        .id(id)
                        .px(px(6.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(t.border_strong)
                        .cursor_pointer()
                        .hover(|d| d.bg(t.hover))
                        .child(label)
                };
                d.child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .child(
                            link("toast-reveal", "Show in Finder")
                                .on_click(move |_, _, cx| cx.reveal_path(&file)),
                        )
                        .child(
                            link("toast-open", "Open")
                                .on_click(move |_, _, cx| cx.open_with_system(&open)),
                        ),
                )
            })
            .when_some(self.format_state.clone(), |d, m| {
                d.child(
                    div()
                        .id("format-state")
                        .cursor_pointer()
                        .text_color(t.quote)
                        .child(m)
                        .tooltip(tooltip("Auto format: click to change the setting (⌘,)"))
                        .on_click(cx.listener(|this, _, w, cx| this.open_settings(w, cx))),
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
                    "Outline (⇧⌘B)",
                    self.show_outline,
                    cx.listener(|this, _, _, cx| this.toggle_outline(cx)),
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
                                this.preview.update(cx, |p, cx| p.zoom_by(1. / 1.1, cx))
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
                                this.preview.update(cx, |p, cx| p.zoom_by(1.1, cx))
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
        self.width = f32::from(window.viewport_size().width);
        let outline_w = if self.show_outline { 250. } else { 0. }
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
            .on_action(cx.listener(|this, _: &GotoHeading, w, cx| this.open_palette_with(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowShortcuts, _, cx| this.show_help(Help::Shortcuts, cx)))
            .on_action(cx.listener(|this, _: &CheatSheet, _, cx| this.show_help(Help::CheatSheet, cx)))
            .on_action(cx.listener(|this, _: &About, _, cx| this.show_help(Help::About, cx)))
            .on_action(cx.listener(|_, _: &WelcomeGuide, _, cx| crate::open_welcome(cx)))
            .on_action(cx.listener(|this, _: &outline::FocusOutline, w, cx| this.focus_outline(w, cx)))
            .on_action(cx.listener(|this, _: &outline::FoldOutline, _, cx| this.fold_outline(-1, cx)))
            .on_action(cx.listener(|this, _: &outline::UnfoldOutline, _, cx| this.fold_outline(1, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, w, cx| this.save_as(w, cx)))
            .on_action(cx.listener(|this, _: &ExportPdf, w, cx| this.export_pdf(w, cx)))
            .on_action(cx.listener(|this, _: &ExportWord, _, cx| this.export_as(Format::Docx, cx)))
            .on_action(cx.listener(|this, _: &ExportWeb, _, cx| this.export_web(cx)))
            .on_action(cx.listener(|this, _: &SyncFiles, w, cx| this.sync_files(w, cx)))
            .on_action(cx.listener(|this, _: &RevealInFinder, _, cx| this.reveal(cx)))
            .on_action(cx.listener(|this, _: &ShowPackageContents, _, cx| {
                this.show_package_contents(cx)
            }))
            .on_action(cx.listener(|this, _: &Find, w, cx| this.open_find(w, cx)))
            .on_action(cx.listener(|this, _: &FindNext, _, cx| this.find_step(1, cx)))
            .on_action(cx.listener(|this, _: &FindPrevious, _, cx| this.find_step(-1, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, w, cx| this.open_palette(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleOutline, _, cx| this.toggle_outline(cx)))
            .on_action(cx.listener(|this, _: &ToggleMarkdown, _, cx| this.toggle_markdown(cx)))
            .on_action(cx.listener(|this, _: &ToggleFocus, _, cx| this.toggle_focus(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.preview.update(cx, |p, cx| p.zoom_by(1.1, cx))
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.preview.update(cx, |p, cx| p.zoom_by(1. / 1.1, cx))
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
                    this.split = (x / main_w).clamp(0.2, 0.8);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dragging_split = false;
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
                            .children(self.render_find(cx))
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
                                        } else {
                                            this.dragging_split = true;
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(8.))
                                        .left(px(-10.))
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
                                                    cx.stop_propagation();
                                                    this.sync_scroll = !this.sync_scroll;
                                                    if this.sync_scroll {
                                                        let line = this.editor.read(cx).top_line();
                                                        this.preview.update(cx, |p, cx| p.scroll_to_line(line, cx));
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .bg(t.surface)
                                            .border_color(t.border)
                                            .when(!sync, |d| d.opacity(0.6))
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .min_w_0()
                                .child(self.preview.clone()),
                        )
                    })
                    .children(self.render_studio()),
            )
            .child(self.render_status(cx))
            .children(self.render_palette(cx))
            .children(self.render_start(cx))
            .children(self.render_recent(cx))
            .children(self.settings.as_ref().map(|(d, _)| d.clone()))
            .children(self.stats.as_ref().map(|(d, _)| d.clone()))
            .children(self.render_help(cx))
            .children(self.modal.as_ref().map(|(v, _)| v.clone()))
    }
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
        (None, true) => Some("Headings: ## top".into()),
        (Some(c), true) => Some(format!("Headings: {c}, ## top")),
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

/// Every character of `query` appears in `label`, in order.
fn fuzzy(label: &str, query: &str) -> bool {
    let mut chars = label.chars();
    query
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|q| chars.any(|c| c == q))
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
        e.select_range(range.clone(), cx);
        e.insert_text(&insert, cx);
        e.select_range(map(sel.start)..map(sel.end), cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_starts() {
        assert_eq!(line_start("a\nbb\nc", 0), 0);
        assert_eq!(line_start("a\nbb\nc", 2), 5);
        assert_eq!(line_start("a\nbb\nc", 9), 6);
    }
}

#[cfg(test)]
mod pipeline_tests {
    use super::*;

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
