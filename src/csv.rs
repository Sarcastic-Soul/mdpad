//! Table view of a CSV or TSV file, shown in the preview pane.
//!
//! The preview pane renders markdown, so the file becomes a markdown table:
//! the first row is the header, number columns are right-aligned, and cell
//! text is escaped so it shows exactly as written.

/// Rows past this are left out of the preview, to keep it fast.
const MAX_ROWS: usize = 2000;

/// Markdown for the preview of a file with fields split by `separator`.
pub fn preview_markdown(text: &str, separator: char) -> String {
    let rows = parse(text, separator);
    let Some((header, body)) = rows.split_first() else {
        return "*Empty file.*".into();
    };
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let shown = &body[..body.len().min(MAX_ROWS)];

    let mut out = String::with_capacity(text.len() * 2);
    let push_row = |out: &mut String, row: &[String]| {
        out.push('|');
        for column in 0..columns {
            out.push(' ');
            out.push_str(&escape(row.get(column).map_or("", String::as_str)));
            out.push_str(" |");
        }
        out.push('\n');
    };
    push_row(&mut out, header);
    out.push('|');
    for column in 0..columns {
        let numeric = is_number_column(shown, column);
        out.push_str(if numeric { " ---: |" } else { " --- |" });
    }
    out.push('\n');
    for row in shown {
        push_row(&mut out, row);
    }

    let skipped = body.len() - shown.len();
    out.push_str(&format!(
        "\n*{} {} × {columns} {}*",
        body.len(),
        if body.len() == 1 { "row" } else { "rows" },
        if columns == 1 { "column" } else { "columns" },
    ));
    if skipped > 0 {
        out.push_str(&format!(
            " *(showing the first {MAX_ROWS}; open in Edit to see all)*"
        ));
    }
    out.push('\n');
    out
}

/// A column is numeric when it has at least one value and every non-empty
/// cell is a number.
fn is_number_column(rows: &[Vec<String>], column: usize) -> bool {
    let mut cells = rows
        .iter()
        .filter_map(|row| row.get(column))
        .map(|cell| cell.trim())
        .filter(|cell| !cell.is_empty())
        .peekable();
    cells.peek().is_some() && cells.all(is_number)
}

/// `12`, `-3.5`, `1,000`, `2e6`; not words such as `inf` or `NaN`.
fn is_number(cell: &str) -> bool {
    let digits = cell
        .strip_prefix(['+', '-'])
        .unwrap_or(cell)
        .replace(',', "");
    digits.starts_with(|ch: char| ch.is_ascii_digit() || ch == '.') && digits.parse::<f64>().is_ok()
}

/// Cell text that shows as written inside a markdown table: every ASCII
/// punctuation mark is backslash-escaped, and line breaks become spaces.
fn escape(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    for ch in cell.chars() {
        match ch {
            '\r' => {}
            '\n' => out.push(' '),
            ch if ch.is_ascii_punctuation() => {
                out.push('\\');
                out.push(ch);
            }
            ch => out.push(ch),
        }
    }
    out
}

/// Split CSV text into rows of fields (RFC 4180): fields in double quotes may
/// hold the separator, line breaks, and `""` for a quote. Blank lines are
/// skipped.
fn parse(text: &str, separator: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();

    let end_row = |row: &mut Vec<String>, field: &mut String, rows: &mut Vec<Vec<String>>| {
        row.push(std::mem::take(field));
        let row = std::mem::take(row);
        if !(row.len() == 1 && row[0].is_empty()) {
            rows.push(row);
        }
    };

    while let Some(ch) = chars.next() {
        if quoted {
            match ch {
                '"' if chars.next_if_eq(&'"').is_some() => field.push('"'),
                '"' => quoted = false,
                ch => field.push(ch),
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => quoted = true,
            ch if ch == separator => row.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => end_row(&mut row, &mut field, &mut rows),
            ch => field.push(ch),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        end_row(&mut row, &mut field, &mut rows);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn parse_handles_quotes_and_line_breaks() {
        let text = "name,note\r\n\"Doe, Jane\",\"said \"\"hi\"\"\nthen left\"\n\nx,\n";
        assert_eq!(
            parse(text, ','),
            vec![
                vec!["name", "note"],
                vec!["Doe, Jane", "said \"hi\"\nthen left"],
                vec!["x", ""],
            ]
        );
    }

    #[::core::prelude::v1::test]
    fn table_pads_short_rows_and_right_aligns_numbers() {
        let preview = preview_markdown("item,qty,price\napple,3,1.50\npear\n", ',');
        assert_eq!(
            preview,
            "| item | qty | price |\n| --- | ---: | ---: |\n| apple | 3 | 1\\.50 |\n| pear |  |  |\n\n*2 rows × 3 columns*\n"
        );
    }

    #[::core::prelude::v1::test]
    fn cells_are_escaped() {
        let preview = preview_markdown("a\n*not bold* | `x`\n", ',');
        assert!(preview.contains("| \\*not bold\\* \\| \\`x\\` |"));
    }

    #[::core::prelude::v1::test]
    fn tsv_uses_tabs() {
        assert_eq!(parse("a\tb,c\n", '\t'), vec![vec!["a", "b,c"]]);
    }
}
