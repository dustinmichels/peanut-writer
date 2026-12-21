//! Looks up a source by DOI (doi.org's content negotiation: Crossref, DataCite… answer in
//! CSL-JSON) or ISBN (Open Library), as a new reference to review before saving.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use super::refs::{Reference, YEAR_RE};

const DOI_URL: &str = "https://doi.org/";
const ISBN_URL: &str = "https://openlibrary.org/api/books";
const NOT_FOUND: &str = "No source found for that DOI or ISBN";

static DOI_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^10\.\d{4,9}/\S+$").unwrap());
static ISBN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{9}[\dX]|\d{13})$").unwrap());
static TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());

/// `s` as a bare, lower-case DOI (`10.1000/xyz`), without a `https://doi.org/` or `doi:`
/// before it; "" when it isn't one.
pub fn norm_doi(s: &str) -> String {
    let mut s = s.trim();
    for p in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi.org/",
        "doi:",
    ] {
        if s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p)
        {
            s = s[p.len()..].trim();
            break;
        }
    }
    if DOI_RE.is_match(s) {
        s.to_lowercase()
    } else {
        String::new()
    }
}

/// The details of the source `id` names, a DOI or an ISBN, as a new reference (without a key).
/// It needs the internet, and blocks: run it off the main thread.
pub fn lookup(id: &str) -> Result<Reference, String> {
    let d = norm_doi(id);
    if !d.is_empty() {
        let b = get(
            &format!("{DOI_URL}{d}"),
            "application/vnd.citationstyles.csl+json",
            None,
        )?;
        let mut r = from_csl(&b)?;
        if r.doi.is_empty() {
            r.doi = d;
        }
        return Ok(r);
    }
    let isbn = id.trim().replace(['-', ' '], "").to_uppercase();
    let isbn = isbn
        .strip_prefix("ISBN:")
        .or(isbn.strip_prefix("ISBN"))
        .unwrap_or(&isbn);
    if !ISBN_RE.is_match(isbn) {
        return Err("That isn't a DOI (10.…) or an ISBN".into());
    }
    let b = get(ISBN_URL, "application/json", Some(&format!("ISBN:{isbn}")))?;
    from_open_library(&b, isbn)
}

fn get(url: &str, accept: &str, bibkeys: Option<&str>) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut req = agent.get(url).header("Accept", accept).header(
        "User-Agent",
        "Peanut Writer (https://github.com/dustinmichels/peanut-writer)",
    );
    if let Some(k) = bibkeys {
        req = req
            .query("bibkeys", k)
            .query("format", "json")
            .query("jscmd", "data");
    }
    let host = url.split('/').nth(2).unwrap_or(url);
    match req.call() {
        Ok(mut res) => res
            .body_mut()
            .with_config()
            .limit(4 << 20)
            .read_to_string()
            .map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(404)) => Err(NOT_FOUND.into()),
        Err(ureq::Error::StatusCode(n)) => Err(format!("{host} answered {n}")),
        Err(e) => Err(format!("couldn't reach {host}: is the internet on? ({e})")),
    }
}

/// A CSL value that may be a string, a number or a list of strings (Crossref gives some titles
/// as lists), without markup (`<i>`) or extra spaces.
fn plain(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.first().map(plain).unwrap_or_default(),
        _ => String::new(),
    };
    let s = unescape(&TAG_RE.replace_all(&s, ""));
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `s` with HTML's character references decoded.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest[1..].find(';').filter(|&n| n <= 10).and_then(|n| {
            let name = &rest[1..1 + n];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => name
                    .strip_prefix("#x")
                    .or(name.strip_prefix("#X"))
                    .map(|h| u32::from_str_radix(h, 16))
                    .or(name.strip_prefix('#').map(str::parse::<u32>))
                    .and_then(|n| n.ok())
                    .and_then(char::from_u32),
            }?;
            Some((c, n + 2))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// CSL types as BibLaTeX's.
fn csl_type(t: &str) -> &'static str {
    match t {
        "article-journal" | "article-magazine" | "article-newspaper" | "article"
        | "journal-article" => "article",
        "book" | "monograph" | "edited-book" => "book",
        "chapter" | "book-chapter" => "incollection",
        "paper-conference" | "proceedings-article" => "inproceedings",
        "report" => "report",
        "thesis" | "dissertation" => "thesis",
        "webpage" | "post-weblog" | "post" => "online",
        _ => "misc",
    }
}

