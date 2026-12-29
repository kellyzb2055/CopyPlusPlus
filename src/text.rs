use unicode_normalization::UnicodeNormalization;

/// CAJ Viewer sometimes injects these private-use characters as spurious spaces.
const CAJ_ARTIFACT: &str = "\u{e512}\u{e5cf}";

#[derive(Debug, Clone, Copy)]
pub struct ProcessOptions {
    pub merge_lines: bool,
    pub remove_spaces: bool,
    pub full_to_half: bool,
    pub remain_chinese: bool,
    pub remain_english: bool,
}

/// Returns true if `c` should NOT be followed by an inserted space when merging a line break.
/// Matches original regex: `[\n ，。？！《》\u4e00-\u9fa5]`.
#[inline]
fn is_no_space_char(c: char) -> bool {
    matches!(
        c,
        '\n' | ' ' | '，' | '。' | '？' | '！' | '《' | '》' | '\u{4e00}'..='\u{9fa5}'
    )
}

/// Processes clipboard text in O(n) time without repeated string reallocations.
pub fn process_text(input: &str, opts: ProcessOptions) -> String {
    if input.is_empty() {
        return String::new();
    }

    // Step 1: Strip CAJ artifacts.
    let cleaned = if input.contains(CAJ_ARTIFACT) {
        input.replace(CAJ_ARTIFACT, "")
    } else {
        input.to_owned()
    };

    // Step 2: Optional NFKC normalization (full-width -> half-width).
    let normalized = if opts.full_to_half {
        cleaned.nfkc().collect::<String>()
    } else {
        cleaned
    };

    if !opts.merge_lines && !opts.remove_spaces {
        return normalized;
    }

    // Step 3: Single-pass line break merging and/or space removal.
    let mut out = String::with_capacity(normalized.len());
    let mut chars = normalized.chars().peekable();
    let mut last_out: Option<char> = None;

    while let Some(c) = chars.next() {
        if opts.merge_lines && (c == '\r' || c == '\n') {
            // Treat CRLF as a single line break.
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }

            let preserve = match last_out {
                Some('。') if opts.remain_chinese => true,
                Some('.') if opts.remain_english => true,
                _ => false,
            };

            if preserve {
                out.push('\r');
                out.push('\n');
                last_out = Some('\n');
            } else if chars.peek().is_some() {
                if let Some(prev) = last_out {
                    if !is_no_space_char(prev) && !opts.remove_spaces {
                        out.push(' ');
                        last_out = Some(' ');
                    }
                }
            }
            continue;
        }

        if opts.remove_spaces && c == ' ' {
            continue;
        }

        out.push(c);
        last_out = Some(c);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_opts() -> ProcessOptions {
        ProcessOptions {
            merge_lines: true,
            remove_spaces: false,
            full_to_half: false,
            remain_chinese: true,
            remain_english: true,
        }
    }

    #[test]
    fn strips_caj_artifacts() {
        let out = process_text("hello\u{e512}\u{e5cf}world", default_opts());
        assert_eq!(out, "helloworld");
    }

    #[test]
    fn merges_english_lines_with_space() {
        let input = "This is a\r\ntest sentence.\r\nNext paragraph.";
        let out = process_text(input, default_opts());
        assert_eq!(out, "This is a test sentence.\r\nNext paragraph.");
    }

    #[test]
    fn merges_chinese_lines_without_space() {
        let input = "第一行没有\r\n结束。\r\n第二段开始";
        let out = process_text(input, default_opts());
        assert_eq!(out, "第一行没有结束。\r\n第二段开始");
    }

    #[test]
    fn disables_preserving_period_when_requested() {
        let mut opts = default_opts();
        opts.remain_english = false;
        opts.remain_chinese = false;
        assert_eq!(process_text("Hello.\r\nWorld", opts), "Hello. World");
        assert_eq!(process_text("你好。\r\n世界", opts), "你好。世界");
    }

    #[test]
    fn converts_fullwidth_to_halfwidth() {
        let opts = ProcessOptions {
            merge_lines: false,
            remove_spaces: false,
            full_to_half: true,
            remain_chinese: true,
            remain_english: true,
        };
        assert_eq!(process_text("ＡＢＣ１２３　", opts), "ABC123 ");
    }

    #[test]
    fn removes_ascii_spaces() {
        let opts = ProcessOptions {
            merge_lines: false,
            remove_spaces: true,
            full_to_half: false,
            remain_chinese: true,
            remain_english: true,
        };
        assert_eq!(process_text("a b  c", opts), "abc");
    }

    #[test]
    fn handles_lf_only_and_trailing_newline() {
        let input = "line1\nline2\n";
        let out = process_text(input, default_opts());
        assert_eq!(out, "line1 line2");
    }
}
