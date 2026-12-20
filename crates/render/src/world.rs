//! The in-memory Typst world: main.typ and the renderer embedded, doc.json
//! and the template set per compile, pictures read from their folders.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use chrono::{Datelike, Duration as ChronoDuration, Local, Utc};
use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Dict, Duration, Str, Value};
use typst::syntax::{DiagSpan, FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Feature, Library, LibraryExt, World, WorldExt};
use typst_html::HtmlDocument;
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

/// main.typ: the template's show rule over the rendered body.
const MAIN: &str = r#"#let doc = json("doc.json")
#import "peanut.typ": inspectable, overlong, paragraphs, render
#import "style.typ": custom-look
#import "template.typ" as design
#let render = render.with(
  format-block: dictionary(design).at("peanut-block", default: none),
  borders: dictionary(design).at("figure-borders", default: (:)),
)
#show: overlong
#show: design.template.with(doc.meta)
#show: custom-look
#show: inspectable
#show: paragraphs.with(doc.meta)
#render(doc)
"#;

const SOURCES: &[(&str, &str)] = &[
    ("main.typ", MAIN),
    ("peanut.typ", include_str!("../typst/peanut.typ")),
    ("style.typ", include_str!("../typst/style.typ")),
    ("mitex/lib.typ", include_str!("../typst/mitex/lib.typ")),
    ("mitex/mitex.typ", include_str!("../typst/mitex/mitex.typ")),
    (
        "mitex/specs/mod.typ",
        include_str!("../typst/mitex/specs/mod.typ"),
    ),
    (
        "mitex/specs/prelude.typ",
        include_str!("../typst/mitex/specs/prelude.typ"),
    ),
    (
        "mitex/specs/latex/standard.typ",
        include_str!("../typst/mitex/specs/latex/standard.typ"),
    ),
];

const MITEX_WASM: &[u8] = include_bytes!("../typst/mitex/mitex.wasm");

fn id(path: &str) -> FileId {
    RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).expect("valid path"),
    )
    .intern()
}

pub struct PeanutWorld {
    preview_lib: LazyHash<Library>,
    pdf_lib: LazyHash<Library>,
    /// With HTML export on, for compile_html.
    html_lib: LazyHash<Library>,
    preview: bool,
    /// Compiling to HTML: html_lib is the library.
    html: bool,
    fonts: FontStore,
    main: FileId,
    check: FileId,
    sources: HashMap<FileId, Source>,
    files: HashMap<FileId, Bytes>,
    /// `/img/<n>.<ext>` → the picture's real path.
    images: HashMap<FileId, PathBuf>,
    /// Pictures as last read, by path: read again only when they change.
    image_cache: Mutex<HashMap<PathBuf, (SystemTime, u64, Bytes)>>,
}

