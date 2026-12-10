//! Text edits behind editor shortcuts: markdown lists, emphasis, links, and
//! line operations.
//!
//! Every function here is pure: it takes the document text and the selection
//! (UTF-8 byte offsets) and returns an [`Edit`]: the byte range to replace,
//! the new text, and the selection to set afterwards. The workspace applies
//! edits to the editor, which keeps them undoable.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Byte range of the old text to replace.
    pub range: Range<usize>,
    pub text: String,
    /// Selection after the edit, in the new text.
    pub select: Range<usize>,
}

/// List or quote marker at the start of a line: indent, marker, spacing,
/// optional task box.
static LIST_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<indent>[ \t]*)(?:(?P<bullet>[-*+])|(?P<number>\d{1,9})(?P<delim>[.)]))(?P<space>[ \t]+)(?P<task>\[[ xX]\][ \t]+)?").unwrap()
});
static QUOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?P<prefix>[ \t]*(?:>[ \t]?)+)").unwrap());

/// Byte offset where the line containing `offset` starts.
fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map_or(0, |index| index + 1)
}

/// Byte offset where the line containing `offset` ends (before its `\n`).
fn line_end(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index)
}

/// What Enter should do on a markdown list or quote line, if anything special.
///
/// - On `- item` / `1. item` / `- [x] item` / `> quote`, start the next item
///   (numbers count up, task boxes start unchecked).
/// - On an item with no text, remove the marker and end the list.
pub fn markdown_enter(text: &str, cursor: usize) -> Option<Edit> {
    let start = line_start(text, cursor);
    let end = line_end(text, cursor);
    let line = &text[start..end];
    let after_cursor = &text[cursor..end];

    let prefix = if let Some(caps) = LIST_ITEM.captures(line) {
        let marker_len = caps.get(0).unwrap().end();
        if start + marker_len > cursor {
            // Cursor is inside the marker itself: behave like a plain Enter.
            return None;
        }
        if line[marker_len..].trim().is_empty() {
            return Some(end_list(start, end));
        }
        let indent = &caps["indent"];
        let space = &caps["space"];
        let marker = match (caps.name("bullet"), caps.name("number")) {
            (Some(bullet), _) => bullet.as_str().to_string(),
            (None, Some(number)) => {
                let next = number.as_str().parse::<u64>().ok()?.saturating_add(1);
                format!("{next}{}", &caps["delim"])
            }
            (None, None) => return None,
        };
        let task = if caps.name("task").is_some() {
            "[ ] "
        } else {
            ""
        };
        format!("{indent}{marker}{space}{task}")
    } else if let Some(caps) = QUOTE.captures(line) {
        let prefix = caps["prefix"].to_string();
        if start + prefix.len() > cursor {
            return None;
        }
        if line[prefix.len()..].trim().is_empty() {
            return Some(end_list(start, end));
        }
        prefix
    } else {
        return None;
    };

    // Text after the cursor moves to the new item, leading spaces dropped.
    let moved = after_cursor.trim_start();
    let new_text = format!("\n{prefix}{moved}");
    let caret = cursor + 1 + prefix.len();
    Some(Edit {
        range: cursor..end,
        text: new_text,
        select: caret..caret,
    })
}

fn end_list(start: usize, end: usize) -> Edit {
    Edit {
        range: start..end,
        text: String::new(),
        select: start..start,
    }
}

/// Wrap the selection in `marker` (`**`, `*`, `` ` ``), or remove it when the
/// selection is already wrapped. With no selection, insert a pair and put the
/// caret between them.
pub fn toggle_wrap(text: &str, selection: Range<usize>, marker: &str) -> Edit {
    let len = marker.len();
    let selected = &text[selection.clone()];

    // The selection includes the markers: `**bold**` selected.
    if selected.len() >= 2 * len && selected.starts_with(marker) && selected.ends_with(marker) {
        let inner = &selected[len..selected.len() - len];
        return Edit {
            range: selection.clone(),
            text: inner.to_string(),
            select: selection.start..selection.start + inner.len(),
        };
    }
    // The markers sit just outside the selection: `**[bold]**`.
    if selection.start >= len
        && text[..selection.start].ends_with(marker)
        && text[selection.end..].starts_with(marker)
        && !selection.is_empty()
    {
        let start = selection.start - len;
        return Edit {
            range: start..selection.end + len,
            text: selected.to_string(),
            select: start..start + selected.len(),
        };
    }

    let start = selection.start + len;
    Edit {
        range: selection.clone(),
        text: format!("{marker}{selected}{marker}"),
        select: start..start + selected.len(),
    }
}

