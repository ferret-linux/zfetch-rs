// Image layout: draws an empty box next to (or above) the sections, then places the image
// inside it with the Kitty graphics protocol. Everything is written in one go.

use std::io::Write;
use std::path::Path;

use crate::visuals::renderer::{build_box, build_sections_lines, join_side_by_side, sections_size, Section};
use crate::visuals::terminalsize::get_terminal_size;

pub fn draw_image_layout(sections: &[Section], image_path: Option<&Path>, art_right: bool) {
    let (term_w, term_h) = get_terminal_size();
    let (content_w, total_h) = sections_size(sections);
    let sections_box_w = content_w + 4;

    // Terminal cells are about twice as tall as wide: a square image is 2 columns per row
    let side_img_w = total_h * 2;
    let mut lines: Vec<String>;
    let (cols, rows, col_offset);

    if term_w >= side_img_w + 4 + 1 + sections_box_w {
        let sections_box = build_sections_lines(sections, None);
        let image_box = build_box(&[], None, Some(side_img_w), Some(sections_box.len()), true);
        lines = if art_right {
            join_side_by_side(&sections_box, &image_box)
        } else {
            join_side_by_side(&image_box, &sections_box)
        };
        cols = side_img_w;
        rows = sections_box.len().saturating_sub(2);
        col_offset = if art_right { sections_box_w + 1 + 2 } else { 2 };
    } else {
        let img_box_h = (content_w + 6).div_ceil(2);
        if term_h < img_box_h + total_h || content_w <= 8 {
            // Not enough room for an image: sections only
            lines = build_sections_lines(sections, None);
            write_out(&lines, None);
            return;
        }
        lines = build_box(&[], None, Some(content_w), Some(img_box_h), true);
        lines.extend(build_sections_lines(sections, Some(content_w)));
        cols = content_w;
        rows = img_box_h - 2;
        col_offset = 2;
    }

    let image = match crate::modules::image::render(image_path, cols as u16, rows as u16) {
        Ok(img) => Some((img, lines.len() - 1, col_offset)),
        Err(e) => {
            eprintln!("zfetch: {e}");
            None
        }
    };
    write_out(&lines, image);
}

// Print the layout; then save the cursor, move into the image box, draw, restore.
fn write_out(lines: &[String], image: Option<(Vec<u8>, usize, usize)>) {
    let mut buf = Vec::with_capacity(8192);
    for line in lines {
        buf.extend_from_slice(line.as_bytes());
        buf.push(b'\n');
    }
    if let Some((img, up, right)) = image {
        let _ = write!(buf, "\x1b7\x1b[{up}A\x1b[{right}C");
        buf.extend_from_slice(&img);
        buf.extend_from_slice(b"\x1b8");
    }
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(&buf).and_then(|_| out.flush());
}
