//! Help: Keyboard Shortcuts (⌥⌘/), Markdown Cheat Sheet, About.

use gpui::{Context, div, prelude::*, px};
use theme::{MONO_FONT, theme};

use super::Workspace;
use crate::ui::{modal, peanut};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Help {
    Shortcuts,
    CheatSheet,
    About,
}

const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "General",
        &[
            ("⇧⌘P", "Command palette"),
            ("⌘P", "Go to a heading"),
            ("⌘,", "Settings"),
            ("⌥⌘/", "Keyboard shortcuts"),
            ("⌃⇥  ⌃⇧⇥", "Next / previous ribbon tab"),
        ],
    ),
    (
        "File",
        &[
            ("⌘N", "New document"),
            ("⇧⌘N", "New window"),
            ("⌘O", "Open"),
            ("⇧⌘O", "Open recent"),
            ("⌘S", "Save"),
            ("⇧⌘S", "Save as"),
            ("⌘E", "Export as PDF"),
            ("⇧⌘E", "Export as Word"),
            ("⌥⌘E", "Export as web page"),
            ("⇧⌘Y", "Sync files"),
            ("⌘W", "Close window"),
        ],
    ),
    (
        "Edit",
        &[
            ("⌘Z  ⇧⌘Z", "Undo / redo"),
            ("⌘F", "Find"),
            ("⌘G  ⇧⌘G", "Next / previous match"),
            ("⇧⌘K", "Delete line"),
            ("⌥↑  ⌥↓", "Move line up / down"),
            ("⇧⌥↑  ⇧⌥↓", "Copy line up / down"),
            ("⌘⌫", "Delete the code block, quote or callout"),
        ],
    ),
    (
        "Selection",
        &[
            ("⌘L", "Select line (again: the next)"),
            ("⌘←  ⌘→", "Previous / next block (⇧ selects)"),
            ("⌘↑  ⌘↓", "Previous / next heading (⇧ selects)"),
        ],
    ),
    (
        "Text",
        &[
            ("⌘B", "Bold"),
            ("⌘I", "Italic"),
            ("⇧⌘X", "Strikethrough"),
            ("⇧⌘H", "Highlight"),
            ("⌘`", "Code"),
            ("⌘K", "Link"),
            ("⌘\\", "Clear formatting"),
        ],
    ),
    (
        "Paragraph",
        &[
            ("⌥⌘0", "Normal text"),
            ("⌥⌘1 – ⌥⌘4", "Heading 1 – 4"),
            ("⇧⌘9", "Quote"),
            ("⇧⌘8", "Bulleted list"),
            ("⇧⌘7", "Numbered list"),
            ("⇥  ⇧⇥", "Indent / outdent"),
        ],
    ),
    (
        "Insert",
        &[
            ("/", "Insert menu (at a line start or after a space)"),
            ("⌥⌘F", "Footnote"),
            ("⌘↩", "Page break"),
        ],
    ),
    (
        "View",
        &[
            ("⇧⌘B", "Outline"),
            ("⌘/", "Markdown"),
            ("⇧⌘F", "Focus on section"),
            ("⌘R", "Preview"),
            ("⌥⌘Y", "Hide all panes / restore"),
            ("⌘=  ⌘-  ⌘0", "Zoom in / out / to fit"),
        ],
    ),
    (
        "Outline",
        &[
            ("⌥⌘O", "Focus the outline (Esc: back)"),
            ("j  k", "Next / previous heading"),
            ("⇧⌘]  ⇧⌘[", "Next / previous top-level section"),
            ("←  →", "Fewer / more heading levels"),
            ("⌥⌘[  ⌥⌘]", "Fold / unfold a heading level"),
            ("↩", "Go to the heading"),
        ],
    ),
];