/// Whether `text` looks like a single web address.
pub fn is_url(text: &str) -> bool {
    let text = text.trim();
    (text.starts_with("http://") || text.starts_with("https://") || text.starts_with("mailto:"))
        && !text.chars().any(char::is_whitespace)
        && text.len() > 8
}

/// Turn the selection into `[selection](url)`. Without a URL the caret goes
/// between the parentheses; without a selection it goes between the brackets.
pub fn make_link(text: &str, selection: Range<usize>, url: Option<&str>) -> Edit {
    let label = &text[selection.clone()];
    let url = url.map(str::trim).unwrap_or("");
    let new_text = format!("[{label}]({url})");
    let start = selection.start;
    let select = if label.is_empty() {
        start + 1..start + 1
    } else if url.is_empty() {
        let caret = start + label.len() + 3;
        caret..caret
    } else {
        let end = start + new_text.len();
        end..end
    };
    Edit {
        range: selection,
        text: new_text,
        select,
    }
}

/// The full lines touched by the selection, without the last `\n`. A
/// selection that ends at the very start of a line does not include that line.
fn line_block(text: &str, selection: &Range<usize>) -> Range<usize> {
    let start = line_start(text, selection.start);
    let mut end_offset = selection.end;
    if selection.end > selection.start && text[..selection.end].ends_with('\n') {
        end_offset -= 1;
    }
    let end = line_end(text, end_offset.max(start));
    start..end
}

/// The selection for "select line": the selected lines with their line
/// break. When whole lines are already selected, the next line is added, so
/// pressing it again keeps going down.
pub fn select_lines(text: &str, selection: Range<usize>) -> Range<usize> {
    let block = line_block(text, &selection);
    let whole = block.start..(block.end + 1).min(text.len());
    if whole != selection || selection.end >= text.len() {
        return whole;
    }
    let next_end = line_end(text, selection.end);
    selection.start..(next_end + 1).min(text.len())
}

pub fn duplicate_lines(text: &str, selection: Range<usize>) -> Edit {
    let block = line_block(text, &selection);
    let lines = &text[block.clone()];
    let shift = lines.len() + 1;
    Edit {
        range: block.end..block.end,
        text: format!("\n{lines}"),
        select: selection.start + shift..selection.end + shift,
    }
}

pub fn delete_lines(text: &str, selection: Range<usize>) -> Edit {
    let block = line_block(text, &selection);
    // Take the newline after the block, or before it for the last line.
    let range = if block.end < text.len() {
        block.start..block.end + 1
    } else if block.start > 0 {
        block.start - 1..block.end
    } else {
        block.clone()
    };
    let caret = range.start.min(text.len() - range.len());
    let caret = if block.end >= text.len() && block.start > 0 {
        line_start(&text[..range.start], range.start)
    } else {
        caret
    };
    Edit {
        range,
        text: String::new(),
        select: caret..caret,
    }
}

/// Swap the selected lines with the line above (`up`) or below.
pub fn move_lines(text: &str, selection: Range<usize>, up: bool) -> Option<Edit> {
    let block = line_block(text, &selection);
    let lines = &text[block.clone()];
    if up {
        if block.start == 0 {
            return None;
        }
        let above_start = line_start(text, block.start - 1);
        let above = &text[above_start..block.start - 1];
        let shift = above.len() + 1;
        Some(Edit {
            range: above_start..block.end,
            text: format!("{lines}\n{above}"),
            select: selection.start - shift..selection.end - shift,
        })
    } else {
        if block.end >= text.len() {
            return None;
        }
        let below_end = line_end(text, block.end + 1);
        let below = &text[block.end + 1..below_end];
        let shift = below.len() + 1;
        Some(Edit {
            range: block.start..below_end,
            text: format!("{below}\n{lines}"),
            select: selection.start + shift..selection.end + shift,
        })
    }
}

/// How a file type writes a line comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentStyle {
    Line(&'static str),
    /// Wrap each line, as in HTML and markdown: `<!-- line -->`.
    Wrap(&'static str, &'static str),
}

