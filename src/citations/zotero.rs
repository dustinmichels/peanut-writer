//! Zotero, through Better BibTeX's JSON-RPC endpoint (served while Zotero runs with the add-on):
//! search the library, export sources as BibLaTeX into the document's references, and add hand
//! entered ones to Zotero (a port of the original's internal/zotero and the Zotero half of
//! internal/citations). Every call blocks: run them off the main thread.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::bib::{self, Field};
use super::refs::{self, Reference, ZOTERO_FIELD};

const ENDPOINT: &str = "http://127.0.0.1:23119/better-bibtex/json-rpc";
/// Zotero's own connector endpoints (the browser extension's), which can add items.
const CONNECTOR: &str = "http://127.0.0.1:23119/connector/";
/// A search shows the first few hundred.
const MAX_RESULTS: usize = 200;

pub enum Error {
    NotRunning,
    NoBbt,
    /// Keys the library has no source for.
    NotFound(Vec<String>),
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NotRunning => write!(f, "Zotero isn't open. Open Zotero, then try again"),
            Error::NoBbt => write!(
                f,
                "Zotero is open, but without the Better BibTeX add-on. Install it, then try again"
            ),
            Error::NotFound(k) => {
                write!(
                    f,
                    "Zotero has no source with the citation key {}",
                    k.join(", ")
                )
            }
            Error::Other(s) => f.write_str(s),
        }
    }
}

type Result<T, E = Error> = std::result::Result<T, E>;

/// What's ready for citing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Zotero is open…
    pub zotero: bool,
    /// …with Better BibTeX.
    pub bbt: bool,
    /// Better BibTeX's, when it is.
    pub version: String,
    /// Why neither answered, if not one of the above.
    pub error: String,
}

/// A library item, as the citation dialog lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub key: String,
    pub title: String,
    /// "Smith, Doe & Lee"
    pub authors: String,
    pub year: String,
    /// The journal or book it's in.
    pub container: String,
    /// "My Library", or a group's.
    pub library: String,
}

/// A collection in a library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collection {
    pub library: String,
    pub key: String,
    /// With the collections it's in: "Thesis / Chapter 1".
    pub name: String,
    /// With its library too, as front matter names it: "My Library / Thesis / Chapter 1".
    pub path: String,
}

