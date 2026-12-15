//! 行頭の字下げを、段ごとの色帯で見せる（`docs/indent-mock.html` の案 A）。
//!
//! - 字下げ 1 段は文書の字下げ幅（空白 n 個かタブ 1 つ）。1 段ごとに薄い色を敷き、
//!   空白には小さな点を打つ。色は 4 色で回る（青・緑・黄・紫）
//! - 段に割り切れない余りの空白（字下げ幅が 2 の文書の 3 空白目など）と、空白の文書に
//!   混ざったタブ（タブの文書なら空白）は赤。「ずれ」と呼ぶ
//! - 空白だけの行は塗らない（ずれにも数えない）
//!
//! ビュー（[`crate::EditorView::set_indent_guide`]）は、カーソルで組み方が変わる行の
//! 組み方（Markdown のプレビュー）ではカーソル行だけ、ほかは全部の行に敷く。

use zc_core::{Color, LineSource};

/// 字下げ 1 段の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IndentUnit {
    /// タブ 1 つで 1 段。
    Tab,
    /// 空白 n 個で 1 段（n ≥ 1）。
    Spaces(u8),
}

impl IndentUnit {
    /// 言語・文書の字下げの文字列（`"\t"`・`"  "` など）から。空なら `None`。
    pub fn from_indent(indent: &str) -> Option<IndentUnit> {
        if indent.starts_with('\t') {
            Some(IndentUnit::Tab)
        } else {
            let n = indent.chars().take_while(|&c| c == ' ').count();
            (n > 0).then(|| IndentUnit::Spaces(n.min(u8::MAX as usize) as u8))
        }
    }
}

/// 行頭の空白 1 字の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentCell {
    /// 何段目か（0 始まり）。
    Level(u32),
    /// 段に入らない（ずれ）。
    Off,
}

/// `text` の行頭の空白 1 字ずつの扱いを、`out` に入れる（先に空にする）。空白だけの行は空。
pub fn indent_cells(text: &str, unit: IndentUnit, out: &mut Vec<IndentCell>) {
    out.clear();
    let lead = text.chars().take_while(|&c| c == ' ' || c == '\t').count();
    if lead == 0 || lead == text.chars().count() {
        return;
    }
    match unit {
        IndentUnit::Tab => {
            let mut level = 0;
            for c in text.chars().take(lead) {
                out.push(if c == '\t' {
                    level += 1;
                    IndentCell::Level(level - 1)
                } else {
                    IndentCell::Off
                });
            }
        }
        IndentUnit::Spaces(n) => {
            let n = n.max(1) as u32;
            let spaces = text.chars().take(lead).filter(|&c| c == ' ').count() as u32;
            let full = spaces / n * n;
            let mut s = 0;
            for c in text.chars().take(lead) {
                out.push(if c == ' ' {
                    s += 1;
                    if s <= full {
                        IndentCell::Level((s - 1) / n)
                    } else {
                        IndentCell::Off
                    }
                } else {
                    IndentCell::Off
                });
            }
        }
    }
}

/// 行頭の空白に「ずれ」がある行か。
pub fn is_off_grid(text: &str, unit: IndentUnit, scratch: &mut Vec<IndentCell>) -> bool {
    indent_cells(text, unit, scratch);
    scratch.contains(&IndentCell::Off)
}

/// 文書の中の、ずれのある行の数。`fenced` なら Markdown のコードブロック（```・~~~ の
/// 中）は数えない（別の言語の字下げなので）。
pub fn count_off_grid(doc: &dyn LineSource, unit: IndentUnit, fenced: bool) -> u32 {
    let (mut line, mut scratch) = (String::new(), Vec::new());
    let (mut n, mut fence) = (0, false);
    for i in 0..doc.len_lines() {
        doc.line(i, &mut line);
        if fenced {
            let t = line.trim_start();
            if t.starts_with("```") || t.starts_with("~~~") {
                fence = !fence;
                continue;
            }
            if fence {
                continue;
            }
        }
        if is_off_grid(&line, unit, &mut scratch) {
            n += 1;
        }
    }
    n
}

/// 段の色（4 色で回る。モックの `--l1`〜`--l4`）。
pub const LEVEL_COLORS: [Color; 4] = [Color::hex(0x569cd6), Color::hex(0x4ec9b0), Color::hex(0xdcb45a), Color::hex(0xc586c0)];
/// ずれの色。
pub const OFF_COLOR: Color = Color::hex(0xf46060);

/// 背景 `bg` の上に敷く帯の色と、点の色。
pub fn cell_colors(cell: IndentCell, bg: Color) -> (Color, Color) {
    match cell {
        IndentCell::Level(l) => {
            let c = LEVEL_COLORS[(l % LEVEL_COLORS.len() as u32) as usize];
            (bg.mix(c, 60), bg.mix(c, 170))
        }
        IndentCell::Off => (bg.mix(OFF_COLOR, 140), bg.mix(Color::WHITE, 220)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use IndentCell::{Level as L, Off};

    fn cells(s: &str, u: IndentUnit) -> Vec<IndentCell> {
        let mut v = Vec::new();
        indent_cells(s, u, &mut v);
        v
    }

    #[test]
    fn unit_from_indent() {
        assert_eq!(IndentUnit::from_indent("\t"), Some(IndentUnit::Tab));
        assert_eq!(IndentUnit::from_indent("  "), Some(IndentUnit::Spaces(2)));
        assert_eq!(IndentUnit::from_indent("    "), Some(IndentUnit::Spaces(4)));
        assert_eq!(IndentUnit::from_indent(""), None);
    }

    #[test]
    fn spaces_by_level_and_leftover() {
        let u = IndentUnit::Spaces(2);
        assert_eq!(cells("- a", u), vec![]);
        assert_eq!(cells("  - a", u), vec![L(0), L(0)]);
        assert_eq!(cells("   - a", u), vec![L(0), L(0), Off]);
        assert_eq!(cells("      - a", u), vec![L(0), L(0), L(1), L(1), L(2), L(2)]);
        // 空白の文書に混ざったタブ
        assert_eq!(cells("\t  x", u), vec![Off, L(0), L(0)]);
        // 空白だけの行は塗らない
        assert_eq!(cells("    ", u), vec![]);
    }

    #[test]
    fn tabs_by_level() {
        let u = IndentUnit::Tab;
        assert_eq!(cells("\t\tx", u), vec![L(0), L(1)]);
        assert_eq!(cells("\t x", u), vec![L(0), Off]);
    }

    struct Doc<'a>(&'a [&'a str]);
    impl LineSource for Doc<'_> {
        fn len_lines(&self) -> u32 {
            self.0.len() as u32
        }
        fn line(&self, i: u32, out: &mut String) {
            out.clear();
            out.push_str(self.0[i as usize]);
        }
    }

    #[test]
    fn counts_off_grid_lines_outside_fences() {
        let d = Doc(&["- a", "   - b", "```", "   code", "```", "  - c", "     - d"]);
        assert_eq!(count_off_grid(&d, IndentUnit::Spaces(2), true), 2);
        assert_eq!(count_off_grid(&d, IndentUnit::Spaces(2), false), 3);
    }
}
