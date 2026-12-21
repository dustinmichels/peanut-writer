//! Help: Keyboard Shortcuts (⌥⌘/), Markdown Cheat Sheet, About.

use gpui::{Context, Focusable, KeyDownEvent, Window, div, prelude::*, px};
use theme::{MONO_FONT, theme};

use super::{NextTab, PreviousTab, Workspace, pill};
use crate::ui::{icon, modal, peanut};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Help {
    /// `navigation`: the Navigation tab is shown, not Writing.
    Shortcuts {
        navigation: bool,
    },
    CheatSheet,
    About,
}

type Section = (&'static str, &'static [(&'static str, &'static str)]);

/// Keyboard Shortcuts' Writing tab.
const WRITING: &[Section] = &[
    (
        "Edit",
        &[
            ("⌘Z  ⇧⌘Z", "Undo / redo"),
            ("⌘X  ⌘C  ⌘V", "Cut / copy / paste"),
            ("⌘F", "Find and replace"),
            ("⌘G  ⇧⌘G", "Next / previous match"),
            ("↩  ⇧↩", "Next / previous match (in Find)"),
            ("↩", "Replace (in Replace)"),
            ("⇧⌘K", "Delete line"),
            ("⌥↑  ⌥↓", "Move line up / down"),
            ("⇧⌥↑  ⇧⌥↓", "Copy line up / down"),
            ("⌘⌫", "Delete code block, quote or callout"),
            ("⌥⌫  ⌥⌦", "Delete word before / after"),
            ("⌃H  ⌃D", "Delete character before / after"),
            ("⌘⌦  ⌃K", "Delete to end of line"),
            ("⌃T", "Swap the characters around the cursor"),
            ("⌃O", "Split line"),
        ],
    ),
    (
        "Selection",
        &[
            ("⌘A", "Select all"),
            ("⌘L", "Select line (again: the next)"),
            ("⌘D", "Select next occurrence"),
            ("⌘←  ⌘→", "Start / end of block (⇧ selects)"),
            ("⌘Home  ⌘End", "Start / end of document (⇧ selects)"),
            ("⌥⌘G", "Go to line"),
            ("⌃A  ⌃E", "Start / end of line (⇧ selects)"),
            ("⌃B  ⌃F", "Character left / right (⇧ selects)"),
            ("⌃P  ⌃N", "Line up / down (⇧ selects)"),
            ("⌥V  ⌃V", "Page up / down"),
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
            ("⌘]  ⌘[", "Increase / decrease indent"),
        ],
    ),
    (
        "Insert",
        &[
            ("/", "Insert menu (at a line start or after a space)"),
            ("⌥⌘F", "Footnote"),
            ("⌘↩", "Page break"),
            ("⌃⌘Space", "Emoji and symbols"),
        ],
    ),
];

