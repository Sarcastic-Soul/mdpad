//! Formatted view of a JSON file, shown in the preview pane.
//!
//! The preview pane renders markdown, so the formatted JSON goes in as one
//! fenced `json` code block: that gives syntax colors, a copy button and
//! scrolling for free. The editor keeps the file's own text untouched.

/// Markdown for the preview of `text`: the JSON pretty-printed with keys in
/// their original order and numbers written exactly as in the file, or the
/// parse error and the raw text when it is not valid JSON.
pub fn preview_markdown(text: &str) -> String {
    if text.trim().is_empty() {
        return "*Empty file.*".into();
    }
    match serde_json::from_str::<serde::de::IgnoredAny>(text) {
        Ok(_) => code_block(&pretty(text)),
        Err(err) => format!(
            "**Not valid JSON:** {} (line {}, column {}).\n\n{}",
            error_message(&err),
            err.line(),
            err.column(),
            code_block(text)
        ),
    }
}

/// serde_json's message without its trailing " at line X column Y".
fn error_message(err: &serde_json::Error) -> String {
    let message = err.to_string();
    match message.rfind(" at line ") {
        Some(index) => message[..index].to_string(),
        None => message,
    }
}

/// A fenced code block longer than any run of backticks inside `code`.
fn code_block(code: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for ch in code.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest.max(2) + 1);
    format!(
        "{fence}json\n{}\n{fence}\n",
        code.trim_end_matches(['\n', '\r'])
    )
}

/// Re-indent valid JSON with two spaces. Works on the characters rather than
/// a parsed value, so key order, duplicate keys and number spelling stay as
/// written.
fn pretty(text: &str) -> String {
    const INDENT: &str = "  ";
    let mut out = String::with_capacity(text.len() * 2);
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        for _ in 0..depth {
            out.push_str(INDENT);
        }
    };

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                out.push('"');
                while let Some(ch) = chars.next() {
                    out.push(ch);
                    match ch {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '{' | '[' => {
                let close = if ch == '{' { '}' } else { ']' };
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                out.push(ch);
                if chars.next_if_eq(&close).is_some() {
                    out.push(close);
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(ch);
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            ch if ch.is_whitespace() || ch == '\u{feff}' => {}
            ch => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn pretty_keeps_order_and_numbers() {
        let text = r#"{"b":1.50,"a":[1, 2,{}],"c":{ },"d":[ ],"e":"x, {y}: \"z\""}"#;
        assert_eq!(
            pretty(text),
            "{\n  \"b\": 1.50,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"c\": {},\n  \"d\": [],\n  \"e\": \"x, {y}: \\\"z\\\"\"\n}"
        );
    }

    #[::core::prelude::v1::test]
    fn pretty_output_is_same_json() {
        let text = "[ {\"k\" : null, \"t\":true}, \"\\\\\", -1e5 ]\n";
        let a: serde_json::Value = serde_json::from_str(text).unwrap();
        let b: serde_json::Value = serde_json::from_str(&pretty(text)).unwrap();
        assert_eq!(a, b);
    }

    #[::core::prelude::v1::test]
    fn invalid_json_shows_error_and_raw_text() {
        let preview = preview_markdown("{\"a\": 1,}");
        assert!(preview.starts_with("**Not valid JSON:**"));
        assert!(preview.contains("line 1"));
        assert!(preview.contains("```json\n{\"a\": 1,}\n```"));
    }

    #[::core::prelude::v1::test]
    fn fence_is_longer_than_backticks_inside() {
        let preview = preview_markdown(r#"{"a": "```"}"#);
        assert!(preview.starts_with("````json\n"));
    }
}
