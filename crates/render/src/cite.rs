//! Citations and the reference list as text, for Word, the web page and the
//! editor, which can't run Typst's bibliography (a port of the original's
//! render/cite.go).

use typst_html::{HtmlElement, HtmlNode};

use crate::doc::{self, Block, Document, Inline};
use crate::{Engine, typst_string};

/// A document's citations and reference list as its citation style writes
/// them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Citations {
    /// Each citation's text, in document order (as `doc::walk` meets the
    /// cite inlines). A source the references lack is its key in brackets,
    /// `[key?]`, as the PDF has it.
    pub cites: Vec<Vec<Inline>>,
    /// The reference list's entries, in order; none when it isn't shown.
    pub entries: Vec<Vec<Inline>>,
}

impl Citations {
    /// Puts the text into `d`: each citation's children, and a paragraph per
    /// entry as the shown reference list's children.
    pub fn apply(self, d: &mut Document) {
        let mut cites = self.cites.into_iter();
        let mut entries = Some(self.entries);
        doc::walk(
            &mut d.blocks,
            &mut |b| {
                if b.ty == doc::BIBLIOGRAPHY
                    && !b.text.is_empty()
                    && let Some(es) = entries.take()
                {
                    b.children = es
                        .into_iter()
                        .map(|inlines| Block {
                            ty: doc::PARAGRAPH,
                            inlines,
                            ..Default::default()
                        })
                        .collect();
                }
            },
            &mut |x| {
                if x.ty == doc::CITE {
                    x.children = cites.next().unwrap_or_default();
                }
            },
        );
    }
}

fn text(s: &str) -> Inline {
    Inline {
        ty: doc::TEXT,
        text: s.into(),
        ..Default::default()
    }
}

impl Engine {
    /// Writes `d`'s citations and reference list as its style has them.
    /// Typst writes them, as it does for the PDF, so all agree: from a
    /// document of only the citations, a paragraph each, and the list,
    /// compiled to HTML. `d` has had its bibliography resolved (its sources'
    /// file set as refs.bib, see `use_bib`).
    pub fn citations(&mut self, d: &Document) -> Result<Citations, String> {
        let mut groups: Vec<Vec<doc::Cite>> = Vec::new();
        let mut style: Option<String> = None;
        doc::walk(
            &mut d.blocks.clone(),
            &mut |b| {
                if b.ty == doc::BIBLIOGRAPHY && !b.text.is_empty() && style.is_none() {
                    style = Some(b.text.clone());
                }
            },
            &mut |x| {
                if x.ty == doc::CITE {
                    groups.push(std::mem::take(&mut x.cites));
                }
            },
        );
        // The groups citing a known source, by index, in src's order.
        let mut formatted = Vec::new();
        let mut src = String::new();
        if style.is_some() {
            for (i, g) in groups.iter().enumerate() {
                if g.iter().all(|c| c.missing) {
                    continue;
                }
                formatted.push(i);
                for c in g.iter().filter(|c| !c.missing) {
                    // Typst's year form is bare ("2019"); Pandoc's `[-@key]` reads "(2019)".
                    let year = c.form == "year";
                    if year {
                        src.push('(');
                    }
                    src.push_str(&format!("#cite(label({})", typst_string(&c.key)));
                    if !c.form.is_empty() {
                        src.push_str(&format!(", form: {}", typst_string(c.form)));
                    }
                    if !c.locator.is_empty() {
                        src.push_str(&format!(", supplement: {}", typst_string(&c.locator)));
                    }
                    src.push(')');
                    if year {
                        src.push(')');
                    }
                }
                src.push_str("\n\n");
            }
        }
        let mut out = Citations {
            cites: vec![Vec::new(); groups.len()],
            entries: Vec::new(),
        };
        if let (Some(style), false) = (&style, formatted.is_empty()) {
            src.push_str(&format!(
                "#bibliography(\"refs.bib\", title: none, style: {})\n",
                typst_string(style)
            ));
            let html = self.world.compile_html(&src).map_err(|e| {
                let why: Vec<String> = e.iter().map(|d| d.message.to_string()).collect();
                format!("formatting citations: {}", why.join("\n"))
            })?;
            let (paras, entries) = read_citations(html.root());
            if paras.len() != formatted.len() {
                return Err(format!(
                    "formatting citations: Typst wrote {} of {}",
                    paras.len(),
                    formatted.len()
                ));
            }
            for (i, p) in formatted.into_iter().zip(paras) {
                out.cites[i] = p;
            }
            out.entries = entries;
        }
        for (g, x) in groups.iter().zip(&mut out.cites) {
            for c in g.iter().filter(|c| c.missing) {
                if !x.is_empty() {
                    x.push(text(" "));
                }
                x.push(text(&format!("[{}?]", c.key)));
            }
        }
        Ok(out)
    }
}

