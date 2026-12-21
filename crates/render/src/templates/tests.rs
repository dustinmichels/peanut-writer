use super::*;

/// Points the user's templates folder at a new temporary one for this test's thread.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("pw-templates-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        TEST_DIR.with(|d| *d.borrow_mut() = Some(dir.join("templates")));
        Home(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        std::fs::create_dir_all(&self.0).unwrap();
        self.0.join(name)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        TEST_DIR.with(|d| *d.borrow_mut() = None);
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn write_zip(home: &Home, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let mut zip = crate::docx::Zip::default();
    for (n, body) in files {
        zip.add(n, body.as_bytes());
    }
    let p = home.file(name);
    std::fs::write(&p, zip.finish()).unwrap();
    p
}

#[test]
fn template_share_and_import() {
    let home = Home::new("share");
    let academic = get("academic");
    let dir = create(
        "academic-copy",
        academic.source().unwrap().as_bytes(),
        &academic,
    )
    .unwrap();
    let id = file_name(&dir);
    rename(&id, "  Thesis  ", "For my thesis").unwrap();
    let p = home.file("Thesis.zip");
    std::fs::write(&p, export(&id).unwrap()).unwrap();

    let got = import(&p).unwrap();
    assert_eq!(
        file_name(&got),
        format!("{id}-2"),
        "a new folder beside the shared one"
    );
    let imp = user(&file_name(&got)).unwrap();
    assert_eq!(
        (imp.name.as_str(), imp.description.as_str()),
        ("Thesis", "For my thesis")
    );
    assert_eq!(imp.source().unwrap(), academic.source().unwrap());
    assert_eq!(imp.docx.body_font, academic.docx.body_font);
    assert!(list().iter().any(|t| t.id == imp.id && !t.builtin));

    delete(&id).unwrap();
    assert!(user(&id).is_err(), "a deleted template is still found");
    assert_eq!(
        get(&id).id,
        DEFAULT,
        "documents using it fall back to Classic"
    );
}

#[test]
fn template_import_names_after_the_zip_and_avoids_builtins() {
    let home = Home::new("builtins");
    let p = write_zip(
        &home,
        "Classic.zip",
        &[
            ("template.typ", "#let template(meta, body) = body"),
            ("template.json", "{}"),
        ],
    );
    // A folder named "classic" would be hidden behind the built-in one.
    assert_eq!(file_name(&import(&p).unwrap()), "classic-2");
    assert!(user("classic-2").is_ok());
}

#[test]
fn template_import_windows_zip_and_long_names() {
    let home = Home::new("windows");
    let typ = "#let template(meta, body) = body";
    let p = write_zip(
        &home,
        "a.zip",
        &[
            (r"Thesis\template.typ", typ),
            (r"Thesis\template.json", "{}"),
        ],
    );
    assert_eq!(file_name(&import(&p).unwrap()), "thesis");
    // Names starting ./, and a stray template.json beside the template's folder.
    let p = write_zip(
        &home,
        "b.zip",
        &[
            ("./Paper/template.typ", typ),
            ("./Paper/template.json", "{}"),
            ("Old/template.json", "{}"),
        ],
    );
    assert_eq!(file_name(&import(&p).unwrap()), "paper");
    // A folder name over 255 bytes can't be made.
    let id = save(&Custom::new("classic"), &"Long name ".repeat(30), "").unwrap();
    assert!(id.len() <= 64 && user(&id).is_ok(), "saved as {id}");
}

#[test]
fn template_import_rejects_zips_without_a_template() {
    let home = Home::new("reject");
    for (name, files) in [
        ("no json", &[("t/template.typ", "x")][..]),
        (
            "split",
            &[("a/template.typ", "x"), ("b/template.json", "{}")],
        ),
        (
            "too deep",
            &[("a/b/template.typ", "x"), ("a/b/template.json", "{}")],
        ),
        ("bad json", &[("template.typ", "x"), ("template.json", "{")]),
        (
            "bad color",
            &[
                ("template.typ", "x"),
                ("template.json", r#"{"style": {"textColor": "red"}}"#),
            ],
        ),
        (
            "mac metadata",
            &[
                ("__MACOSX/template.typ", "x"),
                ("__MACOSX/template.json", "{}"),
            ],
        ),
    ] {
        let p = write_zip(&home, "t.zip", files);
        assert!(import(&p).is_err(), "{name}: imported");
    }
    assert!(import(&home.file("t.zip").with_extension("missing")).is_err());
    std::fs::write(home.file("junk.zip"), b"not a zip").unwrap();
    assert!(import(&home.file("junk.zip")).is_err());
    let left = std::fs::read_dir(user_dir().unwrap()).map_or(0, |d| d.count());
    assert_eq!(left, 0, "failed imports left folders");
}

#[test]
fn template_import_avoids_the_custom_id() {
    let home = Home::new("customid");
    let p = write_zip(
        &home,
        "c.zip",
        &[("custom/template.typ", "x"), ("custom/template.json", "{}")],
    );
    assert_eq!(file_name(&import(&p).unwrap()), "custom-2");
}

#[test]
fn custom_template_changes_only_what_it_sets() {
    let home = Home::new("custom");
    let p = home.file("Doc.template.json");
    let mut c = Custom {
        base: "elegant".into(),
        style: Style {
            body_font: " Georgia\n Pro ".into(),
            heading_color: "#aa0000".into(),
            ..Style::default()
        },
        theme: None,
    };
    write_custom(&p, &mut c).unwrap();
    let c = read_custom(&p).unwrap().expect("written");
    let (got, base) = (c.template(), get("elegant"));
    assert_eq!((got.id.as_str(), got.base.as_str()), (CUSTOM_ID, "elegant"));
    assert_eq!(got.docx.body_font, "Georgia Pro");
    assert_eq!(got.docx.heading_color, "AA0000");
    assert_eq!(got.docx.heading_font, base.docx.heading_font);
    assert_eq!(got.docx.title_color, base.docx.title_color);
    assert_eq!(got.source().unwrap(), base.source().unwrap());

    let gone = Custom {
        base: "deleted".into(),
        ..Custom::default()
    };
    assert_eq!(
        gone.template().source().unwrap(),
        get(DEFAULT).source().unwrap()
    );
    let mut bad = Custom {
        base: "classic".into(),
        style: Style {
            text_color: "red".into(),
            ..Style::default()
        },
        theme: None,
    };
    assert!(
        write_custom(&p, &mut bad).is_err(),
        "wrote a color that isn't RRGGBB"
    );
    assert_eq!(read_custom(&home.file("none.json")), Ok(None));
    assert_eq!(
        custom_path(Path::new("/a/Doc.md")),
        Path::new("/a/Doc.template.json")
    );
}

#[test]
fn saved_custom_template_keeps_its_changes() {
    let _home = Home::new("saved");
    let c = Custom {
        base: "elegant".into(),
        style: Style {
            body_font: "Georgia".into(),
            heading_color: "AA0000".into(),
            ..Style::default()
        },
        theme: None,
    };
    let id = save(&c, " House Style ", "").unwrap();
    let saved = get(&id);
    assert_eq!(
        (id.as_str(), saved.name.as_str(), saved.builtin),
        ("house-style", "House Style", false)
    );
    assert_eq!(saved.docx.body_font, "Georgia");
    assert_eq!(saved.typst_style().heading_color, "AA0000");
    assert_eq!(saved.source().unwrap(), get("elegant").source().unwrap());

    // Customizing the saved template changes only what it sets over it.
    let over = Custom {
        base: id.clone(),
        style: Style {
            heading_color: "0000AA".into(),
            ..Style::default()
        },
        theme: None,
    };
    let got = over.template();
    let s = got.typst_style();
    assert_eq!(
        (s.body_font.as_str(), s.heading_color.as_str()),
        ("Georgia", "0000AA")
    );
    assert_eq!(
        got.style,
        Style {
            heading_color: "0000AA".into(),
            ..Style::default()
        }
    );

    rename(&id, "Renamed", "").unwrap();
    assert!(!get("elegant").tags.is_empty());
    assert_eq!(
        get(&id).tags,
        get("elegant").tags,
        "saving and renaming changed tags"
    );
    assert_eq!(
        get(&id).typst_style().body_font,
        "Georgia",
        "renaming dropped the changes"
    );
    assert!(
        save(&Custom::new("classic"), "  ", "").is_err(),
        "saved without a name"
    );
}

/// A theme saved from Template Studio is a template any document can use and customize, drawn
/// by the Studio's template with Word styles from the theme; one written by an older app,
/// lacking newer settings, reads with defaults.
#[test]
fn saved_theme_template() {
    let _home = Home::new("theme");
    let mut th = theme_of(&get("journal"));
    th.headings[0].color = "#aa0000".into();
    th.bullets = vec!["★".into(), "–".into()];
    let id = save(
        &Custom {
            base: "journal".into(),
            style: Style::default(),
            theme: Some(th.clone()),
        },
        "Lab Theme",
        "",
    )
    .unwrap();
    let saved = get(&id);
    let theme = saved.theme.as_ref().expect("saved theme");
    assert_eq!(theme.headings[0].color, "AA0000");
    assert_eq!(saved.docx.heading_color, "AA0000");
    assert_eq!(saved.docx.bullet, "★");
    assert_eq!(saved.docx.columns, 2, "Journal's two columns");
    assert_eq!(saved.source().unwrap(), STUDIO_TYP);

    let mut c = Custom::new(&id);
    let mut th2 = c.theme.take().expect("starts from its theme");
    th2.font_size = 13.0;
    set_theme(&id, &th2).unwrap();
    assert_eq!(get(&id).theme.unwrap().font_size, 13.0);
    assert!(set_theme("nope", &th).is_err());

    let mut old: Theme = serde_json::from_str(
        r#"{"fontSize": 12, "headings": [{"size": 20, "weight": "bold", "color": "000000", "case": "none", "align": "left", "rule": "none"}]}"#,
    )
    .unwrap();
    assert_eq!(old.check(), Ok(()));
    assert_eq!(
        (old.font_size, old.paper.as_str(), old.headings.len()),
        (12.0, "letter", 1)
    );
    let mut bad = Theme {
        columns: 7,
        table_style: "zebra".into(),
        ..Theme::default()
    };
    let e = bad.check().unwrap_err();
    assert!(e.contains("columns") && e.contains("zebra"), "{e}");
}

/// A template that draws itself keeps its Typst in Template Studio, saved or not, and its
/// "studio" names only settings a theme has.
#[test]
fn templates_that_draw_themselves() {
    let _home = Home::new("studio");
    let fields = serde_json::to_value(Theme::default()).unwrap();
    let heading_fields = serde_json::to_value(HeadingStyle::default()).unwrap();
    for t in list() {
        for (k, v) in t.studio.iter().flatten() {
            assert!(
                fields.get(k).is_some(),
                "{}: studio has {k}, which a theme hasn't",
                t.id
            );
            if k == "headings" {
                for h in v.as_array().unwrap() {
                    for hk in h.as_object().unwrap().keys() {
                        assert!(
                            heading_fields.get(hk).is_some(),
                            "{}: studio headings have {hk}",
                            t.id
                        );
                    }
                }
            }
        }
    }

    let fg = get("field-guide");
    let own = fg.source().unwrap();
    assert!(fg.studio.is_some(), "Field Guide doesn't draw itself");
    let th = theme_of(&fg);
    assert_eq!(
        (
            th.margin_bottom,
            th.headings[1].size,
            th.headings[1].case.as_str()
        ),
        (0.95, 14.0, "none")
    );
    let custom = Custom {
        base: "field-guide".into(),
        style: Style {
            accent_color: "123456".into(),
            ..Style::default()
        },
        theme: None,
    };
    assert_eq!(theme_of(&custom.template()).accent_color, "123456");
    let mut th = theme_of(&fg);
    th.font_size = 13.0;
    let custom = Custom {
        base: "field-guide".into(),
        style: Style::default(),
        theme: Some(th.clone()),
    };
    assert_eq!(
        custom.template().source().unwrap(),
        own,
        "Template Studio replaced its Typst"
    );
    let id = save(&custom, "Woods", "").unwrap();
    set_theme(&id, &th).unwrap();
    let saved = get(&id);
    assert_eq!(saved.source().unwrap(), own);
    assert!(saved.studio.is_some());
    assert_eq!(theme_of(&saved).font_size, 13.0);
}

#[test]
fn template_problem_says_why() {
    let home = Home::new("problem");
    assert_eq!(problem(""), None);
    assert_eq!(problem("memo"), None);
    assert_eq!(problem(CUSTOM_ID), None);
    assert_eq!(
        problem("nope").as_deref(),
        Some("there's no template \"nope\", so Classic is used")
    );
    let dir = user_dir().unwrap().join("broken");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("template.typ"), "x").unwrap();
    std::fs::write(dir.join("template.json"), "{").unwrap();
    assert!(problem("broken").unwrap().contains("can't be read"));
    drop(home);
}

#[test]
fn template_slugs() {
    assert_eq!(slug(" House  Style! "), "house-style");
    assert_eq!(slug("Été"), "t");
    assert_eq!(slug("a- b"), "a--b");
    assert_eq!(slug("!!!"), "");
}

#[test]
fn gallery_samples_render_with_their_own_templates() {
    let mut engine = Engine::new();
    for &(id, markdown) in SAMPLES {
        let req = Request {
            markdown: markdown.into(),
            template: Some(id.into()),
            ..Request::default()
        };
        let out = engine
            .run(&req, false)
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(out.template, id);
        assert!(!out.doc.pages().is_empty(), "{id}");
        assert!(
            !out.warnings.iter().any(|w| w.contains("unknown label")),
            "{id}: {:?}",
            out.warnings
        );
    }
}

/// A custom template reaches the PDF, the preview and Word; a user template's edits show at the
/// next compile.
#[test]
fn custom_template_and_user_templates_render() {
    let _home = Home::new("render");
    let mut engine = Engine::new();
    let md = "---\ntitle: T\ntemplate: custom\n---\n\n# Heading\n\nText.\n";
    let plain = engine
        .compile(&Request {
            markdown: md.into(),
            ..Request::default()
        })
        .unwrap();
    let custom = Custom {
        base: "classic".into(),
        style: Style {
            heading_color: "AA0000".into(),
            font_size: 16.0,
            ..Style::default()
        },
        theme: None,
    };
    let req = Request {
        markdown: md.into(),
        custom: Some(custom.clone()),
        ..Request::default()
    };
    let out = engine.compile(&req).unwrap();
    assert_eq!(out.template, CUSTOM_ID);
    assert_ne!(out.pages[0].key, plain.pages[0].key, "the changes show");

    // Studio's theme: the elements are marked for the inspector in the preview.
    let studio = Custom {
        theme: Some(theme_of(&get("classic"))),
        ..custom
    };
    let out = engine
        .compile(&Request {
            custom: Some(studio),
            ..req.clone()
        })
        .unwrap();
    let rs = regions(&out.pages[0]);
    assert!(
        rs.iter()
            .any(|r| r.kind == "heading" && r.level == 1 && r.line == 6),
        "{rs:?}"
    );
    let h = rs.iter().find(|r| r.kind == "heading").unwrap();
    assert_eq!(
        region_at(&rs, h.x + 1., h.y + 1.).map(|r| r.kind.as_str()),
        Some("heading")
    );

    // A user template, edited on disk.
    let dir = create("mine", b"#let template(meta, body) = body", &get("classic")).unwrap();
    let mine = Request {
        markdown: "Hello.\n".into(),
        template: Some("mine".into()),
        ..Request::default()
    };
    let first = engine.compile(&mine).unwrap();
    assert_eq!(first.template, "mine");
    std::fs::write(
        dir.join("template.typ"),
        "#let template(meta, body) = { set text(size: 30pt); body }",
    )
    .unwrap();
    let second = engine.compile(&mine).unwrap();
    assert_ne!(first.pages[0].key, second.pages[0].key, "the edit shows");

    let png = sample_png(&mut engine, "minimal", None, 0.3).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(!fonts(&engine).is_empty());
}
