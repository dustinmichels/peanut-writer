//! A document window: title bar, ribbon, outline, editor, preview, status bar.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::Duration,
};

use editor::{BlockStyle, Editor, EditorEvent};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, PathPromptOptions,
    PromptLevel, SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use render::TemplateInfo;
use theme::{UI_FONT, WRITING_FONT, theme};

use crate::{
    preview::{Preview, PreviewEvent},
    text_field::{TextField, TextFieldEvent},
    ui::{big_button, button, group, icon, peanut, ribbon_button, row, stack, tooltip},
};

actions!(
    workspace,
    [
        NewDocument,
        Open,
        Save,
        SaveAs,
        ExportPdf,
        SyncFiles,
        RevealInFinder,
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
        InsertTable,
        InsertEquation,
        InsertFootnote,
        Indent,
        Outdent,
        CloseWindow,
        ToggleFocus,
    ]
);

pub fn init(cx: &mut App) {
    let c = Some("Workspace");
    cx.bind_keys([
        KeyBinding::new("cmd-s", Save, c),
        KeyBinding::new("cmd-shift-s", SaveAs, c),
        KeyBinding::new("cmd-e", ExportPdf, c),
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
    ]);
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    File,
    Home,
    Insert,
    Design,
    View,
}

const TABS: [(Tab, &str); 5] = [
    (Tab::File, "File"),
    (Tab::Home, "Home"),
    (Tab::Insert, "Insert"),
    (Tab::Design, "Design"),
    (Tab::View, "View"),
];

type Cmd = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

/// The command palette's commands: label, shortcut, what it does.
const COMMANDS: &[(&str, &str, Cmd)] = &[
    ("New Document", "⌘N", |_, _, cx| {
        crate::new_window(None, cx)
    }),
    ("Open…", "⌘O", |_, _, cx| crate::open_prompt(cx)),
    ("Save", "⌘S", |w, win, cx| w.save(win, cx)),
    ("Save As…", "⇧⌘S", |w, win, cx| w.save_as(win, cx)),
    ("Export as PDF…", "⌘E", |w, win, cx| {
        w.export_pdf(win, cx)
    }),
    ("Sync Files", "⇧⌘Y", |w, win, cx| w.sync_files(win, cx)),
    ("Show in Finder", "", |w, _, cx| w.reveal(cx)),
    ("Find", "⌘F", |w, win, cx| w.open_find(win, cx)),
    ("Select Line", "⌘L", |w, _, cx| {
        w.edit(cx, |e, cx| e.select_line(cx))
    }),
    ("Delete Line", "⇧⌘K", |w, _, cx| {
        w.edit(cx, |e, cx| e.delete_line(cx))
    }),
    ("Bold", "⌘B", |w, _, cx| w.inline("**", cx)),
    ("Italic", "⌘I", |w, _, cx| w.inline("*", cx)),
    ("Strikethrough", "⇧⌘X", |w, _, cx| w.inline("~~", cx)),
    ("Highlight", "⇧⌘H", |w, _, cx| w.inline("==", cx)),
    ("Code", "⌘`", |w, _, cx| w.inline("`", cx)),
    ("Link", "⌘K", |w, _, cx| {
        w.edit(cx, |e, cx| e.insert_link(cx))
    }),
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
        w.insert_picture(win, cx)
    }),
    ("Insert Table", "", |w, _, cx| w.insert_block(TABLE, cx)),
    ("Insert Equation", "", |w, _, cx| {
        w.insert_block(EQUATION, cx)
    }),
    ("Insert Footnote", "", |w, _, cx| w.insert_footnote(cx)),
    ("Insert Divider", "", |w, _, cx| w.insert_block("---", cx)),
    ("Show Outline", "⇧⌘B", |w, _, cx| w.toggle_outline(cx)),
    ("Show Markdown", "⌘/", |w, _, cx| w.toggle_markdown(cx)),
    ("Focus on Section", "⇧⌘F", |w, _, cx| w.toggle_focus(cx)),
    ("Zoom In", "⌘=", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_by(1.1, cx))
    }),
    ("Zoom Out", "⌘-", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_by(1. / 1.1, cx))
    }),
    ("Zoom to Fit", "⌘0", |w, _, cx| {
        w.preview.update(cx, |p, cx| p.zoom_fit(cx))
    }),
];

const TABLE: &str =
    "| Column | Column |\n| ------ | ------ |\n| Cell   | Cell   |\n\nTable: Caption {#tbl:name}";
const EQUATION: &str = "$$\nE = mc^2\n$$ {#eq:name}";

