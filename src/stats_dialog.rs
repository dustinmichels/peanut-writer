//! Word Stats: the document's words in a few totals, then by section (now, with how each has
//! changed over the backups), over time (the whole document at each backup), and as a word cloud.
//! ⌃Tab / ⌃⇧Tab cycle the tabs.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, Hsla, KeyDownEvent, PathBuilder,
    Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun, Transformation, Window, canvas,
    deferred, div, fill, font, linear_color_stop, linear_gradient, point, prelude::*, px, radians,
    relative, size,
};
use theme::{UI_FONT, theme};

use crate::stats::{self, CLOUD_FONT, Frequency, Placed, Table};
use crate::ui::{icon, modal, tooltip};

pub enum StatsEvent {
    Close,
    /// The word cloud was saved here.
    Saved(PathBuf),
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Sections,
    History,
    Cloud,
}

const TABS: [(Tab, &str); 3] = [
    (Tab::Sections, "Sections"),
    (Tab::History, "History"),
    (Tab::Cloud, "Word Cloud"),
];

/// What a cloud was laid out for: box width and height, seed, word count, words' generation.
type CloudKey = (f32, f32, u32, usize, u64);
/// The cloud as last laid out, and what for.
type CloudCache = Rc<RefCell<Option<(CloudKey, Vec<Placed>)>>>;

pub struct StatsDialog {
    focus: FocusHandle,
    text: String,
    /// (saved, unix ms; text), oldest first.
    backups: Vec<(i64, String)>,
    cloud_png_dir: Option<PathBuf>,
    name: String,
    tab: Tab,
    /// Whether block quotes' words count, in every count here.
    quotes: bool,
    table: Table,
    folded: HashSet<String>,
    /// The sections a cloud can be of, and the one it is of (`None`: the whole document).
    sections: Vec<(String, Range<usize>)>,
    cloud_section: Option<usize>,
    picking: bool,
    count: usize,
    phrases: bool,
    seed: u32,
    freqs: Rc<Vec<Frequency>>,
    freqs_gen: u64,
    /// The cloud as last drawn, which "Save as PNG" saves.
    cloud: CloudCache,
    saving: bool,
    /// What saving did: (message, failed).
    message: Option<(String, bool)>,
    /// The word pointed at, in the cloud (true) or the Most frequent list: the others dim.
    hovered: Option<(String, bool)>,
}

impl EventEmitter<StatsEvent> for StatsDialog {}

