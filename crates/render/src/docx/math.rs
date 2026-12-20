//! Word gets LaTeX math as pictures drawn by [`super::Draw::equations`]
//! (Word's own equations would need the LaTeX converted to Office Math), or
//! as its source when it can't be drawn.

use crate::doc::{self, Block, Inline};

use super::Writer;
use super::images::decode_pic;
use super::inline::RunProps;

/// The resolution equations are drawn at.
const MATH_PPI: f64 = 192.0;

fn math_key(tex: &str, display: bool) -> String {
    format!("math\0{display}\0{tex}")
}

impl Writer<'_> {
    /// Draws all the math in `bs`, in one call.
    pub(super) fn draw_math(&mut self, bs: &[Block]) {
        let ms = doc::readable_math_display(bs);
        if ms.is_empty() {
            return;
        }
        let mut pics = self.draw.equations(&ms, self.st.font_size).into_iter();
        for (tex, display) in &ms {
            let p = pics.next().flatten().and_then(decode_pic);
            let key = math_key(tex, *display);
            let i = p.map(|p| {
                self.pics.push(p);
                self.pics.len() - 1
            });
            self.cache.insert(key, i);
        }
    }

    /// `tex` as draw_math drew it; None when it couldn't be.
    fn equation_pic(&self, tex: &str, display: bool) -> Option<usize> {
        self.cache.get(&math_key(tex, display)).copied().flatten()
    }

    /// A drawn formula's size in points, shrunk to fit the text width.
    fn pic_size(&self, p: usize) -> (f64, f64) {
        let pic = &self.pics[p];
        let (mut w, mut h) = (
            pic.px as f64 * 72.0 / MATH_PPI,
            pic.py as f64 * 72.0 / MATH_PPI,
        );
        let max_w = self.avail_w() as f64 / 20.0;
        if w > max_w {
            (w, h) = (max_w, h * max_w / w);
        }
        (w, h)
    }

    /// Math in a line. Its picture's middle is its baseline, so the picture
    /// is lowered by half its height; display math (`$$…$$` in text) is
    /// centered on the line instead, a quarter of the text size above the
    /// baseline (about where a fraction's bar sits).
    pub(super) fn math(&mut self, x: &Inline, mut rp: RunProps) -> String {
        if x.error.is_empty()
            && let Some(p) = self.equation_pic(&x.text, x.display)
        {
            let (w, h) = self.pic_size(p);
            rp.lower = h / 2.0;
            if x.display {
                rp.lower -= self.st.font_size / 4.0;
            }
            return self.drawing_run(p, w, h, &x.text, rp, "");
        }
        rp.code = true;
        self.run(&x.text.replace('\n', " "), rp)
    }

    /// Writes an equation block centered on its line; a numbered one is set
    /// left, with a tab stop centering it and another putting its number,
    /// "(N)", at the right margin, the number bookmarked when labelled, for
    /// REF fields to point at.
    pub(super) fn equation(&mut self, b: &Block) {
        let runs = match self.equation_pic(&b.text, true) {
            Some(p) if b.error.is_empty() => {
                let (w, h) = self.pic_size(p);
                self.drawing_run(p, w, h, &b.text, RunProps::default(), "")
            }
            _ => self.run(
                &b.text,
                RunProps {
                    code: true,
                    ..Default::default()
                },
            ),
        };
        if b.number == 0 {
            let ppr = self.ind("", 0);
            self.para("Equation", &ppr, &runs);
            return;
        }
        let mut sb = format!("<w:r><w:tab/></w:r>{runs}<w:r><w:tab/></w:r>");
        sb.push_str(&self.run("(", RunProps::default()));
        let named = self.place_bookmark(&b.label, &mut sb);
        self.seq(&mut sb, "Equation", b.number);
        if named {
            sb.push_str(&format!(r#"<w:bookmarkEnd w:id="{}"/>"#, self.bookmark_id));
        }
        sb.push_str(&self.run(")", RunProps::default()));
        // Tab stops are measured from the margin, not the indent.
        let ppr = format!(
            r#"<w:tabs><w:tab w:val="center" w:pos="{}"/><w:tab w:val="right" w:pos="{}"/></w:tabs>{}<w:jc w:val="left"/>"#,
            self.indent + self.avail_w() / 2,
            self.text_w - self.right,
            self.ind("", 0)
        );
        self.para("Equation", &ppr, &sb);
    }
}