struct Palette {
    field: Entity<TextField>,
    selected: usize,
    _sub: Subscription,
}

struct FindBar {
    field: Entity<TextField>,
    matches: Vec<Range<usize>>,
    current: usize,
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
        editor.update(cx, |e, _| e.set_base_dir(base_dir.clone()));
        let preview = cx.new(|_| Preview::new());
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
            words: render::word_count(text),
            templates: render::templates(),
            find: None,
            palette: None,
            export_open: false,
            message: None,
            _subs: subs,
        };
        this.typeset(window, cx);
        window.set_window_title(&this.name);
        this.editor.focus_handle(cx).focus(window, cx);
        this
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// What the preview and exports typeset: the text, its folder and its `Name.bib`.
    fn request(&self, cx: &App) -> render::Request {
        render::Request {
            markdown: self.editor.read(cx).text().to_string(),
            base_dir: self.base_dir.clone(),
            template: None,
            bibliography: self.path.as_ref().map(|p| p.with_extension("bib")),
        }
    }

    fn typeset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let req = self.request(cx);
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
                self.dirty = true;
                self.words = render::word_count(editor.read(cx).text());
                self.typeset(window, cx);
                self.refresh_find(false, cx);
            }
            EditorEvent::Scrolled => {
                let line = editor.read(cx).top_line();
                self.preview.update(cx, |p, cx| p.scroll_to_line(line, cx));
            }
            EditorEvent::SelectionChanged => {}
        }
        cx.notify();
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
                self.editor.update(cx, |e, cx| e.scroll_to_line(line, cx));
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

    /// Inserts `block` as paragraphs of its own after the cursor's line.
    fn insert_block(&mut self, block: &str, cx: &mut Context<Self>) {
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
    }

    fn insert_footnote(&mut self, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text();
        let n = (1..)
            .find(|n| !text.contains(&format!("[^{n}]")))
            .unwrap_or(1);
        let len = text.len();
        let needs_gap = !text.ends_with("\n\n");
        self.edit(cx, |e, cx| {
            e.insert_text(&format!("[^{n}]"), cx);
            let end = e.text().len();
            debug_assert!(end > len);
            e.select_range(end..end, cx);
            let pad = if needs_gap { "\n\n" } else { "" };
            e.insert_text(&format!("{pad}[^{n}]: "), cx);
        });
    }

    fn insert_picture(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Insert".into()),
        });
        let base = self.base_dir.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let rel = base
                .as_deref()
                .and_then(|b| path.strip_prefix(b).ok())
                .unwrap_or(&path)
                .to_string_lossy()
                .replace(' ', "%20");
            this.update(cx, |this, cx| {
                this.insert_block(&format!("![Caption]({rel})"), cx)
            })
            .ok();
        })
        .detach();
    }

    fn set_template(&mut self, id: &str, cx: &mut Context<Self>) {
        let old = self.editor.read(cx).text().to_string();
        let new = set_front_matter(&old, "template", id);
        replace_changed(&self.editor, &old, &new, cx);
    }

    fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.show_outline = !self.show_outline;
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

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.path.clone() {
            Some(path) => self.write_to(&path, window, cx),
            None => self.save_as(window, cx),
        }
    }

    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.dir_for_prompts();
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{}.md", self.name)));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            this.update_in(cx, |this, window, cx| this.write_to(&path, window, cx))
                .ok();
        })
        .detach();
    }

    fn write_to(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().to_string();
        match std::fs::write(path, text) {
            Ok(()) => {
                let moved = self.path.as_deref() != Some(path);
                self.path = Some(path.to_path_buf());
                self.base_dir = path.parent().map(Path::to_path_buf);
                self.name = stem(path);
                self.dirty = false;
                window.set_window_title(&self.name);
                crate::recent::remember(path, cx);
                if moved {
                    let base = self.base_dir.clone();
                    self.edit(cx, |e, _| e.set_base_dir(base));
                    self.typeset(window, cx);
                }
            }
            Err(e) => self.flash(format!("Couldn't save: {e}"), cx),
        }
        cx.notify();
    }

    fn dir_for_prompts(&self) -> PathBuf {
        self.path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents")))
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    fn export_pdf(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.export_open = false;
        let rx =
            cx.prompt_for_new_path(&self.dir_for_prompts(), Some(&format!("{}.pdf", self.name)));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            this.update(cx, |this, cx| this.write_pdf(path, cx)).ok();
        })
        .detach();
    }

    fn write_pdf(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let engine = self.preview.read(cx).engine();
        let req = self.request(cx);
        self.flash("Exporting PDF…".into(), cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move { engine.lock().unwrap().export_pdf(&req, &path) }
                })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(()) => this.flash(format!("Exported {}", file_name(&path)), cx),
                Err(e) => this.flash(format!("Export failed: {e}"), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Saves, then writes the PDF to the peanOUT folder beside the document.
    fn sync_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            self.save_as(window, cx);
            return;
        };
        self.write_to(&path, window, cx);
        let out = path.with_file_name("peanOUT");
        if let Err(e) = std::fs::create_dir_all(&out) {
            self.flash(format!("Couldn't make {}: {e}", out.display()), cx);
            return;
        }
        self.write_pdf(out.join(format!("{}.pdf", self.name)), cx);
    }

    fn reveal(&self, cx: &mut Context<Self>) {
        if let Some(path) = &self.path {
            cx.reveal_path(path);
        }
    }

    fn flash(&mut self, message: String, cx: &mut Context<Self>) {
        self.message = Some(message.clone().into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            this.update(cx, |this, cx| {
                if this.message.as_deref() == Some(message.as_str()) {
                    this.message = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Asks about unsaved changes; true when the window may close now.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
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
                Some(0) => this.save_as(window, cx),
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
        let field = cx.new(|cx| TextField::new("Search commands", cx));
        let sub = cx.subscribe_in(&field, window, |this, _, e: &TextFieldEvent, window, cx| {
            let matches = this.palette_matches(cx);
            let n = matches.len();
            let Some(p) = &mut this.palette else { return };
            match e {
                TextFieldEvent::Changed => p.selected = 0,
                TextFieldEvent::Down if n > 0 => p.selected = (p.selected + 1) % n,
                TextFieldEvent::Up if n > 0 => p.selected = (p.selected + n - 1) % n,
                TextFieldEvent::Submit { .. } => {
                    let cmd = matches.get(p.selected).map(|&i| COMMANDS[i].2);
                    this.close_palette(window, cx);
                    if let Some(cmd) = cmd {
                        cmd(this, window, cx);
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
            _sub: sub,
        });
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn palette_matches(&self, cx: &App) -> Vec<usize> {
        let query = self
            .palette
            .as_ref()
            .map(|p| p.field.read(cx).text().to_lowercase())
            .unwrap_or_default();
        (0..COMMANDS.len())
            .filter(|&i| fuzzy(&COMMANDS[i].0.to_lowercase(), &query))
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
                            .on_click(cx.listener(|this, _, w, cx| this.save(w, cx))),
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
                    .child(peanut().w(px(18.)).h(px(26.)))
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
                            .child(
                                icon_button("palette", "command", "Command Palette: search every command (⇧⌘P)")
                                    .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))),
                            )
                            .child(
                                icon_button("reveal", "folder", "Show in Finder: reveal this document's file")
                                    .when(self.path.is_none(), |d| d.opacity(0.4))
                                    .on_click(cx.listener(|this, _, _, cx| this.reveal(cx))),
                            ),
                    )
                    .child(
                        pill("sync", "refresh-cw", "Sync files", false)
                            .tooltip(tooltip("Sync Files: save, then write a PDF copy to the peanOUT folder (⇧⌘Y)"))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, w, cx| this.sync_files(w, cx))),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                pill("export", "file-down", "Export", true)
                                    .child(icon("chevron-down").size(px(13.)).text_color(gpui::white()))
                                    .tooltip(tooltip("Export: save as PDF"))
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
            .children(TABS.iter().map(|&(tab, label)| {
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
                    .when(on, |d| {
                        d.bg(t.surface)
                            .border_1()
                            .border_b_0()
                            .border_color(t.border_strong)
                    })
                    .when(!on, |d| d.hover(|s| s.bg(t.tab_back).text_color(t.ink)))
                    .child(label)
                    .tooltip(tooltip(format!(
                        "{label} tab: click again to collapse the ribbon; ⌃⇥ moves to the next tab"
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.collapsed = this.tab == tab && !this.collapsed;
                        this.tab = tab;
                        cx.notify();
                    }))
            }));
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
                            Tab::Design => self.panel_design(cx).into_any_element(),
                            Tab::View => self.panel_view(cx).into_any_element(),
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
                        |_, _, cx| crate::new_window(None, cx),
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
                        |w, win, cx| w.save(win, cx),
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
                        "Save, then write a PDF copy to the peanOUT folder (⇧⌘Y)",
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
                        |w, _, cx| w.edit(cx, |e, cx| e.insert_link(cx)),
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
                        |w, _, cx| w.insert_block("---", cx),
                        cx,
                    )),
            );
        let styles: [(BlockStyle, &str, f32, gpui::FontWeight, bool, &str); 5] = [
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
    }

    fn panel_insert(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(group(
                "Figures",
                row()
                    .gap(px(4.))
                    .child(self.big(
                        "pic",
                        "image",
                        "Picture",
                        "Picture: insert an image as a numbered figure",
                        false,
                        |w, win, cx| w.insert_picture(win, cx),
                        cx,
                    ))
                    .child(self.big(
                        "tbl",
                        "table",
                        "Table",
                        "Table: insert a numbered table",
                        false,
                        |w, _, cx| w.insert_block(TABLE, cx),
                        cx,
                    ))
                    .child(self.big(
                        "eq",
                        "sigma",
                        "Equation",
                        "Equation: insert a numbered LaTeX equation",
                        false,
                        |w, _, cx| w.insert_block(EQUATION, cx),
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
                        "Footnote: add a note at the foot of the page",
                        false,
                        |w, _, cx| w.insert_footnote(cx),
                        cx,
                    ))
                    .child(self.big(
                        "lnk",
                        "link",
                        "Link",
                        "Link: add or edit a link (⌘K)",
                        false,
                        |w, _, cx| w.edit(cx, |e, cx| e.insert_link(cx)),
                        cx,
                    ))
                    .child(self.big(
                        "div",
                        "separator-horizontal",
                        "Divider",
                        "Divider: a horizontal rule",
                        false,
                        |w, _, cx| w.insert_block("---", cx),
                        cx,
                    )),
            ))
    }

    fn panel_design(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let current = self.preview.read(cx).template.clone();
        div().flex().child(group(
            "Templates",
            row().gap(px(6.)).children(self.templates.iter().map(|tpl| {
                let on = tpl.id == current;
                let id = tpl.id.clone();
                div()
                    .id(SharedString::from(format!("tpl-{}", tpl.id)))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_none()
                    .w(px(120.))
                    .h(px(62.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if on { t.accent } else { t.border })
                    .bg(t.field)
                    .cursor_pointer()
                    .hover(|d| d.border_color(t.shell))
                    .child(
                        div()
                            .font_family(WRITING_FONT)
                            .text_size(px(15.))
                            .text_color(if on { t.roast } else { t.ink })
                            .font_weight(if on {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .truncate()
                            .child(tpl.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.muted)
                            .truncate()
                            .child(tpl.description.clone()),
                    )
                    .tooltip(tooltip(format!("{}: {}", tpl.name, tpl.description)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_template(&id, cx)))
            })),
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
                )),
        ))
    }

    fn render_outline(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let preview = self.preview.read(cx);
        let top = self.editor.read(cx).top_line();
        let active = preview
            .outline
            .iter()
            .rposition(|h| (h.line as f32 - 1.) <= top + 1.);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(250.))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border_strong)
            .font_family(UI_FONT)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.accent)
                            .child("Outline"),
                    )
                    .child(ribbon_button(
                        "close-outline",
                        "panel-left-close",
                        "Hide the outline (⇧⌘B)",
                        false,
                        cx.listener(|this, _, _, cx| this.toggle_outline(cx)),
                    )),
            )
            .child(
                div()
                    .id("outline-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .py(px(8.))
                    .px(px(4.))
                    .children(preview.outline.iter().enumerate().map(|(ix, h)| {
                        let line = h.line.saturating_sub(1) as usize;
                        let on = Some(ix) == active;
                        div()
                            .id(("outline", ix))
                            .px(px(7.))
                            .pl(px(7. + 14. * (h.level.saturating_sub(1)) as f32))
                            .py(px(4.))
                            .rounded(px(6.))
                            .text_size(px(13.5))
                            .font_weight(if h.level == 1 {
                                gpui::FontWeight::MEDIUM
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if on { t.roast } else { t.ink })
                            .when(on, |d| d.bg(t.active))
                            .hover(|d| d.bg(t.hover))
                            .cursor_pointer()
                            .truncate()
                            .child(h.title.clone())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let offset = line_start(this.editor.read(cx).text(), line);
                                this.editor.update(cx, |e, cx| {
                                    if e.section_focused() {
                                        e.focus_section(Some(line), cx);
                                    }
                                    e.select_range(offset..offset, cx);
                                    e.scroll_to_line(line as f32, cx);
                                });
                                this.preview
                                    .update(cx, |p, cx| p.scroll_to_line(line as f32, cx));
                                this.editor.focus_handle(cx).focus(window, cx);
                            }))
                    })),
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
                                .children(matches.into_iter().enumerate().map(|(row_ix, i)| {
                                    let (label, keys, cmd) = COMMANDS[i];
                                    div()
                                        .id(("cmd", i))
                                        .flex()
                                        .justify_between()
                                        .px(px(10.))
                                        .py(px(7.))
                                        .rounded(px(8.))
                                        .cursor_pointer()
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
                                            cmd(this, w, cx);
                                        }))
                                })),
                        ),
                ),
        )
    }

    fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let preview = self.preview.read(cx);
        let pages = preview.page_count();
        let template = self
            .templates
            .iter()
            .find(|tpl| tpl.id == preview.template)
            .map_or(preview.template.clone(), |tpl| tpl.name.clone());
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
            .child(format!(
                "{pages} {}",
                if pages == 1 { "page" } else { "pages" }
            ))
            .child(format!(
                "{} {}",
                thousands(self.words),
                if self.words == 1 { "word" } else { "words" }
            ))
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
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tab = Tab::Design;
                        this.collapsed = false;
                        cx.notify();
                    })),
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
            .child(div().flex_1())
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
        let outline_w = if self.show_outline { 250. } else { 0. };
        let main_w = f32::from(window.viewport_size().width) - outline_w;
        let editor_w = (main_w * self.split).max(280.);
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
            .on_action(cx.listener(|this, _: &Save, w, cx| this.save(w, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, w, cx| this.save_as(w, cx)))
            .on_action(cx.listener(|this, _: &ExportPdf, w, cx| this.export_pdf(w, cx)))
            .on_action(cx.listener(|this, _: &SyncFiles, w, cx| this.sync_files(w, cx)))
            .on_action(cx.listener(|this, _: &RevealInFinder, _, cx| this.reveal(cx)))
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
            .on_action(
                cx.listener(|this, _: &Link, _, cx| this.edit(cx, |e, cx| e.insert_link(cx))),
            )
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
            .on_action(cx.listener(|this, _: &Divider, _, cx| this.insert_block("---", cx)))
            .on_action(cx.listener(|this, _: &InsertPicture, w, cx| this.insert_picture(w, cx)))
            .on_action(cx.listener(|this, _: &InsertTable, _, cx| this.insert_block(TABLE, cx)))
            .on_action(
                cx.listener(|this, _: &InsertEquation, _, cx| this.insert_block(EQUATION, cx)),
            )
            .on_action(cx.listener(|this, _: &InsertFootnote, _, cx| this.insert_footnote(cx)))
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
                    .when(self.show_outline, |d| d.child(self.render_outline(cx)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(px(editor_w))
                            .h_full()
                            .bg(t.surface)
                            .child(self.editor.clone())
                            .children(self.render_find(cx)),
                    )
                    .child(
                        div()
                            .id("splitter")
                            .flex_none()
                            .w(px(7.))
                            .h_full()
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
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .child(self.preview.clone()),
                    ),
            )
            .child(self.render_status(cx))
            .children(self.render_palette(cx))
    }
}