impl Focusable for StatsDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl StatsDialog {
    pub fn new(
        text: String,
        backups: Vec<(i64, String)>,
        cloud_png_dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            focus,
            sections: stats::cloud_sections(&text),
            text,
            backups,
            cloud_png_dir,
            name: "Untitled".into(),
            tab: Tab::Sections,
            quotes: true,
            table: Table {
                rows: Vec::new(),
                totals: Vec::new(),
            },
            folded: HashSet::new(),
            cloud_section: None,
            picking: false,
            count: 60,
            phrases: true,
            seed: 1,
            freqs: Rc::default(),
            freqs_gen: 0,
            cloud: Rc::default(),
            saving: false,
            message: None,
            hovered: None,
        };
        this.recount();
        this.refreq();
        this
    }

    /// The document's name, which a saved cloud's file is named after (`Name-words.png`).
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    fn recount(&mut self) {
        let copies: Vec<&str> = self
            .backups
            .iter()
            .map(|(_, t)| t.as_str())
            .chain([self.text.as_str()])
            .collect();
        self.table = stats::table(&copies, self.quotes);
    }

    fn refreq(&mut self) {
        let text = match self.cloud_section.and_then(|i| self.sections.get(i)) {
            Some((_, r)) => &self.text[r.clone()],
            None => &self.text,
        };
        // The cloud is of every word, quoted or not, whatever the tables count.
        self.freqs = Rc::new(stats::word_frequencies(text, self.phrases, true));
        self.freqs_gen += 1;
    }

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "tab" && k.modifiers.control && !k.modifiers.platform && !k.modifiers.alt {
            let i = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
            let step = if k.modifiers.shift { TABS.len() - 1 } else { 1 };
            self.tab = TABS[(i + step) % TABS.len()].0;
            cx.stop_propagation();
            cx.notify();
        } else if k.key == "escape" || k.key == "enter" {
            cx.emit(StatsEvent::Close);
        }
    }

    /// The pointer moved over the cloud onto `word`, or off its words (which leaves a word
    /// pointed at in the list be).
    fn cloud_hover(&mut self, word: Option<String>, cx: &mut Context<Self>) {
        let next = match word {
            Some(w) => Some((w, true)),
            None if self.hovered.as_ref().is_some_and(|h| h.1) => None,
            None => return,
        };
        if next != self.hovered {
            self.hovered = next;
            cx.notify();
        }
    }

    /// Saves the cloud as drawn, at twice its size, on the dialog's background, where the
    /// user picks.
    fn save_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(((w, h, ..), placed)) = self.cloud.borrow().clone() else {
            return;
        };
        let t = theme();
        let src = stats::cloud_typst(
            &placed,
            w,
            h,
            rgb(t.surface),
            &[rgb(t.roast), rgb(t.accent), rgb(t.ink), rgb(t.quote)],
        );
        let dir = self.cloud_png_dir.clone().unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("Downloads")
        });
        let name = format!(
            "{} word cloud.png",
            crate::document::safe_file_name(&self.name)
        );
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = rx.await else {
                return;
            };
            // The panel asked about the name as typed: one given ".png" here may be taken.
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                path.as_mut_os_string().push(".png");
                if path.exists() {
                    let file = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    let Ok(answer) = this.update_in(cx, |_, window, cx| {
                        window.prompt(
                            gpui::PromptLevel::Warning,
                            &format!("“{file}” already exists. Replace it?"),
                            Some("Replacing it overwrites its contents."),
                            &["Replace", "Cancel"],
                            cx,
                        )
                    }) else {
                        return;
                    };
                    if answer.await != Ok(0) {
                        return;
                    }
                }
            }
            this.update(cx, |this, cx| {
                this.saving = true;
                this.message = None;
                cx.notify();
            })
            .ok();
            let to = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let png = render::typst_png(&src, 2.0)?;
                    crate::atomicfile::write(&to, &png).map_err(|e| e.to_string())
                })
                .await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(()) => cx.emit(StatsEvent::Saved(path)),
                    Err(e) => {
                        this.message = Some((format!("Couldn't save the word cloud: {e}"), true))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn tiles(&self) -> impl IntoElement {
        let t = theme();
        let totals = &self.table.totals;
        let words = totals.last().copied().unwrap_or(0);
        let sections = self
            .table
            .rows
            .iter()
            .filter(|r| r.level > 0 && !r.gone)
            .count();
        let change = match self.backups.first() {
            Some((saved, _)) => {
                let d = words as i64 - totals[0] as i64;
                (
                    stats::signed(d),
                    format!("since {}", stats::when(*saved)),
                    d.signum(),
                )
            }
            None => ("—".into(), "no backups yet".into(), 0),
        };
        let tiles = [
            (stats::thousands(words), "words".to_string(), 0),
            (sections.to_string(), "sections".into(), 0),
            (
                format!("{} min", stats::reading_minutes(words)),
                "reading time".into(),
                0,
            ),
            change,
        ];
        div()
            .flex()
            .gap(px(12.))
            .children(tiles.into_iter().map(move |(value, label, trend)| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(16.))
                    .py(px(14.))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(t.border)
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(t.panel, 0.),
                        linear_color_stop(t.surface, 1.),
                    ))
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(trend_color(trend, t.roast))
                            .child(value),
                    )
                    .child(div().text_size(px(12.)).text_color(t.muted).child(label))
            }))
    }

    fn sections_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let rows = &self.table.rows;
        let has_backups = !self.backups.is_empty();
        let top = rows.iter().filter(|r| r.level > 0).map(|r| r.level).min();
        let now = |r: &stats::Row| r.counts.last().copied().flatten().unwrap_or(0);
        let most = rows.iter().map(now).max().unwrap_or(0).max(1);
        let head = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(8.))
            .py(px(6.))
            .text_size(px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.quote)
            .child(div().w(px(260.)).child("Section"))
            .child(div().flex_1())
            .when(has_backups, |d| d.child(num(100.).child("Trend")))
            .child(num(64.).child("Words"))
            .when(has_backups, |d| {
                d.child(
                    num(64.)
                        .id("change-head")
                        .child("Change")
                        .tooltip(tooltip("Now against the oldest backup")),
                )
            });
        let list = stats::shown(rows, &self.folded)
            .into_iter()
            .map(|(i, parent)| {
                let r = &rows[i];
                let minor = top.is_some_and(|top| r.level > top);
                let indent = top.map_or(0, |top| r.level.saturating_sub(top)) as f32 * 16.;
                let open = !self.folded.contains(&r.key);
                let key = r.key.clone();
                let fold = div().w(px(18.)).flex_none().when(parent, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("fold-{i}")))
                            .cursor_pointer()
                            .child(icon("chevron-down").size(px(14.)).text_color(t.muted).when(
                                !open,
                                |s| {
                                    s.with_transformation(Transformation::rotate(radians(
                                        -std::f32::consts::FRAC_PI_2,
                                    )))
                                },
                            ))
                            .tooltip(tooltip(if open {
                                "Hide subsections"
                            } else {
                                "Show subsections"
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.folded.remove(&key) {
                                    this.folded.insert(key.clone());
                                }
                                cx.notify();
                            })),
                    )
                });
                let d = stats::delta(&r.counts);
                div()
                    .id(SharedString::from(format!("row-{i}")))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .hover(|s| s.bg(t.hover))
                    .when(r.gone, |d| d.text_color(t.muted))
                    .child(
                        div()
                            .w(px(260.))
                            .pl(px(indent))
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(!minor, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                            .child(fold)
                            .child(section_title(r))
                            .when(r.gone, |d| {
                                d.child(
                                    div()
                                        .ml(px(6.))
                                        .text_size(px(11.))
                                        .font_weight(gpui::FontWeight::NORMAL)
                                        .child("removed"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(10.))
                            .rounded(px(5.))
                            .bg(t.panel)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(now(r) as f32 / most as f32))
                                    .rounded(px(5.))
                                    .bg(linear_gradient(
                                        90.,
                                        linear_color_stop(t.roast, 0.),
                                        linear_color_stop(t.accent, 1.),
                                    )),
                            ),
                    )
                    .when(has_backups, |row| row.child(sparkline(&r.counts, t.accent)))
                    .child(num(64.).child(if r.gone {
                        "—".into()
                    } else {
                        now(r).to_string()
                    }))
                    .when(has_backups, |row| {
                        row.child(
                            num(64.)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(trend_color(d.signum(), t.ink))
                                .child(stats::signed(d)),
                        )
                    })
            });
        div().flex().flex_col().child(head).children(list)
    }

    fn history_tab(&self) -> impl IntoElement {
        let t = theme();
        if self.backups.is_empty() {
            return div()
                .text_color(t.muted)
                .child(
                    "No backups yet: once the document has been backed up, its growth shows here.",
                )
                .into_any_element();
        }
        let labels: Vec<String> = self
            .backups
            .iter()
            .map(|(saved, _)| stats::when(*saved))
            .chain(["Now".to_string()])
            .collect();
        let cell = |w: f32| {
            div()
                .w(px(w))
                .flex_none()
                .px(px(6.))
                .py(px(4.))
                .border_b_1()
                .border_color(t.border)
                .whitespace_nowrap()
        };
        let num_cell = || cell(110.).flex().justify_end();
        let header = div()
            .flex()
            .text_size(px(12.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(t.quote)
            .child(cell(220.).child("Section"))
            .children(labels.iter().map(|l| num_cell().child(l.clone())));
        let top = self
            .table
            .rows
            .iter()
            .filter(|r| r.level > 0)
            .map(|r| r.level)
            .min();
        let body =
            stats::shown(&self.table.rows, &self.folded)
                .into_iter()
                .map(|(i, _)| {
                    let r = &self.table.rows[i];
                    let indent = top.map_or(0, |top| r.level.saturating_sub(top)) as f32 * 16.;
                    div()
                        .flex()
                        .when(r.gone, |d| d.text_color(t.muted))
                        .child(cell(220.).pl(px(6. + indent)).child(section_title(r)))
                        .children(r.counts.iter().map(|c| {
                            num_cell().child(c.map_or("—".to_string(), |c| c.to_string()))
                        }))
                });
        let footer = div()
            .flex()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(cell(220.).border_b_0().child("Total"))
            .children(
                self.table
                    .totals
                    .iter()
                    .map(|n| num_cell().border_b_0().child(n.to_string())),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(history_chart(self.table.totals.clone(), labels))
            .child(
                div().id("history-table").overflow_x_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .child(header)
                        .children(body)
                        .child(footer),
                ),
            )
            .into_any_element()
    }

    fn cloud_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let label = match self.cloud_section.and_then(|i| self.sections.get(i)) {
            Some((l, _)) => l.trim_start_matches('\u{2003}').to_string(),
            None => "Whole document".into(),
        };
        let option = |id: usize, text: String, on: bool| {
            div()
                .id(SharedString::from(format!("cloud-section-{id}")))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .when(on, |d| d.bg(t.active).text_color(t.roast))
                .child(text)
        };
        let picker = div()
            .relative()
            .child(
                control_button("cloud-section", "chevron-down", &label)
                    .max_w(px(280.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picking = !this.picking;
                        cx.notify();
                    })),
            )
            .when(self.picking, |d| {
                let choose = |i: Option<usize>| {
                    cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx| {
                            this.cloud_section = i;
                            this.picking = false;
                            this.refreq();
                            cx.notify();
                        },
                    )
                };
                d.child(deferred(
                    div()
                        .id("cloud-sections")
                        .absolute()
                        .top(px(32.))
                        .left_0()
                        .w(px(320.))
                        .max_h(px(320.))
                        .overflow_y_scroll()
                        .p(px(4.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.surface)
                        .shadow_lg()
                        .occlude()
                        .child(
                            option(
                                usize::MAX,
                                "Whole document".into(),
                                self.cloud_section.is_none(),
                            )
                            .on_click(choose(None)),
                        )
                        .children(self.sections.iter().enumerate().map(|(i, (l, _))| {
                            option(i, l.clone(), self.cloud_section == Some(i))
                                .on_click(choose(Some(i)))
                        })),
                ))
            });
        let step = |id: &'static str, name: &'static str, by: isize| {
            control_button(id, name, "").on_click(cx.listener(move |this, _, _, cx| {
                this.count = this.count.saturating_add_signed(by * 5).clamp(10, 100);
                cx.notify();
            }))
        };
        let controls = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(picker)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child("Words")
                    .child(step("cloud-fewer", "minus", -1))
                    .child(
                        div()
                            .w(px(26.))
                            .flex()
                            .justify_center()
                            .text_color(t.muted)
                            .child(self.count.to_string()),
                    )
                    .child(step("cloud-more", "plus", 1)),
            )
            .child(
                checkbox("cloud-phrases", "Phrases", self.phrases).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.phrases = !this.phrases;
                        this.refreq();
                        cx.notify();
                    },
                )),
            )
            .child(div().flex_1())
            .child(
                control_button("cloud-shuffle", "refresh-cw", "Shuffle")
                    .tooltip(tooltip("Shuffle: lay the words out again"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.seed += 1;
                        cx.notify();
                    })),
            )
            .child(
                control_button(
                    "cloud-save",
                    "image",
                    if self.saving {
                        "Saving…"
                    } else {
                        "Save as PNG"
                    },
                )
                .tooltip(tooltip("Save as PNG: save the cloud as a picture"))
                .when(self.freqs.is_empty() || self.saving, |d| d.opacity(0.5))
                .when(!self.freqs.is_empty() && !self.saving, |d| {
                    d.on_click(cx.listener(|this, _, w, cx| this.save_png(w, cx)))
                }),
            );
        let colors = [t.roast, t.accent, t.ink, t.quote];
        let top: Vec<Frequency> = self.freqs.iter().take(15).cloned().collect();
        let hovered = self.hovered.as_ref().map(|(w, _)| w.clone());
        // A word pointed at in the cloud is named, with its count, under it.
        let tip = self.hovered.as_ref().filter(|h| h.1).and_then(|(word, _)| {
            let c = self.cloud.borrow();
            let ((w, h, ..), placed) = c.as_ref()?;
            let p = placed.iter().find(|p| &p.text == word)?;
            Some(
                div()
                    .absolute()
                    .left(px(w / 2. + p.x))
                    .top(px(h / 2. + p.y + p.size * 0.2 + 6.))
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(5.))
                    .bg(t.shell)
                    .text_color(t.surface)
                    .text_size(px(11.5))
                    .whitespace_nowrap()
                    .child(format!("{} ({}×)", p.text, p.value)),
            )
        });
        let peak = top.first().map_or(1, |w| w.value) as f32;
        let cloud = div()
            .relative()
            .flex_1()
            .min_h(px(300.))
            .rounded(px(14.))
            .border_1()
            .border_color(t.border)
            .bg(t.surface)
            .overflow_hidden()
            .child(if self.freqs.is_empty() {
                div()
                    .p(px(20.))
                    .text_color(t.muted)
                    .child("No words to show.")
                    .into_any_element()
            } else {
                let view = cx.entity().downgrade();
                cloud_canvas(
                    self.freqs.clone(),
                    (self.seed, self.count, self.freqs_gen),
                    self.cloud.clone(),
                    colors,
                    hovered.clone(),
                    Rc::new(move |word, cx| {
                        view.update(cx, |this, cx| this.cloud_hover(word, cx)).ok();
                    }),
                )
                .size_full()
                .into_any_element()
            })
            .children(tip);
        let aside = div()
            .id("cloud-top")
            .w(px(240.))
            .flex_none()
            .overflow_y_scroll()
            .child(
                div()
                    .mb(px(8.))
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(t.quote)
                    .child("MOST FREQUENT"),
            )
            .children(top.into_iter().enumerate().map(|(i, w)| {
                let on = hovered.as_ref() == Some(&w.text);
                let word = w.text.clone();
                div()
                    .id(("cloud-top-word", i))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(6.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .when(on, |d| d.bg(t.hover))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.hovered = Some((word.clone(), false));
                        } else if this.hovered.as_ref().is_some_and(|h| h.0 == word && !h.1) {
                            this.hovered = None;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(w.text),
                            )
                            .child(div().text_color(t.muted).child(w.value.to_string())),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w(relative(w.value as f32 / peak))
                            .rounded(px(2.))
                            .bg(colors[i % colors.len()])
                            .opacity(0.8),
                    )
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(controls)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(14.))
                    .child(cloud)
                    .child(aside),
            )
            .when_some(self.message.clone(), |d, (m, failed)| {
                d.child(
                    div()
                        .text_color(if failed { t.danger } else { t.muted })
                        .child(m),
                )
            })
    }
}

