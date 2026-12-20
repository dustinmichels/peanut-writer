//! Pipe tables read and written cell by cell, and tables pasted from spreadsheets (a port of
//! the original's lib/markdown/tables.ts).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub align: Vec<Align>,
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// A row split at its unescaped pipes, as GFM does (even in code spans, where a pipe is `\|`).
fn split_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    s = s.strip_prefix('|').unwrap_or(s);
    if s.ends_with('|') && !s.ends_with("\\|") {
        s = &s[..s.len() - 1];
    }
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' && it.peek() == Some(&'|') {
            cur.push_str("\\|");
            it.next();
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn escape_cell(s: &str) -> String {
    let s = s.replace('\n', " ");
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        if c == '|' && prev != '\\' {
            out.push('\\');
        }
        out.push(c);
        prev = c;
    }
    out.trim().to_string()
}

impl Table {
    /// Reads a pipe table: header, delimiter row, rows.
    pub fn parse(src: &str) -> Table {
        let lines: Vec<&str> = src.lines().filter(|l| !l.trim().is_empty()).collect();
        let header = split_row(lines.first().copied().unwrap_or(""));
        let n = header.len();
        let fit = |mut r: Vec<String>| {
            r.resize(n, String::new());
            r
        };
        let mut align: Vec<Align> = split_row(lines.get(1).copied().unwrap_or(""))
            .iter()
            .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                (true, false) => Align::Left,
                _ => Align::None,
            })
            .collect();
        align.resize(n, Align::None);
        Table {
            header,
            align,
            rows: lines.iter().skip(2).map(|l| fit(split_row(l))).collect(),
        }
    }

    /// `cols` columns headed "Column 1"…, and `rows` empty rows.
    pub fn empty(cols: usize, rows: usize) -> Table {
        Table {
            align: vec![Align::None; cols],
            header: (1..=cols).map(|i| format!("Column {i}")).collect(),
            rows: vec![vec![String::new(); cols]; rows],
        }
    }

    pub fn cols(&self) -> usize {
        self.header.len()
    }

    /// The table laid out with padded columns.
    pub fn markdown(&self) -> String {
        let n = self.cols();
        let rows: Vec<Vec<String>> = std::iter::once(&self.header)
            .chain(&self.rows)
            .map(|r| {
                (0..n)
                    .map(|i| escape_cell(r.get(i).map_or("", |s| s)))
                    .collect()
            })
            .collect();
        let len = |s: &str| s.chars().count();
        let widths: Vec<usize> = (0..n)
            .map(|i| rows.iter().map(|r| len(&r[i])).max().unwrap_or(0).max(3))
            .collect();
        let al = |i: usize| self.align.get(i).copied().unwrap_or_default();
        let pad = |s: &str, w: usize, a: Align| {
            let gap = w - len(s);
            match a {
                Align::Right => format!("{}{s}", " ".repeat(gap)),
                Align::Center => format!("{}{s}{}", " ".repeat(gap / 2), " ".repeat(gap - gap / 2)),
                _ => format!("{s}{}", " ".repeat(gap)),
            }
        };
        let line = |r: &[String]| {
            let cells: Vec<String> = r
                .iter()
                .enumerate()
                .map(|(i, c)| pad(c, widths[i], al(i)))
                .collect();
            format!("| {} |", cells.join(" | "))
        };
        let delim: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(i, &w)| match al(i) {
                Align::Center => format!(" :{}: ", "-".repeat(w - 2)),
                Align::Right => format!(" {}: ", "-".repeat(w - 1)),
                Align::Left => format!(" :{} ", "-".repeat(w - 1)),
                Align::None => format!(" {} ", "-".repeat(w)),
            })
            .collect();
        std::iter::once(line(&rows[0]))
            .chain([format!("|{}|", delim.join("|"))])
            .chain(rows[1..].iter().map(|r| line(r)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An empty row at `at` (0 is the first under the header).
    pub fn insert_row(&mut self, at: usize) {
        let at = at.min(self.rows.len());
        self.rows.insert(at, vec![String::new(); self.cols()]);
    }

    /// Deletes row `at`, keeping one.
    pub fn delete_row(&mut self, at: usize) {
        if self.rows.len() > 1 && at < self.rows.len() {
            self.rows.remove(at);
        }
    }

    /// An empty column at `at`.
    pub fn insert_col(&mut self, at: usize) {
        let at = at.min(self.cols());
        self.header.insert(at, String::new());
        self.align.insert(at, Align::None);
        for r in &mut self.rows {
            r.insert(at, String::new());
        }
    }

    /// Deletes column `at`, keeping one.
    pub fn delete_col(&mut self, at: usize) {
        if self.cols() > 1 && at < self.cols() {
            self.header.remove(at);
            self.align.remove(at);
            for r in &mut self.rows {
                r.remove(at);
            }
        }
    }

    /// Text copied from a spreadsheet (tab-separated) or CSV (comma or semicolon) as a table
    /// whose first row is the header; quoted cells may hold delimiters, newlines and `""`. None
    /// when there's nothing in it.
    pub fn parse_delimited(text: &str) -> Option<Table> {
        let src = text.replace("\r\n", "\n").replace('\r', "\n");
        let src = src.trim_end_matches('\n');
        if src.trim().is_empty() {
            return None;
        }
        let first = src.split('\n').next().unwrap_or("");
        let sep = if src.contains('\t') {
            '\t'
        } else if first.matches(';').count() > first.matches(',').count() {
            ';'
        } else {
            ','
        };
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row = Vec::new();
        let mut cell = String::new();
        let mut quoted = false;
        let mut it = src.chars().peekable();
        while let Some(c) = it.next() {
            if quoted {
                if c != '"' {
                    cell.push(c);
                } else if it.peek() == Some(&'"') {
                    cell.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else if c == '"' && cell.trim().is_empty() {
                cell.clear();
                quoted = true;
            } else if c == sep {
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
        let kept: Vec<Vec<String>> = rows
            .into_iter()
            .filter(|r| r.iter().any(|c| !c.is_empty()))
            .collect();
        let n = kept.iter().map(Vec::len).max()?;
        let fit = |r: &Vec<String>| {
            let mut r = r.clone();
            r.resize(n, String::new());
            r
        };
        Some(Table {
            align: vec![Align::None; n],
            header: fit(&kept[0]),
            rows: if kept.len() > 1 {
                kept[1..].iter().map(fit).collect()
            } else {
                vec![vec![String::new(); n]]
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes() {
        let t = Table::parse("| Name | Qty |  |\n|:---|---:|:-:|\n| a \\| b | 1 |\n| c |\n");
        assert_eq!(t.header, ["Name", "Qty", ""]);
        assert_eq!(t.align, [Align::Left, Align::Right, Align::Center]);
        assert_eq!(t.rows, [vec!["a \\| b", "1", ""], vec!["c", "", ""]]);
        assert_eq!(
            t.markdown(),
            "| Name   | Qty |     |\n| :----- | --: | :-: |\n| a \\| b |   1 |     |\n| c      |     |     |"
        );
        assert_eq!(Table::parse(&t.markdown()), t);
    }

    #[test]
    fn edits_rows_and_columns() {
        let mut t = Table::empty(2, 1);
        t.rows[0] = vec!["a".into(), "b".into()];
        t.insert_col(1);
        t.align[1] = Align::Center;
        assert_eq!(t.rows[0], ["a", "", "b"]);
        t.insert_row(0);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.rows[0], ["", "", ""]);
        t.delete_row(0);
        t.delete_row(0); // keeps the last
        assert_eq!(t.rows, [vec!["a", "", "b"]]);
        t.delete_col(0);
        assert_eq!(t.header, ["", "Column 2"]);
        assert_eq!(t.align, [Align::Center, Align::None]);
        t.delete_col(0);
        t.delete_col(0);
        assert_eq!(t.cols(), 1);
    }

    #[test]
    fn pasted_cells() {
        let t = Table::parse_delimited("Name\tNote\r\nAda\t\"two\nlines, \"\"quoted\"\"\"\r\n\r\n")
            .unwrap();
        assert_eq!(t.header, ["Name", "Note"]);
        assert_eq!(t.rows, [vec!["Ada", "two\nlines, \"quoted\""]]);
        let t = Table::parse_delimited("a;b;c\n1;2").unwrap();
        assert_eq!(t.rows, [vec!["1", "2", ""]]);
        let t = Table::parse_delimited("x,y").unwrap();
        assert_eq!(t.rows, [vec!["", ""]]);
        assert!(Table::parse_delimited(" \n\n").is_none());
    }
}