const CHEAT: &[(&str, &str)] = &[
    (
        "**bold**  *italic*  ~~strike~~",
        "Bold (⌘B), italic (⌘I), strikethrough",
    ),
    ("==highlight==", "Highlighted text (⇧⌘H)"),
    ("`code`", "Code in a sentence"),
    ("# Heading 1   ## Heading 2", "Headings (⌥⌘1 – ⌥⌘4)"),
    ("- item   1. item", "Bulleted and numbered lists; Tab nests"),
    ("> quoted", "A quotation"),
    ("[text](https://…)", "A link"),
    (
        "![Caption](images/a.png){#fig:a width=60% align=left}",
        "A figure with a caption, a name, a size and a position (left or right; centered by default)",
    ),
    (
        "![](images/a.png)\n![](images/b.png)\nFigure: Caption {#fig:c columns=2}",
        "A picture grid: pictures side by side, one per line, sharing the caption on the last line",
    ),
    (
        "Table: Caption {#tbl:b}",
        "A table's caption, on the line after the table",
    ),
    (
        "@fig:a   @tbl:b   @eq:c",
        "Cross-references: become “Figure 1”, “Table 1”, “Equation 1”",
    ),
    (
        "$x^2$   \\$5",
        "LaTeX math in a sentence; \\$ is a dollar sign ($5 or $10 stays text)",
    ),
    (
        "$$ E = mc^2 $$ {#eq:c}",
        "An equation on its own line; a name numbers it",
    ),
    ("Text[^1]   [^1]: The note.", "A footnote"),
    ("[TOC]", "Table of contents"),
    ("\\pagebreak", "Start a new page"),
    ("---", "A divider line"),
];

const DOCS: &str = "https://dustinmichels.github.io/peanut-writer/";
const REPO: &str = "https://github.com/dustinmichels/peanut-writer";

impl Workspace {
    pub(super) fn show_help(&mut self, help: Help, cx: &mut Context<Self>) {
        self.help = Some(help);
        cx.notify();
    }

    pub(super) fn render_help(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let help = self.help?;
        let close = cx.listener(|this, _: &(), _, cx| {
            this.help = None;
            cx.notify();
        });
        let code = |s: &str| {
            div()
                .font_family(MONO_FONT)
                .text_size(px(12.))
                .text_color(t.roast)
                .bg(t.panel)
                .px(px(6.))
                .py(px(2.))
                .rounded(px(5.))
                .child(s.to_string())
        };
        Some(match help {
            Help::Shortcuts => modal(
                "shortcuts",
                "Keyboard Shortcuts",
                close,
                div()
                    .id("shortcut-list")
                    .w(px(760.))
                    .max_h(px(520.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .gap(px(18.))
                    .children(SHORTCUTS.iter().map(|(group, rows)| {
                        div()
                            .w(px(230.))
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(t.quote)
                                    .child(group.to_uppercase()),
                            )
                            .children(rows.iter().map(|(keys, what)| {
                                div()
                                    .flex()
                                    .justify_between()
                                    .gap(px(8.))
                                    .text_size(px(13.))
                                    .child(div().text_color(t.ink).child(*what))
                                    .child(div().flex_none().text_color(t.muted).child(*keys))
                            }))
                    })),
            ),
            Help::CheatSheet => modal(
                "cheatsheet",
                "Markdown Cheat Sheet",
                close,
                div()
                    .id("cheat-list")
                    .w(px(760.))
                    .max_h(px(540.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .mb(px(8.))
                            .text_color(t.quote)
                            .child("Everything on the ribbon is plain text underneath. Type it directly whenever that's quicker."),
                    )
                    .children(CHEAT.iter().map(|(md, what)| {
                        div()
                            .flex()
                            .gap(px(12.))
                            .py(px(7.))
                            .border_b_1()
                            .border_color(t.border)
                            .child(div().w(px(340.)).flex_none().child(code(md)))
                            .child(div().flex_1().child(*what))
                    })),
            ),
            Help::About => modal(
                "about",
                "About PW",
                close,
                div()
                    .w(px(380.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(peanut().w(px(48.)).h(px(70.)))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(t.roast)
                            .child("PW"),
                    )
                    .child(
                        div()
                            .text_color(t.muted)
                            .child(format!("Version {}", env!("CARGO_PKG_VERSION"))),
                    )
                    .child("A friendly writer for documents with figures, tables and cross-references.")
                    .child("Made by Dustin Michels.")
                    .child(
                        div()
                            .flex()
                            .gap(px(14.))
                            .child(link("about-docs", "Documentation", DOCS))
                            .child(link("about-repo", "Source on GitHub", REPO)),
                    ),
            ),
        })
    }
}

fn link(id: &'static str, label: &'static str, url: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .text_color(theme().accent)
        .cursor_pointer()
        .hover(|d| d.underline())
        .child(label)
        .on_click(move |_, _, cx| cx.open_url(url))
}