impl Render for StatsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme();
        let vp = window.viewport_size();
        // The modal sits 90px down, with its title bar and padding.
        let w = (vp.width.as_f32() - 72.).min(1180.);
        let h = (vp.height.as_f32() - 90. - 30. - 44. - 32.).max(320.);
        let tabs = div()
            .flex()
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(10.))
            .bg(t.panel)
            .children(TABS.iter().map(|&(tab, label)| {
                let on = self.tab == tab;
                div()
                    .id(label)
                    .px(px(14.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_color(t.muted)
                    .when(on, |d| {
                        d.bg(t.surface)
                            .text_color(t.roast)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .shadow_sm()
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = tab;
                        cx.notify();
                    }))
            }));
        // The cloud counts every word: the choice isn't offered there.
        let quotes = (self.tab != Tab::Cloud).then(|| {
            checkbox("stats-quotes", "Include quotes", self.quotes)
                .tooltip(tooltip("Count the words of block quotes and callouts"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.quotes = !this.quotes;
                    this.recount();
                    cx.notify();
                }))
        });
        let panel = match self.tab {
            Tab::Sections => self.sections_tab(cx).into_any_element(),
            Tab::History => self.history_tab().into_any_element(),
            Tab::Cloud => self.cloud_tab(cx).into_any_element(),
        };
        let panel = if self.tab == Tab::Cloud {
            div().flex_1().min_h_0().child(panel).into_any_element()
        } else {
            div()
                .id("stats-panel")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(panel)
                .into_any_element()
        };
        modal(
            "stats",
            "Word Stats",
            cx.listener(|_, _: &(), _, cx| cx.emit(StatsEvent::Close)),
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key_down))
                .w(px(w))
                .h(px(h))
                .flex()
                .flex_col()
                .gap(px(14.))
                .font_family(UI_FONT)
                .child(self.tiles())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(tabs)
                        .children(quotes),
                )
                .child(panel)
                .child(
                    div().flex().justify_end().child(
                        div()
                            .id("stats-done")
                            .px(px(16.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .bg(t.accent)
                            .text_color(gpui::white())
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .child("Done")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(StatsEvent::Close))),
                    ),
                ),
        )
    }
}

