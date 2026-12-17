// zfetch rendering: boxes, sections, and the adaptive art + info layout.

use std::sync::RwLock;

use memchr::memchr;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::configloader::{BorderLineStyle, BoxStyle};
use crate::visuals::colorcontrol::{color_border, color_key, color_title, color_value};
use crate::visuals::terminalsize::get_terminal_size;

// Active box style (set at startup and by the config editor preview)
static BOX_STYLES: RwLock<(BoxStyle, BorderLineStyle)> = RwLock::new((BoxStyle::Rounded, BorderLineStyle::Solid));

pub fn set_box_styles(box_style: BoxStyle, line_style: BorderLineStyle) {
    *BOX_STYLES.write().unwrap_or_else(|e| e.into_inner()) = (box_style, line_style);
}

struct BoxChars {
    top_left: &'static str,
    top_right: &'static str,
    bottom_left: &'static str,
    bottom_right: &'static str,
    horizontal: &'static str,
    vertical: &'static str,
}

fn box_chars() -> BoxChars {
    let (box_style, line_style) = *BOX_STYLES.read().unwrap_or_else(|e| e.into_inner());
    // Double lines get double corners, except rounded boxes (no rounded double corners exist)
    let (top_left, top_right, bottom_left, bottom_right) =
        if line_style == BorderLineStyle::Double && box_style == BoxStyle::Square {
            box_style.corners_double()
        } else {
            box_style.corners()
        };
    let (horizontal, vertical) = line_style.lines();
    BoxChars { top_left, top_right, bottom_left, bottom_right, horizontal, vertical }
}

// End of the ANSI escape sequence starting at `esc` (CSI, OSC, or two-byte escapes)
fn skip_ansi_sequence(bytes: &[u8], esc: usize) -> usize {
    let len = bytes.len();
    match bytes.get(esc + 1) {
        None => len,
        Some(b'[') => (esc + 2..len).find(|&i| (0x40..=0x7e).contains(&bytes[i])).map_or(len, |i| i + 1),
        Some(b']') => (esc + 2..len)
            .find_map(|i| match bytes[i] {
                0x07 => Some(i + 1),
                0x1b if bytes.get(i + 1) == Some(&b'\\') => Some(i + 2),
                _ => None,
            })
            .unwrap_or(len),
        Some(_) => esc + 2,
    }
}

// Remove SGR (color/style) sequences, keeping the text and any other escapes
pub fn strip_sgr(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(off) = memchr(0x1b, &bytes[pos..]) {
        let esc = pos + off;
        out.push_str(&text[pos..esc]);
        let end = skip_ansi_sequence(bytes, esc);
        let is_sgr = bytes.get(esc + 1) == Some(&b'[') && bytes[end - 1] == b'm';
        if !is_sgr {
            out.push_str(&text[esc..end]);
        }
        pos = end;
    }
    out.push_str(&text[pos..]);
    out
}

// Display width of a string, ignoring ANSI escape sequences, counting wide characters as 2
pub fn visible_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut width = 0;
    let mut pos = 0;
    while let Some(off) = memchr(0x1b, &bytes[pos..]) {
        width += text[pos..pos + off].width();
        pos = skip_ansi_sequence(bytes, pos + off);
    }
    width + text[pos..].width()
}

// Cut text to at most `max` columns, ending in "…" when shortened. Escape sequences are kept
// (they take no columns); if any were present, a reset follows the cut so no color leaks.
pub fn truncate_to_width(text: &str, max: usize) -> String {
    if visible_len(text) <= max {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = String::new();
    let (mut w, mut pos, mut styled) = (0, 0, false);
    'outer: while pos < text.len() {
        if bytes[pos] == 0x1b {
            let end = skip_ansi_sequence(bytes, pos);
            out.push_str(&text[pos..end]);
            styled = true;
            pos = end;
            continue;
        }
        let next = memchr(0x1b, &bytes[pos..]).map_or(text.len(), |o| pos + o);
        for c in text[pos..next].chars() {
            let cw = c.width().unwrap_or(0);
            if w + cw + 1 > max {
                break 'outer;
            }
            out.push(c);
            w += cw;
        }
        pos = next;
    }
    out.push('…');
    if styled {
        out.push_str("\x1b[0m");
    }
    out
}