fn agent(timeout: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Calls Better BibTeX's `method` with `params`; its result.
fn call(method: &str, params: Value, timeout: u64) -> Result<Value> {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let mut res = agent(timeout)
        .post(ENDPOINT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|_| Error::NotRunning)?;
    // Zotero answers paths no add-on serves with 404 "No endpoint found".
    if res.status() == 404 {
        return Err(Error::NoBbt);
    }
    let status = res.status();
    let text = res
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .map_err(|e| Error::Other(e.to_string()))?;
    let mut reply: Value = serde_json::from_str(&text)
        .map_err(|_| Error::Other(format!("Better BibTeX answered {status}: {}", text.trim())))?;
    if let Some(m) = reply.pointer("/error/message").and_then(Value::as_str) {
        return Err(rpc_error(m));
    }
    Ok(reply["result"].take())
}

/// An error Better BibTeX answered with: keys it lacks are `NotFound`.
fn rpc_error(msg: &str) -> Error {
    for line in msg.lines() {
        if let Some(list) = line.strip_prefix("not found: ") {
            return Error::NotFound(list.split(", ").map(str::to_string).collect());
        }
    }
    Error::Other(format!("Better BibTeX: {msg}"))
}

/// Posts `body` to one of Zotero's connector endpoints; its JSON answer.
fn connector(endpoint: &str, typ: &str, body: Vec<u8>) -> Result<Value> {
    let mut res = agent(20)
        .post(&format!("{CONNECTOR}{endpoint}"))
        .header("Content-Type", typ)
        .header("X-Zotero-Connector-API-Version", "3")
        .send(&body[..])
        .map_err(|_| Error::NotRunning)?;
    let status = res.status();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    if status.as_u16() >= 300 {
        return Err(Error::Other(format!(
            "Zotero answered {status}: {}",
            text.trim()
        )));
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Asks Zotero, briefly, whether it's open with Better BibTeX.
pub fn status() -> Status {
    match call("api.ready", json!([]), 3) {
        Ok(v) => Status {
            zotero: true,
            bbt: true,
            version: v["betterbibtex"].as_str().unwrap_or_default().into(),
            ..Default::default()
        },
        Err(Error::NoBbt) => Status {
            zotero: true,
            ..Default::default()
        },
        Err(Error::NotRunning) => Status::default(),
        Err(e) => Status {
            zotero: true,
            error: e.to_string(),
            ..Default::default()
        },
    }
}

/// Every library's collections, each library's sorted by name.
pub fn collections() -> Result<Vec<Collection>> {
    Ok(collections_from(&call("user.groups", json!([true]), 20)?))
}

fn collections_from(libs: &Value) -> Vec<Collection> {
    let mut out = Vec::new();
    for lib in libs.as_array().into_iter().flatten() {
        let library = lib["name"].as_str().unwrap_or_default();
        let cols = lib["collections"].as_array().cloned().unwrap_or_default();
        let s = |c: &Value, k: &str| c[k].as_str().unwrap_or_default().to_string();
        let names: HashMap<String, String> =
            cols.iter().map(|c| (s(c, "key"), s(c, "name"))).collect();
        let parents: HashMap<String, String> = cols
            .iter()
            .map(|c| (s(c, "key"), s(c, "parentCollection")))
            .collect();
        let start = out.len();
        for c in &cols {
            let mut name = s(c, "name");
            let mut p = parents.get(&s(c, "key")).cloned().unwrap_or_default();
            while !p.is_empty() {
                name = format!("{} / {name}", names.get(&p).cloned().unwrap_or_default());
                p = parents.get(&p).cloned().unwrap_or_default();
            }
            out.push(Collection {
                library: library.into(),
                key: s(c, "key"),
                path: format!("{library} / {name}"),
                name,
            });
        }
        out[start..].sort_by_cached_key(|c| c.name.to_lowercase());
    }
    out
}

/// The collection `path` names (as `Collection::path`), or None for "all": the whole library.
pub fn collection(path: &str) -> Result<Option<Collection>> {
    if path.eq_ignore_ascii_case("all") {
        return Ok(None);
    }
    collections()?
        .into_iter()
        .find(|c| c.path == path)
        .map(Some)
        .ok_or_else(|| Error::Other(format!("Zotero has no collection “{path}”")))
}

/// For each of `keys` Zotero has a source for, the keys of the collections it's in and of those
/// they're in.
fn placement(keys: &[String]) -> Result<HashMap<String, Vec<String>>> {
    match call("item.collections", json!([keys, true]), 20) {
        Ok(v) => Ok(placement_from(&v)),
        Err(Error::Other(m)) if m.contains("zero matches") => Ok(HashMap::new()),
        Err(e) => Err(e),
    }
}

fn placement_from(v: &Value) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    for (key, cols) in v.as_object().into_iter().flatten() {
        let mut inside = Vec::new();
        for c in cols.as_array().into_iter().flatten() {
            let mut x = Some(c);
            while let Some(c) = x.filter(|c| c.is_object()) {
                inside.push(c["key"].as_str().unwrap_or_default().to_string());
                x = c.get("parentCollection");
            }
        }
        out.insert(key.clone(), inside);
    }
    out
}

/// The library's sources whose title, authors or year contain `query`, in `inside` (and its
/// subcollections) unless None; an empty query lists all of a collection (the whole library is
/// too many). Sources without a citation key are left out.
pub fn search(query: &str, inside: Option<&Collection>) -> Result<Vec<Source>> {
    let mut terms = vec![
        json!(["ignore_feeds"]),
        json!(["itemType", "isNot", "attachment"]),
        json!(["itemType", "isNot", "note"]),
        json!(["itemType", "isNot", "annotation"]),
    ];
    match inside {
        // recursive must come before the collection it applies to.
        Some(c) => terms.extend([
            json!(["libraryID", "is", c.library]),
            json!(["recursive", "true", ""]),
            json!(["collection", "is", c.key]),
        ]),
        None if query.is_empty() => return Ok(Vec::new()),
        None => {}
    }
    if !query.is_empty() {
        terms.push(json!(["quicksearch-titleCreatorYear", "contains", query]));
    }
    let items = call("item.search", json!([terms]), 20)?;
    Ok(items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(source)
        .take(MAX_RESULTS)
        .collect())
}

/// A CSL-JSON item as `item.search` returns it, with its key and library; None without a key.
fn source(it: &Value) -> Option<Source> {
    let s = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    let key = s(&it["citekey"]);
    if key.is_empty() {
        return None;
    }
    let first = |p: &Value, ks: &[&str]| {
        ks.iter()
            .map(|k| s(&p[*k]))
            .find(|x| !x.is_empty())
            .unwrap_or_default()
    };
    let mut names: Vec<String> = it["author"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| first(a, &["family", "literal", "given"]))
        .collect();
    if names.is_empty() {
        names = it["editor"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| first(e, &["family", "literal"]))
            .collect();
    }
    let authors = match names.len() {
        0 | 1 => names.join(", "),
        2 | 3 => format!(
            "{} & {}",
            names[..names.len() - 1].join(", "),
            names[names.len() - 1]
        ),
        _ => format!("{} et al.", names[0]),
    };
    let year = match it.pointer("/issued/date-parts/0/0") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(y)) => y.clone(),
        _ => s(&it["issued"]["literal"]),
    };
    Some(Source {
        key,
        title: s(&it["title"]),
        authors,
        year,
        container: s(&it["container-title"]),
        library: s(&it["library"]),
    })
}