fn rgb(c: Hsla) -> [u8; 3] {
    let c = c.to_rgb();
    [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8)
}

fn trend_color(trend: i64, otherwise: Hsla) -> Hsla {
    match trend {
        1 => theme().accent,
        -1 => theme().danger,
        _ => otherwise,
    }
}

/// A right-aligned number column.
fn num(w: f32) -> gpui::Div {
    div().w(px(w)).flex_none().flex().justify_end()
}

fn section_title(r: &stats::Row) -> gpui::AnyElement {
    match (r.level, r.title.as_str()) {
        (0, _) => div()
            .italic()
            .child("Before the first heading")
            .into_any_element(),
        (_, "") => div().child("Untitled heading").into_any_element(),
        (_, t) => div().child(t.to_string()).into_any_element(),
    }
}

fn checkbox(id: &'static str, label: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_color(t.muted)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.))
                .rounded(px(4.))
                .border_1()
                .border_color(if on { t.accent } else { t.border_strong })
                .when(on, |d| {
                    d.bg(t.accent)
                        .child(icon("check").size(px(12.)).text_color(gpui::white()))
                }),
        )
        .child(label)
}

fn control_button(id: &'static str, icon_name: &str, label: &str) -> gpui::Stateful<gpui::Div> {
    let t = theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.))
        .h(px(28.))
        .px(px(8.))
        .rounded(px(7.))
        .border_1()
        .border_color(t.border)
        .bg(t.field)
        .cursor_pointer()
        .hover(|s| s.bg(t.hover))
        .child(icon(icon_name).size(px(14.)))
        .when(!label.is_empty(), |d| {
            d.child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label.to_string()),
            )
        })
}