pub fn comment_style(language: &str) -> CommentStyle {
    match language {
        "rs" | "c" | "h" | "cc" | "cpp" | "hpp" | "cs" | "java" | "kt" | "kts" | "js" | "mjs"
        | "cjs" | "jsx" | "ts" | "tsx" | "go" | "swift" | "scala" | "dart" | "zig" | "php"
        | "groovy" | "gradle" | "proto" | "jsonc" | "json5" | "sass" | "scss" | "less" => {
            CommentStyle::Line("//")
        }
        "lua" | "sql" | "hs" | "elm" | "ada" => CommentStyle::Line("--"),
        "vim" => CommentStyle::Line("\""),
        "ini" | "asm" | "s" | "lisp" | "el" | "clj" | "scm" => CommentStyle::Line(";"),
        "tex" | "sty" | "erl" | "m" => CommentStyle::Line("%"),
        "md" | "markdown" | "mdown" | "mkd" | "mdx" | "html" | "htm" | "xml" | "svg" | "vue" => {
            CommentStyle::Wrap("<!--", "-->")
        }
        "css" => CommentStyle::Wrap("/*", "*/"),
        _ => CommentStyle::Line("#"),
    }
}

/// Comment the selected lines, or uncomment them if every non-blank line is
/// already commented.
pub fn toggle_comment(text: &str, selection: Range<usize>, style: CommentStyle) -> Edit {
    let block = line_block(text, &selection);
    let lines: Vec<&str> = text[block.clone()].split('\n').collect();
    let is_commented = |line: &str| {
        let body = line.trim_start();
        match style {
            CommentStyle::Line(prefix) => body.starts_with(prefix),
            CommentStyle::Wrap(open, close) => {
                body.starts_with(open) && body.trim_end().ends_with(close)
            }
        }
    };
    let all_commented = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .all(|line| is_commented(line))
        && lines.iter().any(|line| !line.trim().is_empty());

    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);

    let new_lines: Vec<String> = lines
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                return line.to_string();
            }
            if all_commented {
                let lead = line.len() - line.trim_start().len();
                let (head, body) = line.split_at(lead);
                match style {
                    CommentStyle::Line(prefix) => {
                        let rest = &body[prefix.len()..];
                        format!("{head}{}", rest.strip_prefix(' ').unwrap_or(rest))
                    }
                    CommentStyle::Wrap(open, close) => {
                        let body = body.trim_end();
                        let inner = &body[open.len()..body.len() - close.len()];
                        let inner = inner.strip_prefix(' ').unwrap_or(inner);
                        let inner = inner.strip_suffix(' ').unwrap_or(inner);
                        format!("{head}{inner}")
                    }
                }
            } else {
                let (head, body) = line.split_at(indent.min(line.len()));
                match style {
                    CommentStyle::Line(prefix) => format!("{head}{prefix} {body}"),
                    CommentStyle::Wrap(open, close) => format!("{head}{open} {body} {close}"),
                }
            }
        })
        .collect();
    let new_text = new_lines.join("\n");
    let end = block.start + new_text.len();
    let select = if selection.is_empty() {
        // One line: keep the caret the same distance from the line's end.
        let from_end = block.end.saturating_sub(selection.start);
        let caret = end.saturating_sub(from_end).max(block.start);
        caret..caret
    } else {
        block.start..end
    };
    Edit {
        range: block,
        text: new_text,
        select,
    }
}

/// The word around `offset` (letters, digits, `_`).
pub fn word_at(text: &str, offset: usize) -> Option<Range<usize>> {
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| is_word(*ch))
        .last()
        .map_or(offset, |(index, _)| index);
    let end = text[offset..]
        .char_indices()
        .find(|(_, ch)| !is_word(*ch))
        .map_or(text.len(), |(index, _)| offset + index);
    (start < end).then_some(start..end)
}

/// The next copy of `needle` at or after `from`, wrapping to the top, that is
/// not one of `taken`.
pub fn next_occurrence(
    text: &str,
    needle: &str,
    from: usize,
    taken: &[Range<usize>],
) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let found = |start: usize| text[start..].find(needle).map(|index| start + index);
    let mut search_from = from;
    let mut wrapped = false;
    loop {
        match found(search_from) {
            Some(start) => {
                let range = start..start + needle.len();
                if !taken.contains(&range) {
                    return Some(range);
                }
                search_from = start + needle.len().max(1);
                if search_from > text.len() {
                    if wrapped {
                        return None;
                    }
                    wrapped = true;
                    search_from = 0;
                }
                if wrapped && search_from > from {
                    return None;
                }
            }
            None if !wrapped => {
                wrapped = true;
                search_from = 0;
            }
            None => return None,
        }
    }
}