/// The sources of `keys` in `library` (a group's name; "" for My Library), as BibLaTeX.
fn export(keys: &[String], library: &str) -> Result<String> {
    let mut params = vec![json!(keys), json!("Better BibLaTeX")];
    if !library.is_empty() {
        params.push(json!(library));
    }
    let v = call("item.export", Value::Array(params), 20)?;
    Ok(v.as_str().unwrap_or_default().to_string())
}

/// Adds the entries of `bibtex` to Zotero as new items, as the browser extension saves, put in
/// `inside` (else where Zotero's window has selected). Zotero's BibTeX import keeps their keys.
fn import(bibtex: &str, inside: Option<&Collection>) -> Result<()> {
    let session = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    connector(
        &format!("import?session={session}"),
        "text/plain",
        bibtex.as_bytes().to_vec(),
    )?;
    let Some(c) = inside else { return Ok(()) };
    let sel = connector("getSelectedCollection", "application/json", b"{}".to_vec())?;
    match import_target(&sel, &c.path) {
        Some(id) => {
            let body = json!({"sessionID": session, "target": id})
                .to_string()
                .into_bytes();
            connector("updateSession", "application/json", body).map(|_| ())
        }
        None => Err(Error::Other(format!(
            "imported, but Zotero has no collection “{}” to put them in: they're in the one its window has selected",
            c.path
        ))),
    }
}

/// The connector target whose path is `path`: targets are each library, then its collections
/// depth first, with their depth, so a path is the names above it.
fn import_target(sel: &Value, path: &str) -> Option<String> {
    let mut at: Vec<&str> = Vec::new();
    for t in sel["targets"].as_array()? {
        let level = t["level"].as_u64().unwrap_or(0) as usize;
        at.truncate(level.min(at.len()));
        at.push(t["name"].as_str().unwrap_or_default());
        if level > 0 && at.join(" / ") == path {
            return t["id"].as_str().map(str::to_string);
        }
    }
    None
}