fn shape(
    window: &Window,
    text: &str,
    size: f32,
    color: Hsla,
    bold: bool,
    family: &'static str,
) -> ShapedLine {
    let f = if bold {
        font(family).bold()
    } else {
        font(family)
    };
    let run = TextRun {
        len: text.len(),
        font: f,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_string().into(), px(size), &[run], None)
}

/// Paints `line` with its baseline at `y`, `align` of its width (0 left, 0.5 middle, 1 right) at `x`.
fn paint_line(
    line: &ShapedLine,
    x: Pixels,
    y: Pixels,
    align: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = point(x - line.width * align, y - line.ascent);
    line.paint(
        origin,
        line.ascent + line.descent,
        TextAlign::Left,
        None,
        window,
        cx,
    )
    .ok();
}

/// A section's words at each backup and now (missing counts as none), as a line.
fn sparkline(counts: &[Option<usize>], color: Hsla) -> impl IntoElement {
    let vs: Vec<f32> = counts.iter().map(|c| c.unwrap_or(0) as f32).collect();
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let hi = vs.iter().copied().fold(1., f32::max);
            let n = (vs.len().max(2) - 1) as f32;
            let pts: Vec<Point<Pixels>> = vs
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    point(
                        b.origin.x + b.size.width * (i as f32 / n),
                        b.origin.y + b.size.height * ((22. - 20. * v / hi) / 24.),
                    )
                })
                .collect();
            stroke(&pts, 1.8, color, window);
        },
    )
    .w(px(100.))
    .h(px(24.))
    .flex_none()
}

