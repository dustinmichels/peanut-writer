//! What the editor inserts: the `/` menu's items, sample text, and tables from pasted cells.

/// The `/` menu: (id, label). Ids the app handles come back as `EditorEvent::SlashCommand`.
pub const SLASH_ITEMS: &[(&str, &str)] = &[
    ("picture", "Picture"),
    ("pictureGrid", "Picture Grid"),
    ("table", "Table"),
    ("pasteTable", "Paste Table"),
    ("link", "Link"),
    ("footnote", "Footnote"),
    ("citation", "Citation"),
    ("equation", "Equation"),
    ("codeBlock", "Code Block"),
    ("divider", "Divider"),
    ("pageBreak", "Page Break"),
    ("toc", "Table of Contents"),
    ("crossref", "Cross-reference"),
    ("lorem", "Lorem Ipsum"),
    ("quote", "Quote"),
    ("callout-note", "Note"),
    ("callout-tip", "Tip"),
    ("callout-important", "Important"),
    ("callout-warning", "Warning"),
    ("callout-caution", "Caution"),
];

/// The items for what's typed after the `/`: labels starting with it first, then any
/// word of the label, then anywhere in it (case aside).
pub fn slash_matches(query: &str) -> Vec<(&'static str, &'static str)> {
    let q = query.to_lowercase();
    let rank = |label: &str| {
        let l = label.to_lowercase();
        if l.starts_with(&q) {
            Some(0)
        } else if l.split([' ', '-']).any(|w| w.starts_with(&q)) {
            Some(1)
        } else if l.contains(&q) {
            Some(2)
        } else {
            None
        }
    };
    let mut out: Vec<_> = SLASH_ITEMS
        .iter()
        .filter_map(|&(id, label)| rank(label).map(|r| (r, id, label)))
        .collect();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|(_, id, label)| (id, label)).collect()
}

/// The sample pictures `LOREM` shows, stored in the document's `images/` folder.
pub const LOREM_PICTURES: &[(&str, &str)] = &[
    (
        "lorem-chart.svg",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="400" viewBox="0 0 640 400"><rect width="640" height="400" fill="#FBF6EF"/><path d="M60 40V350H610" fill="none" stroke="#8A7560" stroke-width="3"/><rect x="90" y="200" width="55" height="150" rx="4" fill="#7A9E7E"/><rect x="175" y="120" width="55" height="230" rx="4" fill="#C9853F"/><rect x="260" y="160" width="55" height="190" rx="4" fill="#7A9E7E"/><rect x="345" y="60" width="55" height="290" rx="4" fill="#C9853F"/><rect x="430" y="100" width="55" height="250" rx="4" fill="#7A9E7E"/><rect x="515" y="30" width="55" height="320" rx="4" fill="#C9853F"/><polyline points="117,180 202,120 287,150 372,80 457,110 542,50" fill="none" stroke="#3E5C76" stroke-width="4" stroke-linejoin="round"/></svg>
"##,
    ),
    (
        "lorem-landscape.svg",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360"><rect width="640" height="360" fill="#CFE3EE"/><circle cx="500" cy="90" r="45" fill="#F2C14E"/><path d="M0 260L140 120L260 230L380 100L520 240L640 160V360H0Z" fill="#6B8F71"/><path d="M0 300C160 250 320 330 640 270V360H0Z" fill="#4A6B52"/></svg>
"##,
    ),
    (
        "lorem-circles.svg",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><rect width="400" height="300" fill="#F4E9DC"/><circle cx="140" cy="150" r="90" fill="#C9853F" fill-opacity="0.8"/><circle cx="260" cy="150" r="90" fill="#3E5C76" fill-opacity="0.7"/></svg>
"##,
    ),
    (
        "lorem-stripes.svg",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><rect width="400" height="300" fill="#E8EFE6"/><rect x="30" y="40" width="40" height="220" rx="20" fill="#7A9E7E"/><rect x="102" y="40" width="40" height="220" rx="20" fill="#C9853F"/><rect x="174" y="40" width="40" height="220" rx="20" fill="#3E5C76"/><rect x="246" y="40" width="40" height="220" rx="20" fill="#B5585A"/><rect x="318" y="40" width="40" height="220" rx="20" fill="#F2C14E"/></svg>
"##,
    ),
];

/// Sample content for trying out a template: headings, text, footnotes, math, figures,
/// tables, code and callouts.
pub const LOREM: &str = r##"# Introduction

Lorem ipsum dolor sit amet, consectetur adipiscing elit. **Sed do eiusmod** tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. As @fig:lorem-chart shows, duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur.

Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.[^lorem-source] Curabitur pretium tincidunt lacus, _nulla gravida orci_ a odio. Nullam varius, turpis et commodo pharetra, est eros bibendum elit, nec luctus magna felis sollicitudin mauris.

