use gpui::SharedString;
use icu_segmenter::{LineSegmenter, WordSegmenter};
use unicode_segmentation::UnicodeSegmentation;

/// 最后一行装下剩余的
pub fn wrap(text: &str, most: usize, fits: impl Fn(&str) -> bool) -> SharedString {
    let text = text.replace(['\n', '\r'], " ");
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut put = |piece: &str| {
        let next = format!("{line}{piece}");
        if !fits(next.trim_end()) && !line.trim().is_empty() && lines.len() + 1 < most {
            lines.push(line.trim_end().into());
            line = piece.trim_start().into();
        } else {
            line = next;
        }
    };
    for piece in pieces(&text) {
        if fits(piece.trim_end()) {
            put(piece);
        } else {
            piece.graphemes(true).for_each(&mut put);
        }
    }
    lines.push(line);
    lines.join("\n").into()
}

fn pieces(text: &str) -> Vec<&str> {
    let lines = LineSegmenter::new_for_non_complex_scripts(Default::default());
    let words = WordSegmenter::new_auto(Default::default());
    let words: Vec<_> = words.segment_str(text).collect();
    let mut cuts: Vec<_> = lines.segment_str(text).collect();
    // 词典常把词尾误切成单字
    cuts.retain(|cut| {
        let Ok(i) = words.binary_search(cut) else {
            return false;
        };
        let word = words.get(i + 1).map_or("", |end| &text[*cut..*end]);
        let before = text[..*cut].chars().next_back();
        let stray = word.chars().count() == 1 && word > "\u{2e80}";
        !stray || !before.is_some_and(char::is_alphanumeric)
    });
    cuts.windows(2)
        .map(|pair| &text[pair[0]..pair[1]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str, wide: usize) -> Vec<String> {
        let text = wrap(text, 3, |line| {
            let widths = line.chars().map(|c| 1 + usize::from(c > '\u{2e80}'));
            widths.sum::<usize>() <= wide
        });
        text.split('\n').map(Into::into).collect()
    }

    #[test]
    fn words_stay_whole() {
        assert_eq!(
            lines("修复登录后偶尔跳回首页的问题", 22),
            ["修复登录后偶尔跳", "回首页的问题"]
        );
        assert_eq!(
            lines("Fix the login redirect", 12),
            ["Fix the", "login", "redirect"]
        );
    }

    #[test]
    fn a_stray_character_follows_the_word_before() {
        assert_eq!(lines("重新整理分块", 10), ["重新", "整理分块"]);
    }

    #[test]
    fn marks_do_not_start_a_line() {
        assert_eq!(lines("读取设置，保存", 8), ["读取", "设置，", "保存"]);
    }

    #[test]
    fn a_word_wider_than_the_line_breaks_anywhere() {
        assert_eq!(
            lines("NotificationProvider", 12),
            ["Notification", "Provider"]
        );
    }

    #[test]
    fn the_last_line_keeps_the_rest() {
        assert_eq!(lines("aa bb cc dd ee", 2), ["aa", "bb", "cc dd ee"]);
        assert_eq!(lines("", 2), [""]);
    }
}