// ---- The document's references and Zotero ----

/// `b`, entries exported from Zotero's `library` ("" for My Library), each marked as copied
/// from it.
fn from_zotero(b: &str, library: &str) -> String {
    let library = if library.is_empty() {
        "My Library"
    } else {
        library
    };
    let mut out = String::new();
    for e in bib::entries(b) {
        let (typ, mut fields) = bib::fields(&e);
        fields.retain(|f| f.name != ZOTERO_FIELD);
        fields.push(Field::new(ZOTERO_FIELD, library));
        out.push_str(&bib::format(&typ, &e.key, &fields));
        out.push_str("\n\n");
    }
    out
}

fn err(e: String) -> Error {
    Error::Other(e)
}

/// The keys `text` cites, sorted.
pub fn cited_keys(text: &str) -> Vec<String> {
    let mut keys: Vec<String> = refs::citations(text)
        .into_iter()
        .flat_map(|c| c.keys)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    keys.sort();
    keys
}

/// Copies `sources` from Zotero into the references at `bib_path`, replacing older copies.
pub fn add_sources(bib_path: &Path, sources: &[Source]) -> Result<()> {
    let mut by_library: HashMap<&str, Vec<String>> = HashMap::new();
    for s in sources {
        by_library
            .entry(&s.library)
            .or_default()
            .push(s.key.clone());
    }
    let mut b = super::read(bib_path).map_err(err)?;
    for (library, keys) in by_library {
        let add = export(&keys, library)?;
        b = bib::merge(&b, &from_zotero(&add, library), None);
    }
    super::write(bib_path, &b).map_err(err)
}

/// Fetches every source `text` cites from Zotero afresh into the references, so changes made in
/// Zotero show; returns how many references there are. Others keep the copy they have.
pub fn update_sources(bib_path: &Path, text: &str) -> Result<usize> {
    let old = super::read(bib_path).map_err(err)?;
    let mut want = cited_keys(text);
    let mut fresh = String::new();
    if !want.is_empty() {
        fresh = match export(&want, "") {
            Err(Error::NotFound(lack)) => {
                want.retain(|k| !lack.contains(k));
                if want.is_empty() {
                    String::new()
                } else {
                    export(&want, "")?
                }
            }
            r => r?,
        };
    }
    let merged = bib::merge(&old, &from_zotero(&fresh, ""), None);
    let n = bib::entries(&merged).len();
    super::write(bib_path, &merged).map_err(err)?;
    Ok(n)
}

/// How the sources a document cites stand against the collection it syncs with. Those in it
/// aren't listed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Audit {
    /// In Zotero, but not in the collection.
    pub elsewhere: Vec<String>,
    /// Only in the document's references: Zotero has none.
    pub hand_entered: Vec<String>,
    /// In neither.
    pub missing: Vec<String>,
}

impl Audit {
    pub fn is_empty(&self) -> bool {
        self.elsewhere.is_empty() && self.hand_entered.is_empty() && self.missing.is_empty()
    }
}

/// Which sources `text` cites aren't in `collection` (a path, or "all").
pub fn audit(bib_path: &Path, text: &str, collection: &str) -> Result<Audit> {
    let mut a = Audit::default();
    let inside = self::collection(collection)?;
    let keys = cited_keys(text);
    if keys.is_empty() {
        return Ok(a);
    }
    let placed = placement(&keys)?;
    let have = bib::keys(&super::read(bib_path).map_err(err)?);
    for k in keys {
        match placed.get(&k) {
            Some(cols) if inside.as_ref().is_none_or(|c| cols.contains(&c.key)) => {}
            Some(_) => a.elsewhere.push(k),
            None if have.contains(&k) => a.hand_entered.push(k),
            None => a.missing.push(k),
        }
    }
    Ok(a)
}