[^lorem-source]: Cicero, _De finibus bonorum et malorum_, 45 BC. Nam libero tempore, cum soluta nobis est eligendi optio.

![Lorem ipsum dolor sit amet, by quarter.](images/lorem-chart.svg){#fig:lorem-chart width=70%}

## Background

Integer in mauris eu nibh euismod gravida. Duis ac tellus et risus vulputate vehicula. Donec lobortis risus a elit. Etiam tempor. Ut ullamcorper, ligula eu tempor congue, eros est euismod turpis, id tincidunt sapien risus a quam.

- Maecenas fermentum consequat mi.
- Donec fermentum, pellentesque malesuada nulla.
- Aliquam erat volutpat, nunc tincidunt.

### Prior work

Pellentesque habitant morbi tristique senectus et netus et malesuada fames ac turpis egestas. @tbl:lorem-results summarizes vestibulum tortor quam, feugiat vitae, ultricies eget, tempor sit amet, ante.

| Method      | Lorem | Ipsum | Dolor |
| :---------- | ----: | ----: | ----: |
| Consectetur |  12.4 |  0.81 |    37 |
| Adipiscing  |  15.9 |  0.77 |    42 |
| Elit        |  21.3 |  0.92 |    29 |
| Sed do      |   9.8 |  0.64 |    51 |

Table: Lorem ipsum results, per method {#tbl:lorem-results}

# Methods

Mauris blandit aliquet elit, eget tincidunt nibh pulvinar a. Vivamus magna justo, lacinia eget consectetur sed, convallis at tellus. Proin eget tortor risus, as in @fig:lorem-landscape.

![Vivamus suscipit tortor eget felis porttitor volutpat.](images/lorem-landscape.svg){#fig:lorem-landscape width=60%}

1. Nulla porttitor accumsan tincidunt.
2. Cras ultricies ligula sed magna dictum porta.[^lorem-method]
3. Quisque velit nisi, pretium ut lacinia in, elementum id enim.

[^lorem-method]: Temporibus autem quibusdam et aut officiis debitis aut rerum necessitatibus saepe eveniet.

Donec velit neque, auctor sit amet aliquam vel, with $\alpha \in [0, 1]$ and $n$ samples $x_1, \dots, x_n$. Ullamcorper sit amet ligula per @eq:lorem-mean:

$$
\bar{x}_\alpha = \frac{1}{n} \sum_{i=1}^{n} x_i^{\alpha}, \qquad \sigma^2 = \int_{-\infty}^{\infty} (x - \mu)^2 \, f(x) \, dx
$$ {#eq:lorem-mean}

Curabitur aliquet quam id dui posuere blandit, computed as below:

```python
def mean(xs, alpha=1.0):
    return sum(x ** alpha for x in xs) / len(xs)
```

> [!TIP] Nota bene
> Praesent sapien massa, convallis a pellentesque nec, egestas non nisi. Vivamus magna justo, lacinia eget consectetur sed.

## Materials

Sed porttitor lectus nibh. Curabitur arcu erat, accumsan id imperdiet et, porttitor at sem. @fig:lorem-grid pairs two vivamus suscipit, and @tbl:lorem-materials lists the rest.

![Circles](images/lorem-circles.svg)
![Stripes](images/lorem-stripes.svg)
Figure: Donec rutrum congue leo eget malesuada {#fig:lorem-grid columns=2}

| Material   | Quantity | Notes                    |
| :--------- | :------: | :----------------------- |
| Praesent   |    3     | Sapien massa convallis   |
| Vestibulum |    12    | Ante ipsum primis        |
| Cras       |    7     | Ultricies ligula sed     |

Table: Lorem ipsum materials {#tbl:lorem-materials}

# Conclusion

Nulla quis lorem ut libero malesuada feugiat. Donec sollicitudin molestie malesuada. Quisque velit nisi, pretium ut lacinia in, elementum id enim.

> Curabitur non nulla sit amet nisl tempus convallis quis ac lectus.

Vestibulum ac diam sit amet quam vehicula elementum sed sit amet dui. Lorem ipsum dolor sit amet, consectetur adipiscing elit."##;

/// Rows laid out as a Markdown table with padded columns, the first row the header.
pub fn write_table(rows: &[Vec<String>]) -> String {
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            (0..n)
                .map(|i| {
                    r.get(i)
                        .map_or(String::new(), |c| c.replace('|', "\\|").replace('\n', " "))
                })
                .collect()
        })
        .collect();
    let widths: Vec<usize> = (0..n)
        .map(|i| {
            rows.iter()
                .map(|r| r[i].chars().count())
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect();
    let line = |r: &Vec<String>| {
        let cells: Vec<String> = r
            .iter()
            .zip(&widths)
            .map(|(c, &w)| format!("{c}{}", " ".repeat(w - c.chars().count())))
            .collect();
        format!("| {} |", cells.join(" | "))
    };
    let delim: Vec<String> = widths
        .iter()
        .map(|&w| format!(" {} ", "-".repeat(w)))
        .collect();
    let mut out = vec![line(&rows[0]), format!("|{}|", delim.join("|"))];
    out.extend(rows[1..].iter().map(line));
    out.join("\n")
}

/// A Markdown table from pasted cells: tab-separated rows (from a spreadsheet) or an
/// HTML `<table>`; None for anything else.
pub fn paste_table_from(text: &str) -> Option<String> {
    let rows = if text.to_ascii_lowercase().contains("<table") {
        html_rows(text)
    } else {
        let src = text.replace("\r\n", "\n");
        let src = src.trim_end_matches('\n');
        if !src.contains('\t') {
            return None;
        }
        tsv_rows(src)
    };
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|r| r.iter().any(|c| !c.is_empty()))
        .collect();
    if rows.len() < 2 && rows.first().is_none_or(|r| r.len() < 2) {
        return None;
    }
    Some(write_table(&rows))
}

/// Tab-separated rows; quoted cells may hold tabs, newlines and `""` for a quote.
fn tsv_rows(src: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                cell.push(c);
            } else if chars.peek() == Some(&'"') {
                cell.push('"');
                chars.next();
            } else {
                quoted = false;
            }
        } else if c == '"' && cell.trim().is_empty() {
            cell.clear();
            quoted = true;
        } else if c == '\t' {
            row.push(cell.trim().to_string());
            cell.clear();
        } else if c == '\n' {
            row.push(cell.trim().to_string());
            rows.push(std::mem::take(&mut row));
            cell.clear();
        } else {
            cell.push(c);
        }
    }
    row.push(cell.trim().to_string());
    rows.push(row);
    rows
}

/// The first `<table>`'s rows: each `<tr>`'s `<td>`/`<th>` text, tags dropped.
fn html_rows(html: &str) -> Vec<Vec<String>> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<table").unwrap_or(0);
    let end = lower[start..]
        .find("</table")
        .map_or(html.len(), |e| start + e);
    let mut rows = Vec::new();
    let mut at = start;
    while let Some(tr) = lower[at..end].find("<tr") {
        let tr = at + tr;
        let tr_end = lower[tr + 3..end].find("<tr").map_or(end, |e| tr + 3 + e);
        let mut row = Vec::new();
        let mut c = tr;
        while let Some(td) = find_cell(&lower[c..tr_end]) {
            let open = c + td;
            let Some(gt) = lower[open..tr_end].find('>') else {
                break;
            };
            let body = open + gt + 1;
            let close = find_cell(&lower[body..tr_end])
                .map_or(tr_end, |e| body + e)
                .min(lower[body..tr_end].find("</t").map_or(tr_end, |e| body + e));
            row.push(html_text(&html[body..close]));
            c = close;
        }
        rows.push(row);
        at = tr_end;
    }
    rows
}

fn find_cell(s: &str) -> Option<usize> {
    [s.find("<td"), s.find("<th")].into_iter().flatten().min()
}

fn html_text(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_from_pasted_cells() {
        assert_eq!(
            paste_table_from("Name\tQty\nApple\t3\n\"a\tb\"\t10\n").as_deref(),
            Some("| Name  | Qty |\n| ----- | --- |\n| Apple | 3   |\n| a\tb   | 10  |")
        );
        let html = "<meta><table><tr><th>A</th><th>B &amp; C</th></tr>\
                    <tr><td><b>1</b></td><td>x|y</td></tr></table>";
        assert_eq!(
            paste_table_from(html).as_deref(),
            Some("| A   | B & C |\n| --- | ----- |\n| 1   | x\\|y  |")
        );
        assert_eq!(paste_table_from("just text"), None);
        assert_eq!(
            paste_table_from("one\ttwo").as_deref(),
            Some("| one | two |\n| --- | --- |")
        );
    }

    #[test]
    fn slash_filtering() {
        let ids = |q| {
            slash_matches(q)
                .into_iter()
                .map(|x| x.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("pic"), ["picture", "pictureGrid"]);
        assert_eq!(ids("break"), ["pageBreak"]);
        assert!(ids("").len() == SLASH_ITEMS.len());
        assert!(ids("zzz").is_empty());
    }
}