/// Text written on save: optionally without trailing spaces, and optionally
/// ending in exactly one newline.
pub fn clean_for_save(text: &str, trim_trailing: bool, final_newline: bool) -> String {
    let mut out = if trim_trailing {
        text.split('\n')
            .map(|line| line.trim_end_matches([' ', '\t']))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.to_string()
    };
    if final_newline && !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Byte offset where the 0-based `line` starts (the end if past the last line).
pub fn line_offset(text: &str, line: u32) -> usize {
    if line == 0 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line as usize - 1)
        .map_or(text.len(), |(index, _)| index + 1)
}

/// Words in the text, counting runs of letters or digits.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

/// The `#anchor` name a heading gets, as on GitHub: lowercase, spaces become
/// `-`, other punctuation is dropped.
pub fn slug(title: &str) -> String {
    title
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|ch| match ch {
            ' ' => Some('-'),
            '-' | '_' => Some(ch),
            ch if ch.is_alphanumeric() => Some(ch),
            _ => None,
        })
        .collect()
}

/// A markdown heading: level 1-6, its text, and 0-based line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: usize,
    pub title: String,
    pub line: u32,
}

/// ATX headings (`# Title`), skipping fenced code blocks.
pub fn headings(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for (line_number, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        if line.len() - trimmed.len() > 3 {
            continue;
        }
        let level = trimmed.chars().take_while(|ch| *ch == '#').count();
        if !(1..=6).contains(&level) {
            continue;
        }
        let rest = &trimmed[level..];
        if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
            continue;
        }
        let title = rest.trim().trim_end_matches('#').trim().to_string();
        if !title.is_empty() {
            out.push(Heading {
                level,
                title,
                line: line_number as u32,
            });
        }
    }
    out
}

