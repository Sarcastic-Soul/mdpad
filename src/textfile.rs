//! Reading and writing text files in their own encoding and line endings.
//!
//! The editor always holds UTF-8 text with `\n` line breaks. A file's
//! encoding, byte order mark and line ending are kept in a [`FileFormat`], so
//! saving writes the file back the way it was found.

use std::borrow::Cow;
use std::path::Path;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

/// Files larger than this are not opened: the editor keeps the whole text in memory.
pub const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;

/// How much of a file to look at when deciding whether it is binary.
const BINARY_SNIFF: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileFormat {
    pub encoding: &'static Encoding,
    /// The file starts with a byte order mark.
    pub bom: bool,
    pub line_ending: LineEnding,
}

impl Default for FileFormat {
    fn default() -> Self {
        Self {
            encoding: UTF_8,
            bom: false,
            line_ending: LineEnding::Lf,
        }
    }
}

impl FileFormat {
    /// Short text for the status bar, such as "windows-1252 · CRLF". `None`
    /// for plain UTF-8 with LF, the usual case, which needs no mention.
    pub fn label(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.encoding == UTF_8 {
            if self.bom {
                parts.push("UTF-8 BOM".to_string());
            }
        } else {
            parts.push(self.encoding.name().to_string());
        }
        if self.line_ending == LineEnding::Crlf {
            parts.push("CRLF".to_string());
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// A file's text, ready for the editor, and the format to save it back in.
#[derive(Debug, Default)]
pub struct TextFile {
    pub text: String,
    pub format: FileFormat,
}

/// Read a text file, refusing very large and binary files with a message
/// fit to show the user.
pub fn read(path: &Path) -> Result<TextFile, String> {
    let name = path.display();
    let size = std::fs::metadata(path)
        .map_err(|err| format!("Could not open {name}: {err}"))?
        .len();
    if size > MAX_FILE_SIZE {
        return Err(format!(
            "{name} is {} MB, too large to open (limit {} MB).",
            size / 1024 / 1024,
            MAX_FILE_SIZE / 1024 / 1024
        ));
    }
    let bytes = std::fs::read(path).map_err(|err| format!("Could not open {name}: {err}"))?;
    decode(&bytes).ok_or_else(|| format!("{name} looks like a binary file, so it was not opened."))
}

/// Turn file bytes into editor text. `None` when the bytes look binary.
///
/// A byte order mark decides the encoding when there is one. Otherwise valid
/// UTF-8 is UTF-8, and anything else is guessed with `chardetng` (legacy
/// encodings such as windows-1252, Shift_JIS or GBK).
pub fn decode(bytes: &[u8]) -> Option<TextFile> {
    let (encoding, bom, body) = match Encoding::for_bom(bytes) {
        Some((encoding, bom_len)) => (encoding, true, &bytes[bom_len..]),
        None => {
            if bytes.iter().take(BINARY_SNIFF).any(|byte| *byte == 0) {
                return None;
            }
            let encoding = if std::str::from_utf8(bytes).is_ok() {
                UTF_8
            } else {
                let mut detector = chardetng::EncodingDetector::new();
                detector.feed(bytes, true);
                detector.guess(None, false)
            };
            (encoding, false, bytes)
        }
    };
    let (text, _) = encoding.decode_without_bom_handling(body);
    let (text, line_ending) = normalize_line_endings(text);
    Some(TextFile {
        text,
        format: FileFormat {
            encoding,
            bom,
            line_ending,
        },
    })
}

/// Turn editor text into file bytes. `None` when the text has characters
/// the encoding cannot store.
pub fn encode(text: &str, format: &FileFormat) -> Option<Vec<u8>> {
    let text: Cow<str> = match format.line_ending {
        LineEnding::Lf => Cow::Borrowed(text),
        LineEnding::Crlf => Cow::Owned(text.replace("\r\n", "\n").replace('\n', "\r\n")),
    };
    let mut out = Vec::with_capacity(text.len() + 3);
    let encoding = format.encoding;
    if encoding == UTF_16LE || encoding == UTF_16BE {
        // encoding_rs only encodes to UTF-8 for these, so do it here.
        let little = encoding == UTF_16LE;
        if format.bom {
            out.extend_from_slice(if little { &[0xFF, 0xFE] } else { &[0xFE, 0xFF] });
        }
        for unit in text.encode_utf16() {
            out.extend_from_slice(&if little {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            });
        }
    } else if encoding == UTF_8 {
        if format.bom {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        out.extend_from_slice(text.as_bytes());
    } else {
        let (bytes, _, had_errors) = encoding.encode(&text);
        if had_errors {
            return None;
        }
        out.extend_from_slice(&bytes);
    }
    Some(out)
}

/// Turn every CRLF into LF. The file's line ending is CRLF when at least half
/// its line breaks were CRLF.
fn normalize_line_endings(text: Cow<str>) -> (String, LineEnding) {
    let crlf = text.matches("\r\n").count();
    if crlf == 0 {
        return (text.into_owned(), LineEnding::Lf);
    }
    let breaks = text.matches('\n').count();
    let ending = if crlf * 2 >= breaks {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    };
    (text.replace("\r\n", "\n"), ending)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::WINDOWS_1252;

    fn round_trip(bytes: &[u8]) -> TextFile {
        let file = decode(bytes).expect("text");
        assert_eq!(encode(&file.text, &file.format).unwrap(), bytes);
        file
    }

    #[::core::prelude::v1::test]
    fn utf8_lf_is_the_default_format() {
        let file = round_trip("héllo\nworld\n".as_bytes());
        assert_eq!(file.format, FileFormat::default());
        assert_eq!(file.format.label(), None);
    }

    #[::core::prelude::v1::test]
    fn crlf_is_kept() {
        let file = round_trip(b"a\r\nb\r\n");
        assert_eq!(file.text, "a\nb\n");
        assert_eq!(file.format.line_ending, LineEnding::Crlf);
        assert_eq!(file.format.label().as_deref(), Some("CRLF"));
    }

    #[::core::prelude::v1::test]
    fn mostly_lf_becomes_lf() {
        let file = decode(b"a\nb\nc\r\n").unwrap();
        assert_eq!(file.text, "a\nb\nc\n");
        assert_eq!(file.format.line_ending, LineEnding::Lf);
    }

    #[::core::prelude::v1::test]
    fn utf8_bom_is_kept() {
        let file = round_trip(b"\xEF\xBB\xBFhi\n");
        assert_eq!(file.text, "hi\n");
        assert!(file.format.bom);
    }

    #[::core::prelude::v1::test]
    fn legacy_encoding_is_detected_and_kept() {
        let (bytes, _, _) =
            WINDOWS_1252.encode("Le café était très bon, merci beaucoup à vous.\r\n");
        let file = round_trip(&bytes);
        assert_eq!(
            file.text,
            "Le café était très bon, merci beaucoup à vous.\n"
        );
        assert_eq!(file.format.encoding, WINDOWS_1252);
        assert_eq!(file.format.label().as_deref(), Some("windows-1252 · CRLF"));
    }

    #[::core::prelude::v1::test]
    fn utf16_with_bom_is_kept() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "hi\r\nthere".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let file = round_trip(&bytes);
        assert_eq!(file.text, "hi\nthere");
        assert_eq!(file.format.encoding, UTF_16LE);
    }

    #[::core::prelude::v1::test]
    fn binary_is_refused() {
        assert!(decode(b"ELF\0\0\x01").is_none());
    }

    #[::core::prelude::v1::test]
    fn unstorable_characters_are_reported() {
        let format = FileFormat {
            encoding: WINDOWS_1252,
            ..FileFormat::default()
        };
        assert!(encode("snowman ☃", &format).is_none());
        assert!(encode("café", &format).is_some());
    }
}