fn stroke(pts: &[Point<Pixels>], width: f32, color: Hsla, window: &mut Window) {
    let mut p = PathBuilder::stroke(px(width));
    p.add_polygon(pts, false);
    if let Ok(path) = p.build() {
        window.paint_path(path, color);
    }
}

/// The document's words at each backup and now: gridlines labelled, the area under the line
/// shaded, each point labelled with its count and when.
fn history_chart(totals: Vec<usize>, labels: Vec<String>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            let t = theme();
            let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
            let (pl, pr, pt, pb) = (48., 24., 24., 34.);
            let (lo, hi) = stats::chart_range(&totals);
            let o = b.origin;
            let n = (totals.len().max(2) - 1) as f32;
            let x = |i: usize| o.x + px(pl + (w - pl - pr) * i as f32 / n);
            let y = |v: f64| o.y + px(pt + (h - pt - pb) * ((hi - v) / (hi - lo)) as f32);
            for i in 0..4 {
                let v = (lo + (hi - lo) * i as f64 / 3.).round();
                let gy = y(v);
                let mut p = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(4.)]);
                p.move_to(point(o.x + px(pl), gy));
                p.line_to(point(o.x + px(w - pr), gy));
                if let Ok(path) = p.build() {
                    window.paint_path(path, t.border);
                }
                let label = shape(window, &v.to_string(), 11., t.muted, false, UI_FONT);
                paint_line(&label, o.x + px(pl - 8.), gy + px(4.), 1., window, cx);
            }
            let pts: Vec<Point<Pixels>> = totals
                .iter()
                .enumerate()
                .map(|(i, &v)| point(x(i), y(v as f64)))
                .collect();
            let base = o.y + px(h - pb);
            let mut area = PathBuilder::fill();
            area.move_to(point(pts[0].x, base));
            for p in &pts {
                area.line_to(*p);
            }
            area.line_to(point(pts[pts.len() - 1].x, base));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        180.,
                        linear_color_stop(t.accent.opacity(0.35), 0.),
                        linear_color_stop(t.accent.opacity(0.), 1.),
                    ),
                );
            }
            stroke(&pts, 2.5, t.accent, window);
            for (i, p) in pts.iter().enumerate() {
                let dot = |r: f32| {
                    Bounds::new(
                        point(p.x - px(r), p.y - px(r)),
                        size(px(2. * r), px(2. * r)),
                    )
                };
                window.paint_quad(fill(dot(5.75), t.roast).corner_radii(px(5.75)));
                window.paint_quad(fill(dot(3.25), t.surface).corner_radii(px(3.25)));
                let v = shape(window, &totals[i].to_string(), 11., t.roast, true, UI_FONT);
                paint_line(&v, p.x, p.y - px(11.), 0.5, window, cx);
                let l = shape(window, &labels[i], 11., t.muted, false, UI_FONT);
                paint_line(&l, p.x, o.y + px(h - 10.), 0.5, window, cx);
            }
        },
    )
    .w_full()
    .h(px(240.))
}