/// The reference a CSL-JSON item describes.
pub fn from_csl(b: &str) -> Result<Reference, String> {
    let c: Value =
        serde_json::from_str(b).map_err(|e| format!("couldn't read the source's details: {e}"))?;
    let f = |k: &str| plain(&c[k]);
    let mut r = Reference {
        ty: csl_type(c["type"].as_str().unwrap_or_default()).into(),
        title: f("title"),
        container: f("container-title"),
        publisher: f("publisher"),
        volume: f("volume"),
        issue: f("issue"),
        pages: f("page").replace('-', "--"),
        doi: f("DOI").to_lowercase(),
        url: f("URL"),
        ..Default::default()
    };
    for a in c["author"].as_array().into_iter().flatten() {
        let s = |k: &str| a[k].as_str().unwrap_or_default();
        match (s("family"), s("given"), s("literal")) {
            (fam, giv, _) if !fam.is_empty() && !giv.is_empty() => {
                r.authors.push(format!("{fam}, {giv}"))
            }
            (fam, _, _) if !fam.is_empty() => r.authors.push(fam.into()),
            (_, _, lit) if !lit.is_empty() => r.authors.push(format!("{{{lit}}}")),
            _ => {}
        }
    }
    if let Some(y) = c["issued"]["date-parts"][0].get(0) {
        r.year = plain(y);
    }
    if r.title.is_empty() && r.authors.is_empty() {
        return Err(NOT_FOUND.into());
    }
    Ok(r)
}

/// The book Open Library's books API describes for `isbn`.
pub fn from_open_library(b: &str, isbn: &str) -> Result<Reference, String> {
    let books: Value =
        serde_json::from_str(b).map_err(|e| format!("couldn't read the book's details: {e}"))?;
    let x = books.get(format!("ISBN:{isbn}")).ok_or(NOT_FOUND)?;
    let s = |k: &str| x[k].as_str().unwrap_or_default();
    let mut r = Reference {
        ty: "book".into(),
        title: s("title").into(),
        year: YEAR_RE
            .find(s("publish_date"))
            .map_or("", |m| m.as_str())
            .into(),
        url: s("url").into(),
        ..Default::default()
    };
    if !s("subtitle").is_empty() {
        r.title = format!("{}: {}", r.title, s("subtitle"));
    }
    for a in x["authors"].as_array().into_iter().flatten() {
        // Open Library writes "First Last".
        let f: Vec<&str> = a["name"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        match f.as_slice() {
            [] => {}
            [one] => r.authors.push((*one).into()),
            [first @ .., last] => r.authors.push(format!("{last}, {}", first.join(" "))),
        }
    }
    if let Some(p) = x["publishers"][0]["name"].as_str() {
        r.publisher = p.into();
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csl() {
        let r = from_csl(
            r#"{"type":"journal-article","title":["The <i>Arachis</i> genome &amp; more"],
		"container-title":"Nature Genetics","volume":51,"issue":"5","page":"877-884",
		"DOI":"10.1038/S41588-019-0405-Z","issued":{"date-parts":[[2019,4,29]]},
		"author":[{"family":"Bertioli","given":"David J."},{"literal":"Peanut Consortium"}]}"#,
        )
        .unwrap();
        assert_eq!(r.ty, "article");
        assert_eq!(r.title, "The Arachis genome & more");
        assert_eq!(r.volume, "51");
        assert_eq!(r.pages, "877--884");
        assert_eq!(r.year, "2019");
        assert_eq!(r.doi, "10.1038/s41588-019-0405-z");
        assert_eq!(r.authors, ["Bertioli, David J.", "{Peanut Consortium}"]);
        assert_eq!(from_csl(r#"{"type":"book"}"#).unwrap_err(), NOT_FOUND);
    }

    #[test]
    fn open_library() {
        let b = r#"{"ISBN:9780140449136":{"title":"Crime and Punishment","subtitle":"A Novel",
            "url":"https://openlibrary.org/books/OL1M","publish_date":"March 2003",
            "authors":[{"name":"Fyodor Mikhailovich Dostoyevsky"},{"name":"Plato"}],
            "publishers":[{"name":"Penguin"}]}}"#;
        let r = from_open_library(b, "9780140449136").unwrap();
        assert_eq!(r.title, "Crime and Punishment: A Novel");
        assert_eq!(r.year, "2003");
        assert_eq!(r.authors, ["Dostoyevsky, Fyodor Mikhailovich", "Plato"]);
        assert_eq!(r.publisher, "Penguin");
        assert_eq!(from_open_library("{}", "1").unwrap_err(), NOT_FOUND);
    }

    #[test]
    fn dois() {
        for (input, want) in [
            ("10.1000/XYZ", "10.1000/xyz"),
            (" https://doi.org/10.1000/a.b ", "10.1000/a.b"),
            ("doi:10.1234/5", "10.1234/5"),
            ("978-0-14-044913-6", ""),
        ] {
            assert_eq!(norm_doi(input), want, "{input}");
        }
        assert_eq!(
            lookup("hello").unwrap_err(),
            "That isn't a DOI (10.…) or an ISBN"
        );
    }
}