/// Typst's HTML of citations and a reference list: the text of each
/// paragraph (a citation) and of each list item (an entry), italic and bold
/// kept.
fn read_citations(root: &HtmlElement) -> (Vec<Vec<Inline>>, Vec<Vec<Inline>>) {
    fn find(el: &HtmlElement, paras: &mut Vec<Vec<Inline>>, entries: &mut Vec<Vec<Inline>>) {
        for n in &el.children {
            if let HtmlNode::Element(e) = n {
                match &*e.tag.resolve() {
                    "p" => paras.push(runs(e)),
                    "li" => entries.push(runs(e)),
                    _ => find(e, paras, entries),
                }
            }
        }
    }
    let (mut paras, mut entries) = (Vec::new(), Vec::new());
    find(root, &mut paras, &mut entries);
    (paras, entries)
}

/// Adds x to xs, joined to text before it: Typst splits text at every
/// styled span, and Word would get a run for each piece.
fn push(xs: &mut Vec<Inline>, x: Inline) {
    match xs.last_mut() {
        Some(last) if last.ty == doc::TEXT && x.ty == doc::TEXT => last.text.push_str(&x.text),
        _ => xs.push(x),
    }
}

/// An element's inlines.
fn runs(el: &HtmlElement) -> Vec<Inline> {
    let mut out = Vec::new();
    for n in &el.children {
        match n {
            HtmlNode::Text(t, _) => push(&mut out, text(t)),
            HtmlNode::Element(e) => {
                let kids = runs(e);
                match &*e.tag.resolve() {
                    "em" | "i" => out.push(Inline {
                        ty: doc::EMPH,
                        children: kids,
                        ..Default::default()
                    }),
                    "strong" | "b" => out.push(Inline {
                        ty: doc::STRONG,
                        children: kids,
                        ..Default::default()
                    }),
                    _ => kids.into_iter().for_each(|k| push(&mut out, k)),
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIB: &str = "@article{smith2020, title={Peanuts}, author={Smith, Jo and Doe, Al}, date={2020}, journaltitle={Nut Journal}}
@book{lee2019, title={Shells}, author={Lee, Ann}, date={2019}, publisher={Acme}}
@book{unused, title={Never Cited}, author={Nobody, N}, date={2001}}
";

    /// Word and the web page show citations as Typst writes them for the
    /// PDF: grouped, with locators, in the style front matter names, unknown
    /// sources as their key.
    #[test]
    fn citations_as_the_style_writes_them() {
        let dir = std::env::temp_dir().join(format!("pw-cite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bib = dir.join("Doc.bib");
        std::fs::write(&bib, BIB).unwrap();
        let mut engine = Engine::new();
        let cases: [(&str, [&str; 3], &[&str]); 2] = [
            (
                "",
                [
                    "(Smith & Doe, 2020, p. 4)",
                    "(Lee, 2019; Smith & Doe, 2020)",
                    "[nope?]",
                ],
                &[
                    "Lee, A. (2019). Shells. Acme.",
                    "Smith, J., & Doe, A. (2020). Peanuts. Nut Journal.",
                ],
            ),
            (
                "ieee",
                ["[1, p. 4]", "[1], [2]", "[nope?]"],
                &[
                    "[1] J. Smith and A. Doe, “Peanuts,” Nut Journal, 2020.",
                    "[2] A. Lee, Shells. Acme, 2019.",
                ],
            ),
        ];
        for (style, want_cites, want_list) in cases {
            let req = crate::Request {
                markdown: format!(
                    "---\ncitation-style: {style}\n---\n\nAs shown [@smith2020, p. 4]. Both [@lee2019; @smith2020]. Lost [@nope].\n"
                ),
                bibliography: Some(bib.clone()),
                ..Default::default()
            };
            let mut d = doc::parse(&req.markdown, None);
            engine.use_bib(&req, &mut d);
            let c = engine
                .citations(&d)
                .unwrap_or_else(|e| panic!("{style:?}: {e}"));
            let cites: Vec<String> = c.cites.iter().map(|x| doc::plain_text(x)).collect();
            let list: Vec<String> = c.entries.iter().map(|x| doc::plain_text(x)).collect();
            assert_eq!(cites, want_cites, "{style:?}");
            assert_eq!(list, want_list, "{style:?}");

            c.apply(&mut d);
            let mut shown = Vec::new();
            doc::walk(
                &mut d.blocks,
                &mut |b| {
                    if b.ty == doc::BIBLIOGRAPHY {
                        shown.extend(b.children.iter().map(|e| doc::plain_text(&e.inlines)));
                    }
                },
                &mut |_| {},
            );
            assert_eq!(shown, want_list, "{style:?}: the list in the document");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