/// Adds the references of `keys` to Zotero as new items in `collection` (a path, or "all":
/// where Zotero's window has selected), then copies them back, so they read as Zotero's.
/// Returns how many are now Zotero's, and the keys Zotero didn't keep.
pub fn import_to_zotero(
    bib_path: &Path,
    keys: &[String],
    collection: &str,
) -> Result<(usize, Vec<String>)> {
    let inside = self::collection(collection)?;
    let b = super::read(bib_path).map_err(err)?;
    let want: HashSet<String> = keys.iter().cloned().collect();
    let add = bib::merge(&b, "", Some(&want));
    if add.is_empty() {
        return Err(Error::Other(
            "the document's references have none of those".into(),
        ));
    }
    import(&add, inside.as_ref())?;
    // shortcut: with "all", sources Zotero's window put in a group library read as rekeyed.
    let library = inside.map(|c| c.library).unwrap_or_default();
    // Better BibTeX keys new items a moment after Zotero saves them.
    let mut tries = 0;
    let (fresh, rekeyed) = loop {
        match export(keys, &library) {
            Err(Error::NotFound(_)) if tries < 6 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(Error::NotFound(lack)) => {
                let found: Vec<String> =
                    keys.iter().filter(|k| !lack.contains(k)).cloned().collect();
                let fresh = if found.is_empty() {
                    String::new()
                } else {
                    export(&found, &library)?
                };
                break (fresh, lack);
            }
            r => break (r?, Vec::new()),
        }
    };
    let n = bib::entries(&fresh).len();
    super::write(
        bib_path,
        &bib::merge(&b, &from_zotero(&fresh, &library), None),
    )
    .map_err(err)?;
    Ok((n, rekeyed))
}

