//! A sample of each citation style, as Typst writes it, for the style dialog.

use crate::{Citations, Engine, doc};

/// The sources the samples cite.
const SAMPLE_BIB: &str = "@article{smith2020, author = {Smith, Jane and Doe, John}, title = {The Peanut Genome}, journaltitle = {Nut Science}, volume = {7}, number = {2}, pages = {10--20}, date = {2020}}
@book{lee2019, author = {Lee, Kim}, title = {Shells and Their Makers}, publisher = {Acorn Press}, location = {London}, date = {2019}}
";

impl Engine {
    /// How `style` (one of `doc::STYLES`) writes two citations, `[@smith2020, p. 4]` and
    /// `[@lee2019]`, and the reference list they make.
    pub fn style_sample(&mut self, style: &str) -> Result<Citations, String> {
        self.world
            .set_file("refs.bib", SAMPLE_BIB.as_bytes().to_vec());
        let md = format!(
            "---\ncitation-style: {style}\n---\n\nAs shown [@smith2020, p. 4], and before [@lee2019].\n"
        );
        let mut d = doc::parse(&md, None);
        doc::use_bibliography(&mut d, Some(SAMPLE_BIB.as_bytes()));
        self.citations(&d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_a_sample() {
        let mut e = Engine::new();
        for s in doc::STYLES {
            let c = e.style_sample(s).unwrap();
            assert_eq!(c.cites.len(), 2, "{s}");
            assert_eq!(c.entries.len(), 2, "{s}");
        }
        let apa = e.style_sample("apa").unwrap();
        assert_eq!(doc::plain_text(&apa.cites[0]), "(Smith & Doe, 2020, p. 4)");
    }

    #[test]
    fn narrative_and_year_citations() {
        let mut e = Engine::new();
        e.world.set_file("refs.bib", SAMPLE_BIB.as_bytes().to_vec());
        let md = "---\ncitation-style: apa\n---\n\n@smith2020 found it; @lee2019 [p. 4] agreed [-@lee2019]. Mail a@lee2019.org, see @fig:a.\n";
        let mut d = doc::parse(md, None);
        doc::use_bibliography(&mut d, Some(SAMPLE_BIB.as_bytes()));
        let c = e.citations(&d).unwrap();
        let cites: Vec<String> = c.cites.iter().map(|x| doc::plain_text(x)).collect();
        assert_eq!(cites, ["Smith & Doe (2020)", "Lee (2019, p. 4)", "(2019)"]);
    }
}