impl Workspace {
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

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned())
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

/// Sets `key: value` in the front matter, adding the front matter if there is none.
fn set_front_matter(text: &str, key: &str, value: &str) -> String {
    let entry = format!("{key}: {value}");
    if let Some(rest) = text.strip_prefix("---\n")
        && let Some(end) = rest
            .find("\n---")
            .map(|i| i + 1)
            .or_else(|| rest.starts_with("---").then_some(0))
    {
        let (meta, tail) = rest.split_at(end);
        let mut lines: Vec<String> = meta.lines().map(str::to_string).collect();
        match lines
            .iter_mut()
            .find(|l| l.split(':').next().is_some_and(|k| k.trim() == key) && !l.starts_with(' '))
        {
            Some(line) => *line = entry,
            None => lines.push(entry),
        }
        return format!("---\n{}\n{tail}", lines.join("\n"));
    }
    format!("---\n{entry}\n---\n\n{text}")
}

/// Edits the editor from `old` to `new` by replacing only the changed middle, so it's one undo step.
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
    editor.update(cx, |e, cx| {
        e.select_range(range, cx);
        e.insert_text(&insert, cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_key_replaced_added_or_created() {
        assert_eq!(
            set_front_matter(
                "---\ntitle: A\ntemplate: classic\n---\n\nBody",
                "template",
                "memo"
            ),
            "---\ntitle: A\ntemplate: memo\n---\n\nBody"
        );
        assert_eq!(
            set_front_matter("---\ntitle: A\n---\nBody", "template", "memo"),
            "---\ntitle: A\ntemplate: memo\n---\nBody"
        );
        assert_eq!(
            set_front_matter("Body", "template", "memo"),
            "---\ntemplate: memo\n---\n\nBody"
        );
    }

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
    }
}