/// Parse `12` or `12:5` (1-based) into 0-based line and column.
pub fn parse_line_column(query: &str) -> Option<(u32, u32)> {
    let mut parts = query.trim().splitn(2, [':', ',']);
    let line = parts.next()?.trim().parse::<u32>().ok()?.max(1);
    let column = match parts.next() {
        Some(column) => column.trim().parse::<u32>().ok()?.max(1),
        None => 1,
    };
    Some((line - 1, column - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edit: &Edit) -> String {
        let mut out = text.to_string();
        out.replace_range(edit.range.clone(), &edit.text);
        out
    }

    #[::core::prelude::v1::test]
    fn select_lines_takes_the_line_then_grows() {
        let text = "one\ntwo\n\nfour";
        // Caret in "two": the line and its line break.
        assert_eq!(select_lines(text, 5..5), 4..8);
        // Again: add the empty line, then "four" (no line break at the end).
        assert_eq!(select_lines(text, 4..8), 4..9);
        assert_eq!(select_lines(text, 4..9), 4..13);
        // At the end of the text it stays put.
        assert_eq!(select_lines(text, 4..13), 4..13);
        // A selection inside a line, or across two, widens to whole lines.
        assert_eq!(select_lines(text, 1..2), 0..4);
        assert_eq!(select_lines(text, 2..5), 0..8);
        assert_eq!(select_lines("", 0..0), 0..0);
    }

    #[::core::prelude::v1::test]
    fn enter_continues_bullets_numbers_tasks_and_quotes() {
        let text = "- one";
        let edit = markdown_enter(text, text.len()).unwrap();
        assert_eq!(apply(text, &edit), "- one\n- ");
        assert_eq!(edit.select, 8..8);

        let text = "  9. nine";
        assert_eq!(
            apply(text, &markdown_enter(text, text.len()).unwrap()),
            "  9. nine\n  10. "
        );

        let text = "- [x] done";
        assert_eq!(
            apply(text, &markdown_enter(text, text.len()).unwrap()),
            "- [x] done\n- [ ] "
        );

        let text = "> quote";
        assert_eq!(
            apply(text, &markdown_enter(text, text.len()).unwrap()),
            "> quote\n> "
        );
    }

    #[::core::prelude::v1::test]
    fn enter_on_empty_item_ends_the_list() {
        let text = "- one\n- ";
        let edit = markdown_enter(text, text.len()).unwrap();
        assert_eq!(apply(text, &edit), "- one\n");
    }

    #[::core::prelude::v1::test]
    fn enter_mid_item_splits_it() {
        let text = "- hello world";
        let edit = markdown_enter(text, 7).unwrap();
        assert_eq!(apply(text, &edit), "- hello\n- world");
    }

    #[::core::prelude::v1::test]
    fn enter_on_plain_text_is_normal() {
        assert_eq!(markdown_enter("hello", 5), None);
        assert_eq!(markdown_enter("-not a list", 11), None);
    }

    #[::core::prelude::v1::test]
    fn wrap_and_unwrap() {
        let edit = toggle_wrap("a bold b", 2..6, "**");
        assert_eq!(apply("a bold b", &edit), "a **bold** b");
        let text = "a **bold** b";
        assert_eq!(apply(text, &toggle_wrap(text, 4..8, "**")), "a bold b");
        assert_eq!(apply(text, &toggle_wrap(text, 2..10, "**")), "a bold b");
        let edit = toggle_wrap("ab", 1..1, "*");
        assert_eq!(apply("ab", &edit), "a**b");
        assert_eq!(edit.select, 2..2);
    }

    #[::core::prelude::v1::test]
    fn links() {
        let edit = make_link("see docs", 4..8, Some("https://x.io"));
        assert_eq!(apply("see docs", &edit), "see [docs](https://x.io)");
        let edit = make_link("see docs", 4..8, None);
        assert_eq!(edit.select, 11..11);
        assert!(is_url("https://example.com/a?b=1"));
        assert!(!is_url("not a url"));
    }

    #[::core::prelude::v1::test]
    fn line_operations() {
        let text = "a\nb\nc";
        assert_eq!(apply(text, &duplicate_lines(text, 2..2)), "a\nb\nb\nc");
        assert_eq!(apply(text, &delete_lines(text, 2..2)), "a\nc");
        assert_eq!(apply(text, &delete_lines(text, 4..4)), "a\nb");
        assert_eq!(
            apply(text, &move_lines(text, 2..2, true).unwrap()),
            "b\na\nc"
        );
        assert_eq!(
            apply(text, &move_lines(text, 2..2, false).unwrap()),
            "a\nc\nb"
        );
        assert!(move_lines(text, 0..0, true).is_none());
        assert!(move_lines(text, 4..4, false).is_none());
    }

    #[::core::prelude::v1::test]
    fn comments() {
        let text = "fn a() {}\n    let b = 1;";
        let edit = toggle_comment(text, 0..text.len(), comment_style("rs"));
        let commented = apply(text, &edit);
        assert_eq!(commented, "// fn a() {}\n//     let b = 1;");
        let edit = toggle_comment(&commented, 0..commented.len(), comment_style("rs"));
        assert_eq!(apply(&commented, &edit), text);

        let text = "hello";
        let edit = toggle_comment(text, 0..0, comment_style("md"));
        assert_eq!(apply(text, &edit), "<!-- hello -->");
    }

    #[::core::prelude::v1::test]
    fn occurrences() {
        assert_eq!(word_at("foo bar", 5), Some(4..7));
        let text = "ab x ab y ab";
        assert_eq!(next_occurrence(text, "ab", 2, &[0..2]), Some(5..7));
        assert_eq!(next_occurrence(text, "ab", 12, &[10..12, 5..7]), Some(0..2));
        assert_eq!(next_occurrence(text, "ab", 0, &[0..2, 5..7, 10..12]), None);
    }

    #[::core::prelude::v1::test]
    fn finds_headings_outside_code() {
        let text = "# One\ntext\n```\n# not\n```\n## Two ##\n#nope\n    # indented code";
        let found = headings(text);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[1],
            Heading {
                level: 2,
                title: "Two".into(),
                line: 5
            }
        );
    }

    #[::core::prelude::v1::test]
    fn parses_line_column() {
        assert_eq!(parse_line_column("12"), Some((11, 0)));
        assert_eq!(parse_line_column(" 3:7 "), Some((2, 6)));
        assert_eq!(parse_line_column("0"), Some((0, 0)));
        assert_eq!(parse_line_column("x"), None);
    }

    #[::core::prelude::v1::test]
    fn slugs_and_words() {
        assert_eq!(slug("Hello, World!"), "hello-world");
        assert_eq!(slug("Phase 1: Spike"), "phase-1-spike");
        assert_eq!(word_count("one two  - three\n**four**"), 4);
        assert_eq!(line_offset("a\nbb\nc", 2), 5);
        assert_eq!(line_offset("a", 5), 1);
    }

    #[::core::prelude::v1::test]
    fn save_cleanup() {
        assert_eq!(clean_for_save("a  \nb", true, true), "a\nb\n");
        assert_eq!(clean_for_save("a  \nb\n", false, true), "a  \nb\n");
        assert_eq!(clean_for_save("", false, true), "");
    }
}