/// The zotero:// link opening `f`, the file of `r`, in Zotero's reader; None if `f` isn't an
/// attachment in My Library's storage (`Zotero/storage/<attachment key>/name`). A group's link
/// needs its group ID, which Better BibTeX's export doesn't give.
pub fn reader_link(r: &Reference, f: &Path) -> Option<String> {
    let dir = f.parent()?;
    let key = dir.file_name()?.to_str()?;
    let ext = f.extension()?.to_str()?.to_lowercase();
    (r.zotero == "My Library"
        && ["pdf", "epub", "html", "htm"].contains(&ext.as_str())
        && dir.parent()?.file_name()? == "storage"
        && key.len() == 8
        && key
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
    .then(|| format!("zotero://open-pdf/library/items/{key}"))
}

/// The page a citation's locator starts at ("p. 4", "pp. 4–7", "p. ix"), or "".
pub fn locator_page(locator: &str) -> String {
    let l = locator.trim().to_lowercase();
    let l = ["pages", "page", "pp.", "pp", "p.", "p"]
        .iter()
        .find_map(|p| l.strip_prefix(p))
        .unwrap_or(&l)
        .trim_start();
    let n: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !n.is_empty() {
        return n;
    }
    let roman: String = l.chars().take_while(|c| "ivxlcdm".contains(*c)).collect();
    let next = l[roman.len()..].chars().next();
    if !roman.is_empty() && next.is_none_or(|c| !c.is_alphanumeric()) {
        roman
    } else {
        String::new()
    }
}

/// Where in the PDF `f` (from 1) the page labelled `label` stands: Zotero's link takes that,
/// while a citation gives the page as printed. None if none is.
/// shortcut: macOS only (PDFKit reads the labels); elsewhere opens at the start.
pub fn labelled_page(f: &Path, label: &str) -> Option<usize> {
    if label.is_empty()
        || !cfg!(target_os = "macos")
        || !f.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return None;
    }
    const SCRIPT: &str = r#"ObjC.import("PDFKit");
function run(argv) {
  const d = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(argv[0]));
  if (d.isNil()) return "0";
  for (let i = 0; i < d.pageCount; i++) if (d.pageAtIndex(i).label.js === argv[1]) return String(i + 1);
  return "0";
}"#;
    let out = std::process::Command::new("osascript")
        .args(["-l", "JavaScript", "-e", SCRIPT])
        .arg(f)
        .arg(label)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .ok()
        .filter(|&n| n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Subcollections are named with the collections they're in.
    #[test]
    fn collections_named_with_their_parents() {
        let v: Value = serde_json::from_str(
            r#"[{"id":1,"name":"My Library","collections":[
                {"key":"C","name":"ch1","parentCollection":"B"},
                {"key":"B","name":"Thesis","parentCollection":false},
                {"key":"A","name":"articles","parentCollection":false}]},
               {"id":2,"name":"Lab","collections":[]}]"#,
        )
        .unwrap();
        let got: Vec<(String, String)> = collections_from(&v)
            .into_iter()
            .map(|c| (c.key, c.path))
            .collect();
        let want = [
            ("A", "My Library / articles"),
            ("B", "My Library / Thesis"),
            ("C", "My Library / Thesis / ch1"),
        ];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())));
    }

    /// A source is placed in its collections and every one they're in.
    #[test]
    fn placement_climbs_parents() {
        let v: Value = serde_json::from_str(
            r#"{"smith2020":[
                {"key":"C","name":"ch1","parentCollection":{"key":"B","name":"Thesis","parentCollection":false}},
                {"key":"A","name":"articles","parentCollection":false}]}"#,
        )
        .unwrap();
        assert_eq!(placement_from(&v)["smith2020"], ["C", "B", "A"]);
    }

    /// Imported sources go in the collection whose path the targets spell out, not a
    /// same-named one elsewhere.
    #[test]
    fn import_target_by_path() {
        let v: Value = serde_json::from_str(
            r#"{"targets":[{"id":"L1","name":"My Library","level":0},{"id":"C1","name":"Thesis","level":1},
               {"id":"C2","name":"ch1","level":2},{"id":"C3","name":"Other","level":1},{"id":"C4","name":"ch1","level":2}]}"#,
        )
        .unwrap();
        assert_eq!(
            import_target(&v, "My Library / Other / ch1").as_deref(),
            Some("C4")
        );
        assert_eq!(import_target(&v, "My Library / Nope"), None);
    }

    #[test]
    fn sources_read_from_csl() {
        let v: Value = serde_json::from_str(
            r#"[{"citekey":"a","library":"My Library","title":"T","author":[{"family":"Smith"},{"family":"Doe"},{"literal":"Lab"}],"issued":{"date-parts":[[2020,1]]}},
               {"citekey":"","title":"No key"}]"#,
        )
        .unwrap();
        let got: Vec<Source> = v.as_array().unwrap().iter().filter_map(source).collect();
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].authors.as_str(), got[0].year.as_str()),
            ("Smith, Doe & Lab", "2020")
        );
    }

    #[test]
    fn exported_entries_marked_as_zotero_s() {
        let out = from_zotero("@book{a,\n  title = {T},\n  zotero-library = {Old},\n}", "");
        assert_eq!(
            out,
            "@book{a,\n  title = {T},\n  zotero-library = {My Library},\n}\n\n"
        );
    }

    #[test]
    fn locator_pages() {
        for (l, want) in [
            ("p. 4", "4"),
            ("pp. 4–7", "4"),
            ("p. ix", "ix"),
            ("chap. 2", ""),
            ("12", "12"),
            ("", ""),
        ] {
            assert_eq!(locator_page(l), want, "{l}");
        }
    }

    #[test]
    fn reader_links_only_for_my_library_storage() {
        let r = Reference {
            zotero: "My Library".into(),
            ..Default::default()
        };
        let f = Path::new("/Users/x/Zotero/storage/ABCD1234/paper.pdf");
        assert_eq!(
            reader_link(&r, f).as_deref(),
            Some("zotero://open-pdf/library/items/ABCD1234")
        );
        assert_eq!(reader_link(&r, Path::new("/tmp/paper.pdf")), None);
        assert_eq!(reader_link(&Reference::default(), f), None);
    }
}