impl PeanutWorld {
    pub fn new() -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit::fonts::system());
        fonts.extend(typst_kit::fonts::embedded());
        let preview_inputs: Dict = [(Str::from("peanut-preview"), Value::Str("1".into()))]
            .into_iter()
            .collect();
        let mut w = PeanutWorld {
            preview_lib: LazyHash::new(Library::builder().with_inputs(preview_inputs).build()),
            pdf_lib: LazyHash::new(Library::builder().build()),
            html_lib: LazyHash::new(
                Library::builder()
                    .with_features([Feature::Html].into_iter().collect())
                    .build(),
            ),
            preview: true,
            html: false,
            fonts,
            main: id("main.typ"),
            check: id("check.typ"),
            sources: HashMap::new(),
            files: HashMap::new(),
            images: HashMap::new(),
            image_cache: Mutex::new(HashMap::new()),
        };
        for (path, text) in SOURCES {
            w.set_source(path, text);
        }
        w.files
            .insert(id("mitex/mitex.wasm"), Bytes::new(MITEX_WASM));
        w
    }

    /// Sets a Typst file, reparsing only what changed.
    pub fn set_source(&mut self, path: &str, text: &str) {
        let id = id(path);
        match self.sources.get_mut(&id) {
            Some(s) if s.text() == text => {}
            Some(s) => {
                s.replace(text);
            }
            None => {
                self.sources.insert(id, Source::new(id, text.to_string()));
            }
        }
    }

    pub fn set_file(&mut self, path: &str, data: Vec<u8>) {
        self.files.insert(id(path), Bytes::new(data));
    }

    pub fn set_images(&mut self, images: Vec<(String, String)>) {
        self.images = images
            .into_iter()
            .map(|(name, real)| (id(&name), PathBuf::from(real)))
            .collect();
    }

    pub fn set_preview(&mut self, preview: bool) {
        self.preview = preview;
    }

    /// Whether `src` compiles (as check.typ).
    pub fn check(&mut self, src: &str) -> Result<(), Vec<SourceDiagnostic>> {
        self.compile_src(src).map(|_| ())
    }

    /// Compiles `src` as check.typ in place of main.typ.
    pub fn compile_src(&mut self, src: &str) -> Result<PagedDocument, Vec<SourceDiagnostic>> {
        self.set_source("check.typ", src);
        self.main = self.check;
        let result = typst::compile::<PagedDocument>(&*self).output;
        self.main = id("main.typ");
        result.map_err(|e| e.to_vec())
    }

    /// Compiles `src` (as check.typ) to HTML.
    pub fn compile_html(&mut self, src: &str) -> Result<HtmlDocument, Vec<SourceDiagnostic>> {
        self.set_source("check.typ", src);
        self.main = self.check;
        self.html = true;
        let result = typst::compile::<HtmlDocument>(&*self).output;
        self.html = false;
        self.main = id("main.typ");
        result.map_err(|e| e.to_vec())
    }

    /// The 0-based line of check.typ a span is in.
    pub fn check_line(&self, span: DiagSpan) -> Option<usize> {
        if span.id()? != self.check {
            return None;
        }
        let range = self.range(span)?;
        self.sources[&self.check].lines().byte_to_line(range.start)
    }

    /// `path:line:col` of a span, 1-based.
    pub fn locate(&self, span: DiagSpan) -> Option<String> {
        let id = span.id()?;
        let range = self.range(span)?;
        let source = self.source(id).ok()?;
        let (line, col) = source.lines().byte_to_line_column(range.start)?;
        Some(format!(
            "{}:{}:{}",
            id.vpath().get_without_slash(),
            line + 1,
            col + 1
        ))
    }

    fn read_image(&self, path: &PathBuf) -> FileResult<Bytes> {
        let meta = std::fs::metadata(path).map_err(|e| FileError::from_io(e, path))?;
        let stamp = (
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            meta.len(),
        );
        let mut cache = self.image_cache.lock().unwrap();
        if let Some((m, l, b)) = cache.get(path)
            && (*m, *l) == stamp
        {
            return Ok(b.clone());
        }
        let bytes = Bytes::new(std::fs::read(path).map_err(|e| FileError::from_io(e, path))?);
        cache.insert(path.clone(), (stamp.0, stamp.1, bytes.clone()));
        Ok(bytes)
    }

    fn not_found(id: FileId) -> FileError {
        FileError::NotFound(id.vpath().get_without_slash().into())
    }
}

impl World for PeanutWorld {
    fn library(&self) -> &LazyHash<Library> {
        if self.html {
            &self.html_lib
        } else if self.preview {
            &self.preview_lib
        } else {
            &self.pdf_lib
        }
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.sources
            .get(&id)
            .cloned()
            .ok_or_else(|| Self::not_found(id))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(b) = self.files.get(&id) {
            return Ok(b.clone());
        }
        if let Some(path) = self.images.get(&id) {
            return self.read_image(path);
        }
        match self.sources.get(&id) {
            Some(s) => Ok(Bytes::from_string(s.text().to_string())),
            None => Err(Self::not_found(id)),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let date = match offset {
            None => Local::now().date_naive(),
            Some(o) => (Utc::now() + ChronoDuration::seconds(o.seconds() as i64)).date_naive(),
        };
        Datetime::from_ymd(date.year(), date.month() as u8, date.day() as u8)
    }
}
