//! 字下げの決めごと（Tab・BackSpace・Enter と、開いたファイルの字下げの見分け）。
//!
//! エディタ画面（[`crate::editor`]）から呼ぶ、文書に触らない小さな関数だけを置く。
//! 桁は表示の桁（全角 = 2、タブはタブ位置まで。`zc_buffer::width`）で数える。

use zc_buffer::width;
use zc_core::LineSource;

/// 字下げを見分けるときに読む行数の上限。
const DETECT_LINES: u32 = 1000;
/// 見分けるのに要る、字下げした行の数。これより少なければ言語の既定のまま。
const DETECT_MIN: usize = 3;

/// 字下げ 1 段の桁数（`indent` がタブなら `tab_width`）。
pub fn unit_width(indent: &str, tab_width: u32) -> u32 {
    if indent.starts_with('\t') {
        tab_width.max(1)
    } else {
        (indent.chars().count() as u32).max(1)
    }
}

/// Tab（選択なし）で入れる文字列。`before` はカーソルより前の行の中身。
/// 字下げがタブならタブ 1 つ、空白なら次の字下げ位置（表示の桁）まで空白を入れる。
pub fn tab_fill(before: &str, indent: &str, tab_width: u32) -> String {
    if indent.starts_with('\t') {
        return "\t".into();
    }
    let w = unit_width(indent, tab_width);
    let col = width::display_col_of(before.chars(), before.chars().count() as u32, tab_width);
    " ".repeat((w - col % w) as usize)
}

/// BackSpace で消す文字数。カーソルより前が空白だけ（行頭の字下げの中）なら、1 つ前の
/// 字下げ位置まで消す（VS Code と同じ）。それ以外は `None`（ふつうに 1 字消す）。
pub fn backspace_width(before: &str, indent: &str, tab_width: u32) -> Option<u32> {
    let n = before.chars().count() as u32;
    if n < 2 || !before.chars().all(|c| c == ' ') {
        return None;
    }
    let w = unit_width(indent, tab_width);
    Some(n - (n - 1) / w * w)
}

/// Markdown の箇条書きの行か（`- `・`* `・`+ `・`1. `・`1) `。行頭の字下げは問わない）。
pub fn is_md_list_item(line: &str) -> bool {
    let s = line.trim_start_matches([' ', '\t']);
    let mut it = s.chars();
    match it.next() {
        Some('-' | '*' | '+') => matches!(it.next(), None | Some(' ' | '\t')),
        Some(c) if c.is_ascii_digit() => {
            let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
            let mut r = rest.chars();
            s.len() - rest.len() <= 9 && matches!(r.next(), Some('.' | ')')) && matches!(r.next(), None | Some(' ' | '\t'))
        }
        _ => false,
    }
}