// A section of system info: a title and (key, value) rows
pub struct Section {
    pub title: String,
    pub lines: Vec<(String, String)>,
}

impl Section {
    pub fn new(title: &str, lines: Vec<(String, String)>) -> Self {
        Self { title: title.to_string(), lines }
    }
}

fn is_tree_branch(key: &str) -> bool {
    key.starts_with('├') || key.starts_with('╰')
}

// Display width of one row as build_sections_lines renders it
fn row_width(key: &str, value: &str) -> usize {
    let sep = if value.is_empty() || is_tree_branch(key) { 1 } else { 2 };
    visible_len(key) + sep + visible_len(value)
}

// Extra spaces after each row's key so that the bars in a section (Memory, Storage, Battery)
// start in the same column even though their keys differ in length
fn bar_pads(s: &Section) -> Vec<usize> {
    let is_bar = |(k, v): &(String, String)| !is_tree_branch(k) && crate::helpers::starts_with_bar(v);
    let widest = s.lines.iter().filter(|r| is_bar(r)).map(|(k, _)| visible_len(k)).max().unwrap_or(0);
    s.lines.iter().map(|r| if is_bar(r) { widest - visible_len(&r.0) } else { 0 }).collect()
}

// (widest row or title, total height including borders) of the sections
pub fn sections_size(sections: &[Section]) -> (usize, usize) {
    let width = sections
        .iter()
        .flat_map(|s| {
            let rows = s.lines.iter().zip(bar_pads(s)).map(|((k, v), pad)| row_width(k, v) + pad);
            std::iter::once(s.title.width() + 2).chain(rows)
        })
        .max()
        .unwrap_or(0);
    let height = sections.iter().map(|s| s.lines.len() + 2).sum();
    (width, height)
}

// Build a bordered box around `lines`. The box grows to fit content and title;
// `target_width`/`target_height` set minimums (extra height is split above and below).
pub fn build_box(
    lines: &[String],
    title: Option<&str>,
    target_width: Option<usize>,
    target_height: Option<usize>,
    center_content: bool,
) -> Vec<String> {
    let ch = box_chars();
    let widths: Vec<usize> = lines.iter().map(|l| visible_len(l)).collect();
    let content_w = widths.iter().copied().max().unwrap_or(0);
    let title_w = title.map_or(0, |t| t.width() + 2);
    let inner_w = target_width.unwrap_or(0).max(content_w).max(title_w);

    let min_h = lines.len() + 2;
    let total_h = target_height.unwrap_or(0).max(min_h);
    let pad = total_h - min_h;
    let (pad_top, pad_bottom) = (pad / 2, pad - pad / 2);

    let v = color_border(ch.vertical);
    let full_rule = color_border(&ch.horizontal.repeat(inner_w + 2));
    let empty_row = format!("{v}{}{v}", " ".repeat(inner_w + 2));
    let left_pad = if center_content { (inner_w - content_w) / 2 } else { 0 };

    let mut out = Vec::with_capacity(total_h);
    out.push(match title {
        Some(t) => {
            let dashes = inner_w + 2 - title_w;
            let (l, r) = (dashes / 2, dashes - dashes / 2);
            format!(
                "{}{} {} {}{}",
                color_border(ch.top_left),
                color_border(&ch.horizontal.repeat(l)),
                color_title(t),
                color_border(&ch.horizontal.repeat(r)),
                color_border(ch.top_right)
            )
        }
        None => format!("{}{full_rule}{}", color_border(ch.top_left), color_border(ch.top_right)),
    });
    out.extend(std::iter::repeat_n(empty_row.clone(), pad_top));
    for (line, &w) in lines.iter().zip(&widths) {
        let right = inner_w - left_pad - w;
        out.push(format!("{v} {}{line}{} {v}", " ".repeat(left_pad), " ".repeat(right)));
    }
    out.extend(std::iter::repeat_n(empty_row, pad_bottom));
    out.push(format!("{}{full_rule}{}", color_border(ch.bottom_left), color_border(ch.bottom_right)));
    out
}