type OnHover = Rc<dyn Fn(Option<String>, &mut App)>;

/// The cloud, laid out to fill its box (again when the box, seed, count or words change), drawn
/// in `colors` by turns; `cache` keeps the layout for saving. While `hovered` names one of its
/// words the others dim; `on_hover` hears of the word the pointer moves onto, or None off them.
fn cloud_canvas(
    freqs: Rc<Vec<Frequency>>,
    (seed, count, generation): (u32, usize, u64),
    cache: CloudCache,
    colors: [Hsla; 4],
    hovered: Option<String>,
    on_hover: OnHover,
) -> gpui::Canvas<Vec<Placed>> {
    canvas(
        move |b, window, _| {
            let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
            let key = (w, h, seed, count, generation);
            let mut c = cache.borrow_mut();
            if c.as_ref().is_none_or(|(k, _)| *k != key) {
                let words = &freqs[..count.min(freqs.len())];
                // Ink by the font's advance; ascenders' and descenders' heights by eye.
                let placed = stats::layout_cloud(words, w, h, seed, |text, size| {
                    let half = shape(window, text, size, colors[0], true, CLOUD_FONT)
                        .width
                        .as_f32()
                        / 2.;
                    (half, half, size * 0.72, size * 0.2)
                });
                *c = Some((key, placed));
            }
            c.as_ref().map(|(_, p)| p.clone()).unwrap_or_default()
        },
        move |b, placed, window, cx| {
            let center = b.center();
            let mut boxes = Vec::with_capacity(placed.len());
            for (i, p) in placed.iter().enumerate() {
                let dim = hovered.as_ref().is_some_and(|h| *h != p.text);
                let color = colors[i % colors.len()];
                let line = shape(
                    window,
                    &p.text,
                    p.size,
                    if dim { color.opacity(0.7) } else { color },
                    true,
                    CLOUD_FONT,
                );
                let (x, y) = (center.x + px(p.x), center.y + px(p.y));
                let half = line.width / 2.;
                boxes.push((
                    p.text.clone(),
                    Bounds::from_corners(
                        point(x - half, y - px(p.size * 0.72)),
                        point(x + half, y + px(p.size * 0.2)),
                    ),
                ));
                paint_line(&line, x, y, 0.5, window, cx);
            }
            window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Bubble {
                    return;
                }
                let hit = boxes
                    .iter()
                    .find(|(_, r)| b.contains(&e.position) && r.contains(&e.position))
                    .map(|(w, _)| w.clone());
                on_hover(hit, cx);
            });
        },
    )
}