/// 開いたファイルの字下げを、中身から見分ける（VS Code の「字下げの検出」と同じ考え）。
/// タブで字下げした行が多ければタブ、空白なら、字下げが深くなるときの増え方で
/// いちばん多いもの（2・4・8 のどれか）。字下げした行が少なければ `None`。
pub fn detect(doc: &dyn LineSource) -> Option<String> {
    let n = doc.len_lines().min(DETECT_LINES);
    let (mut tabs, mut spaces) = (0usize, 0usize);
    let mut votes = [0usize; 9];
    let mut prev = 0usize;
    let mut fence = false;
    let mut line = String::new();
    for i in 0..n {
        doc.line(i, &mut line);
        let t = line.trim_start();
        // 空行と、コードブロックの区切りの中（Markdown の中の別の言語）は数えない
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if t.is_empty() || fence {
            continue;
        }
        let lead = &line[..line.len() - t.len()];
        if lead.starts_with('\t') {
            tabs += 1;
            continue;
        }
        let ws = lead.chars().take_while(|c| *c == ' ').count();
        if ws > 0 {
            spaces += 1;
        }
        // 「/*」の続きの「 *」のような 1 桁だけのずれは数えない
        if ws > prev {
            let d = ws - prev;
            if d >= 2 && d <= 8 {
                votes[d] += 1;
            }
        }
        prev = ws;
    }
    if tabs.max(spaces) < DETECT_MIN {
        return None;
    }
    if tabs > spaces {
        return Some("\t".into());
    }
    let best = [2usize, 4, 8].into_iter().max_by_key(|&d| (votes[d], d == 4, d == 2)).filter(|&d| votes[d] > 0)?;
    Some(" ".repeat(best))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `&[&str]` を `&dyn LineSource` として渡すための包み。
    struct L<'a>(&'a [&'a str]);
    impl LineSource for L<'_> {
        fn len_lines(&self) -> u32 {
            self.0.len_lines()
        }
        fn line(&self, line: u32, out: &mut String) {
            self.0.line(line, out)
        }
    }

    fn detect_str(s: &str) -> Option<String> {
        let lines: Vec<&str> = s.split('\n').collect();
        detect(&L(&lines))
    }

    #[test]
    fn tab_fill_uses_display_columns() {
        assert_eq!(tab_fill("", "    ", 4), "    ");
        assert_eq!(tab_fill("ab", "    ", 4), "  ");
        assert_eq!(tab_fill("abcd", "    ", 4), "    ");
        // 全角 2 字は 4 桁: 次の字下げ位置は 8
        assert_eq!(tab_fill("あい", "    ", 4), "    ");
        assert_eq!(tab_fill("あ", "  ", 4), "  ");
        // タブは次のタブ位置まで
        assert_eq!(tab_fill("\tx", "    ", 4), "   ");
        assert_eq!(tab_fill("abc", "\t", 4), "\t");
    }

    #[test]
    fn backspace_goes_back_one_indent_step() {
        assert_eq!(backspace_width("        ", "    ", 4), Some(4));
        assert_eq!(backspace_width("       ", "    ", 4), Some(3));
        assert_eq!(backspace_width("     ", "    ", 4), Some(1));
        assert_eq!(backspace_width("    ", "  ", 4), Some(2));
        // タブの言語でも、空白の字下げは tab_width ずつ
        assert_eq!(backspace_width("        ", "\t", 4), Some(4));
        // 1 字・空白以外が混じる・空はふつうの BackSpace
        assert_eq!(backspace_width(" ", "    ", 4), None);
        assert_eq!(backspace_width("  x ", "    ", 4), None);
        assert_eq!(backspace_width("\t\t", "\t", 4), None);
        assert_eq!(backspace_width("", "    ", 4), None);
    }

    #[test]
    fn markdown_list_items() {
        for s in ["- a", "  - a", "* a", "+ a", "1. a", "10) a", "-", "\t- a", "- [ ] a"] {
            assert!(is_md_list_item(s), "{s:?}");
        }
        for s in ["-a", "a - b", "1.a", "# h", "", "---x", "1234567890. a"] {
            assert!(!is_md_list_item(s), "{s:?}");
        }
    }

    #[test]
    fn detects_indent_from_content() {
        assert_eq!(detect_str("def f():\n  x = 1\n  if x:\n    y\n  z"), Some("  ".into()));
        assert_eq!(detect_str("fn f() {\n    a;\n    if b {\n        c;\n    }\n}"), Some("    ".into()));
        assert_eq!(detect_str("func f() {\n\ta()\n\tif b {\n\t\tc()\n\t}\n}"), Some("\t".into()));
        // 字下げした行が少なければ見分けない
        assert_eq!(detect_str("a\n  b\nc"), None);
        assert_eq!(detect_str(""), None);
        // Markdown の入れ子の箇条書き（コードブロックの中は数えない）
        assert_eq!(detect_str("- a\n    - b\n        - c\n    - d\n```\n  x\n  y\n  z\n```"), Some("    ".into()));
        // 「 *」の 1 桁のずれは数えない
        assert_eq!(detect_str("/**\n * a\n * b\n */\nfn f() {\n  x\n  y\n}"), Some("  ".into()));
    }
}