/// Keyboard Shortcuts' Navigation tab.
const NAVIGATION: &[Section] = &[
    (
        "General",
        &[
            ("⇧⌘P", "Command palette"),
            ("⌘,", "Settings"),
            ("⌥⌘/", "Keyboard shortcuts"),
            ("⌃⇥  ⌃⇧⇥", "Next / previous ribbon tab"),
            ("Esc", "Close a dialog"),
            ("⌘H  ⌥⌘H", "Hide Peanut Writer / hide others"),
            ("⌘M", "Minimize"),
            ("⌃⌘F", "Full screen"),
            ("⌘Q", "Quit"),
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
        "View",
        &[
            ("⌃⌘M", "Markdown"),
            ("⌘R", "Preview"),
            ("⌥⌘Y", "Hide all panes / restore"),
            ("⌘=  ⌘-  ⌘0", "Zoom in / out / to fit"),
        ],
    ),
    (
        "Outline",
        &[
            ("⇧⌘B", "Outline"),
            ("⌥⌘O", "Focus the outline"),
            ("⇧⌘F", "Focus on section"),
            ("⌥⌘[  ⌥⌘]", "Fewer / more heading levels"),
            ("⌘P", "Go to a heading"),
            ("⌘↑  ⌘↓", "Previous / next heading (⇧ selects)"),
            ("J  K", "Next / previous section (in the outline)"),
            (
                "⇧⌘]  ⇧⌘[",
                "Next / previous top-level section (in the outline)",
            ),
            ("←  →", "Fewer / more heading levels (in the outline)"),
            ("↩", "Edit below the heading (in the outline)"),
            ("Esc", "Focus the outline (from the editor)"),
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

pub(super) const DOCS: &str = "https://dustinmichels.github.io/peanut-writer/";
const REPO: &str = "https://github.com/dustinmichels/peanut-writer";
pub(super) const GPUI: &str = "https://www.gpui.rs";

impl Workspace {
    /// Shows `help`, with the keyboard (Esc and ↩ close it; Tab switches the shortcuts' tabs).
    pub(super) fn show_help(&mut self, help: Help, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.help = Some((help, focus));
        cx.notify();
    }

    fn close_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.help = None;
        self.editor.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Keyboard Shortcuts: Writing ⇄ Navigation (with two tabs, either way lands on the other).
    fn switch_shortcuts_tab(&mut self, cx: &mut Context<Self>) {
        if let Some((Help::Shortcuts { navigation }, _)) = &mut self.help {
            *navigation = !*navigation;
            cx.notify();
        }
    }

    pub(super) fn render_help(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = theme();
        let (help, focus) = self.help.as_ref()?;
        let close = cx.listener(|this, _: &(), window, cx| this.close_help(window, cx));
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
        let (id, title, content) = match *help {
            Help::Shortcuts { navigation } => (
                "shortcuts",
                "Keyboard Shortcuts",
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .self_start()
                            .gap(px(4.))
                            .mb(px(14.))
                            .p(px(3.))
                            .rounded(px(10.))
                            .bg(t.panel)
                            .children([(false, "Writing"), (true, "Navigation")].map(
                                |(nav, label)| {
                                    let on = nav == navigation;
                                    div()
                                        .id(label)
                                        .px(px(14.))
                                        .py(px(5.))
                                        .rounded(px(8.))
                                        .cursor_pointer()
                                        .text_color(if on { t.roast } else { t.muted })
                                        .when(on, |d| {
                                            d.bg(t.surface)
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .shadow_sm()
                                        })
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if nav != navigation {
                                                this.switch_shortcuts_tab(cx);
                                            }
                                        }))
                                },
                            )),
                    )
                    .child(
                        // A fixed height, so switching tabs keeps the dialog's size.
                        div().id("shortcut-list").w(px(760.)).h(px(470.)).overflow_y_scroll().child(
                            div().flex().flex_wrap().gap(px(18.)).children(
                                if navigation { NAVIGATION } else { WRITING }.iter().map(|(group, rows)| {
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
                                }),
                            ),
                        ),
                    )
                    .child(
                        div().flex().justify_end().pt(px(14.)).child(
                            pill("shortcuts-done", "check", "Got it", true).on_click(
                                cx.listener(|this, _, window, cx| this.close_help(window, cx)),
                            ),
                        ),
                    )
                    .into_any_element(),
            ),
            Help::CheatSheet => (
                "cheatsheet",
                "Markdown Cheat Sheet",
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
                    }))
                    .into_any_element(),
            ),
            Help::About => (
                "about",
                "About Peanut Writer",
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
                            .child("Peanut Writer"),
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
                            .items_center()
                            .gap(px(5.))
                            .text_color(t.muted)
                            .child(icon("rust").size(px(16.)).text_color(t.roast))
                            .child("Made with Rust, using")
                            .child(link("about-gpui", "GPUI", GPUI)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(14.))
                            .child(link("about-docs", "Documentation", DOCS))
                            .child(link("about-repo", "Source on GitHub", REPO)),
                    )
                    .into_any_element(),
            ),
        };
        Some(modal(
            id,
            title,
            close,
            div()
                .key_context("HelpDialog")
                .track_focus(focus)
                // Tab, ⌃Tab (either with ⇧) switch the shortcuts' tabs, not fields or the ribbon's.
                .on_action(cx.listener(|this, _: &NextTab, _, cx| this.switch_shortcuts_tab(cx)))
                .on_action(
                    cx.listener(|this, _: &PreviousTab, _, cx| this.switch_shortcuts_tab(cx)),
                )
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                    if matches!(e.keystroke.key.as_str(), "escape" | "enter") {
                        this.close_help(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(content),
        ))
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