// Render the sections as boxes of equal width. With `max_width`, values that would make a box
// wider than that are truncated, so the borders never wrap.
fn build_sections_fitted(sections: &[Section], target_width: Option<usize>, max_width: Option<usize>) -> Vec<String> {
    let (natural_w, _) = sections_size(sections);
    let inner_w = target_width.unwrap_or(0).max(natural_w);
    let inner_w = max_width.map_or(inner_w, |m| inner_w.min(m.saturating_sub(4)).max(8));

    let mut out = Vec::new();
    for s in sections {
        let rows: Vec<String> = s
            .lines
            .iter()
            .zip(bar_pads(s))
            .map(|((k, v), pad)| {
                let key_part = if v.is_empty() {
                    format!("{}:", color_key(k))
                } else if is_tree_branch(k) {
                    format!("{} ", color_key(k))
                } else {
                    format!("{}: {}", color_key(k), " ".repeat(pad))
                };
                let room = inner_w.saturating_sub(visible_len(&key_part));
                let value = if visible_len(v) > room { truncate_to_width(v, room) } else { v.clone() };
                format!("{key_part}{}", color_value(&value))
            })
            .collect();
        out.extend(build_box(&rows, Some(&s.title), Some(inner_w), None, false));
    }
    out
}

pub fn build_sections_lines(sections: &[Section], target_width: Option<usize>) -> Vec<String> {
    build_sections_fitted(sections, target_width, None)
}

fn art_width(art: &[String]) -> usize {
    art.iter().map(|l| visible_len(l)).max().unwrap_or(0)
}

// Two blocks next to each other with a one-column gap; the shorter one is padded
pub fn join_side_by_side(left: &[String], right: &[String]) -> Vec<String> {
    let left_w = left.first().map_or(0, |l| visible_len(l));
    (0..left.len().max(right.len()))
        .map(|i| {
            let l = left.get(i).map_or_else(|| " ".repeat(left_w), Clone::clone);
            match right.get(i) {
                Some(r) => format!("{l} {r}"),
                None => l,
            }
        })
        .collect()
}

fn side_by_side(art: &[String], sections_box: &[String], art_right: bool) -> Vec<String> {
    let art_box = build_box(art, None, None, Some(sections_box.len()), true);
    if art_right { join_side_by_side(sections_box, &art_box) } else { join_side_by_side(&art_box, sections_box) }
}

