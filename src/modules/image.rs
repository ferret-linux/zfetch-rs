// Image output via the Kitty graphics protocol.
// https://sw.kovidgoyal.net/kitty/graphics-protocol/

use std::io::Write;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;

use crate::modules::userspace::terminal;

// Default zfetch image embedded in the binary (small PNG, sent inline)
const DEFAULT_IMAGE: &[u8] = include_bytes!("../assets/default/zfetch.png");

// Terminals that implement the Kitty graphics protocol
pub fn terminal_supports_kitty_graphics() -> bool {
    matches!(terminal(), "Kitty" | "Ghostty" | "WezTerm" | "Konsole" | "Warp" | "Wayst")
}

// Terminals that can't read images from files (t=f), only inline data
fn needs_inline_transfer() -> bool {
    matches!(terminal(), "Konsole" | "WezTerm" | "Warp")
}

fn is_png(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

// Send `payload` inline in 4096-byte base64 chunks. `header` holds the image keys
// (format, size, placement). q=2 on every chunk keeps the terminal from answering.
fn write_inline(out: &mut Vec<u8>, header: &str, payload: &[u8]) {
    let encoded = B64.encode(payload);
    let chunks: Vec<&[u8]> = encoded.as_bytes().chunks(4096).collect();
    let last = chunks.len().saturating_sub(1);
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i < last);
        if i == 0 {
            let _ = write!(out, "\x1b_Ga=T,q=2,{header},m={more};");
        } else {
            let _ = write!(out, "\x1b_Gq=2,m={more};");
        }
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
}

// PNG bytes inline
fn png_inline(out: &mut Vec<u8>, png: &[u8], cols: u16, rows: u16) {
    write_inline(out, &format!("f=100,c={cols},r={rows}"), png);
}

// Any other format: decode to RGBA and send raw pixels
fn decoded_inline(out: &mut Vec<u8>, data: &[u8], cols: u16, rows: u16) -> Result<(), String> {
    let img = image::load_from_memory(data).map_err(|e| format!("could not decode image: {e}"))?.into_rgba8();
    let header = format!("f=32,s={},v={},c={cols},r={rows}", img.width(), img.height());
    write_inline(out, &header, img.as_raw());
    Ok(())
}

// Escape sequences that draw the image (or the built-in one) in a cols x rows cell box
// at the cursor position.
pub fn render(path: Option<&Path>, cols: u16, rows: u16) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let Some(path) = path else {
        png_inline(&mut out, DEFAULT_IMAGE, cols, rows);
        return Ok(out);
    };

    let abs = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = std::fs::read(&abs).map_err(|e| format!("could not read image {}: {e}", abs.display()))?;

    if is_png(&data) && !needs_inline_transfer() {
        // The terminal reads the file itself: only the path goes through the tty
        let _ = write!(
            out,
            "\x1b_Ga=T,q=2,f=100,t=f,c={cols},r={rows};{}\x1b\\",
            B64.encode(abs.as_os_str().as_encoded_bytes())
        );
    } else if is_png(&data) {
        png_inline(&mut out, &data, cols, rows);
    } else {
        // JPEG/GIF/...: the protocol only takes PNG or raw pixels (GIFs show their first frame)
        decoded_inline(&mut out, &data, cols, rows)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunking() {
        let mut out = Vec::new();
        write_inline(&mut out, "f=100", &[7u8; 5000]);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("\x1b_Ga=T,q=2,f=100,m=1;"));
        assert!(s.contains("\x1b_Gq=2,m=0;"));
        assert_eq!(s.matches("\x1b\\").count(), 2);
        assert!(is_png(DEFAULT_IMAGE));
    }
}
