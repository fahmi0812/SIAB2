#![forbid(unsafe_code)]
//! Spreadsheet formula-injection sanitization matching SIAB2 `sanitizeSpreadsheetText`.

use std::borrow::Cow;

/// Prefix text with `'` if it matches SIAB2's `/^(?:[\t\r]|\s*[=+\-@])/`.
///
/// Returns `Cow::Borrowed` with zero heap allocations when the input is already safe.
pub fn sanitize_spreadsheet_text(value: &str) -> Cow<'_, str> {
    if needs_formula_prefix(value) {
        let mut sanitized = String::with_capacity(value.len() + 1);
        sanitized.push('\'');
        sanitized.push_str(value);
        Cow::Owned(sanitized)
    } else {
        Cow::Borrowed(value)
    }
}

fn needs_formula_prefix(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };

    if matches!(first, '\t' | '\r') {
        return true;
    }

    if matches!(first, '=' | '+' | '-' | '@') {
        return true;
    }

    if is_js_whitespace(first) {
        for ch in chars {
            if is_js_whitespace(ch) {
                continue;
            }
            return matches!(ch, '=' | '+' | '-' | '@');
        }
    }

    false
}

#[inline]
fn is_js_whitespace(ch: char) -> bool {
    ch.is_whitespace() || ch == '\u{FEFF}'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_formula_triggers_and_control_prefixes() {
        let cases = [
            ("=CMD()", "'=CMD()"),
            ("+1+1", "'+1+1"),
            ("-1-1", "'-1-1"),
            ("@SUM(A1:A5)", "'@SUM(A1:A5)"),
            ("\t=HYPERLINK(\"http://evil.invalid\")", "'\t=HYPERLINK(\"http://evil.invalid\")"),
            ("\tplain", "'\tplain"),
            ("\rplain", "'\rplain"),
            (" =1+2", "' =1+2"),
            ("   +2", "'   +2"),
            ("\n-3", "'\n-3"),
            ("\u{00A0}@A1", "'\u{00A0}@A1"),
        ];

        for (input, expected) in cases {
            let out = sanitize_spreadsheet_text(input);
            assert_eq!(out.as_ref(), expected, "failed for input {input:?}");
            assert!(matches!(out, Cow::Owned(_)));
        }
    }

    #[test]
    fn borrows_safe_strings_without_allocation() {
        for safe in ["", "STD-000001", "Kelas X A", " normal", "0812-3456", "a=b", "x+y"] {
            let out = sanitize_spreadsheet_text(safe);
            assert_eq!(out.as_ref(), safe);
            assert!(matches!(out, Cow::Borrowed(_)));
        }
    }
}