// Draw art and sections with the best layout for the terminal size:
// 1. art beside the sections (wide art, else small, else narrow - whichever fits and isn't taller)
// 2. art stacked above the sections (small, else narrow) if tall enough
// 3. sections only (values truncated to the terminal width)
pub fn draw_layout(
    wide: &[String],
    narrow: &[String],
    sections: &[Section],
    small: Option<&[String]>,
    art_right: bool,
) -> String {
    let (term_w, term_h) = get_terminal_size();
    let (content_w, sections_h) = sections_size(sections);
    let sections_box_w = content_w + 4;

    let fits_beside = |art: &[String]| art_width(art) + 4 + 1 + sections_box_w <= term_w && art.len() + 2 <= sections_h;
    let beside = [Some(wide), small, Some(narrow)].into_iter().flatten().find(|a| fits_beside(a));

    let lines = if let Some(art) = beside {
        side_by_side(art, &build_sections_lines(sections, None), art_right)
    } else if let Some(art) = [small, Some(narrow)]
        .into_iter()
        .flatten()
        .find(|a| sections_h + a.len() + 2 <= term_h && art_width(a).max(content_w) + 4 <= term_w)
    {
        let w = art_width(art).max(content_w);
        let mut lines = build_box(art, None, Some(w), None, true);
        lines.extend(build_sections_lines(sections, Some(w)));
        lines
    } else {
        build_sections_fitted(sections, None, Some(term_w))
    };

    let mut out = String::with_capacity(lines.iter().map(|l| l.len() + 1).sum());
    for l in &lines {
        out.push_str(l);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_line_up_within_a_section() {
        let bar = crate::helpers::create_bar_ascii(50.0);
        let s = Section::new(
            "Hardware",
            vec![
                ("CPU".into(), "x".into()),
                ("Memory".into(), format!("{bar} 1/2")),
                ("Storage".into(), format!("{bar} 3/4")),
                ("Battery".into(), format!("{bar} 50%")),
            ],
        );
        assert_eq!(bar_pads(&s), vec![0, 1, 0, 0]);
        let lines: Vec<String> =
            build_sections_lines(std::slice::from_ref(&s), None).iter().map(|l| strip_sgr(l)).collect();
        let cols: Vec<usize> = lines.iter().filter_map(|l| l.find('🬋')).collect();
        assert_eq!(cols.len(), 3);
        assert!(cols.iter().all(|&c| c == cols[0]), "{lines:#?}");
        // Width accounting includes the padding, so the box fits its widest row
        let (w, _) = sections_size(std::slice::from_ref(&s));
        assert!(lines.iter().all(|l| visible_len(l) <= w + 4));
    }

    #[test]
    fn strip_sgr_keeps_text_and_other_escapes() {
        assert_eq!(strip_sgr("\x1b[38;2;1;2;3mab\x1b[0m c"), "ab c");
        assert_eq!(strip_sgr("x\x1b[2Ay"), "x\x1b[2Ay");
        assert_eq!(strip_sgr("plain"), "plain");
        assert_eq!(strip_sgr("é\x1b[1m→\x1b[m"), "é→");
    }

    #[test]
    fn widths() {
        assert_eq!(visible_len("\x1b[1;31mabc\x1b[0m"), 3);
        assert_eq!(visible_len("\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\"), 4);
        assert_eq!(visible_len("日本"), 4);
        assert_eq!(truncate_to_width("abcdef", 4), "abc…");
        assert_eq!(truncate_to_width("abc", 4), "abc");
        // Escapes take no room and are kept; a reset closes the cut
        assert_eq!(truncate_to_width("\x1b[31m●\x1b[0m \x1b[32m●\x1b[0m", 2), "\x1b[31m●\x1b[0m…\x1b[0m");
        assert_eq!(visible_len(&truncate_to_width("\x1b[1mabcdef\x1b[0m", 4)), 4);
        assert_eq!(truncate_to_width("\x1b[1mab\x1b[0m", 4), "\x1b[1mab\x1b[0m");
    }

    #[test]
    fn boxes_are_rectangular() {
        let s = vec![
            Section::new("Core", vec![("OS".into(), "Arch Linux".into()), ("Kernel".into(), "6.12".into())]),
            Section::new(
                "Hardware",
                vec![("GPUs".into(), String::new()), ("╰─".into(), "NVIDIA GeForce RTX 4070".into())],
            ),
        ];
        let lines = build_sections_lines(&s, None);
        let w = visible_len(&lines[0]);
        assert!(lines.iter().all(|l| visible_len(l) == w), "{lines:#?}");
        let (cw, h) = sections_size(&s);
        assert_eq!(w, cw + 4);
        assert_eq!(h, lines.len());

        let narrow = build_sections_fitted(&s, None, Some(20));
        assert!(narrow.iter().all(|l| visible_len(l) == 20), "{narrow:#?}");
    }

    #[test]
    fn side_by_side_pads() {
        let joined = join_side_by_side(&["ab".into(), "cd".into()], &["x".into()]);
        assert_eq!(joined, vec!["ab x".to_string(), "cd".to_string()]);
    }
}
