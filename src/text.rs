use core::fmt::{self, Write};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) fn width(text: &str) -> usize {
    let mut parts = text.split(char::is_control);
    let mut total = parts.next().map_or(0, UnicodeWidthStr::width);
    for part in parts {
        total = total.saturating_add(1).saturating_add(part.width());
    }
    total
}

pub(crate) fn prefix(text: &str, max_width: usize) -> &str {
    if width(text) <= max_width {
        return text;
    }
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let next = index + ch.len_utf8();
        if width(&text[..next]) > max_width {
            break;
        }
        end = next;
    }
    &text[..end]
}

pub(crate) fn suffix(text: &str, max_width: usize) -> &str {
    let mut start = text.len();
    for (index, _) in text.char_indices().rev() {
        if width(&text[index..]) > max_width {
            break;
        }
        start = index;
    }
    let suffix = &text[start..];
    suffix.trim_start_matches(|ch: char| !ch.is_control() && ch.width() == Some(0))
}

pub(crate) fn write_text<W: Write>(output: &mut W, text: &str) -> fmt::Result {
    let mut start = 0;
    for (index, ch) in text.char_indices() {
        if ch.is_control() {
            output.write_str(&text[start..index])?;
            output.write_char(' ')?;
            start = index + ch.len_utf8();
        }
    }
    output.write_str(&text[start..])
}
