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

// Terminals that play Kitty protocol animations by themselves (frames are uploaded once and
// the terminal loops them; zfetch exits right away and the shell is not held up)
fn plays_animations() -> bool {
    matches!(terminal(), "Kitty" | "Ghostty")
}

// Terminals that can't read images from files (t=f), only inline data
fn needs_inline_transfer() -> bool {
    matches!(terminal(), "Konsole" | "WezTerm" | "Warp")
}

fn is_png(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

// Send `payload` inline in 4096-byte base64 chunks; `keys` (action, format, size, placement)
// go on the first chunk. q=2 on every chunk keeps the terminal from answering.
fn write_chunked(out: &mut Vec<u8>, keys: &str, payload: &[u8]) {
    let encoded = B64.encode(payload);
    let chunks: Vec<&[u8]> = encoded.as_bytes().chunks(4096).collect();
    let last = chunks.len().saturating_sub(1);
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i < last);
        if i == 0 {
            let _ = write!(out, "\x1b_G{keys},q=2,m={more};");
        } else {
            let _ = write!(out, "\x1b_Gq=2,m={more};");
        }
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
}

// Transmit and display an image
fn write_inline(out: &mut Vec<u8>, header: &str, payload: &[u8]) {
    write_chunked(out, &format!("a=T,{header}"), payload);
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

fn is_gif(data: &[u8]) -> bool {
    data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")
}

// Frames past this are dropped (keeps the upload bounded for very long GIFs)
const MAX_FRAMES: usize = 500;

// Image id for an animation: frames are attached to it. Random-ish so running zfetch again
// doesn't replace (and stop) an animation that is still on screen.
fn animation_id() -> u32 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mixed = (t.subsec_nanos() ^ (std::process::id() << 16)).wrapping_mul(2_654_435_761);
    (mixed & 0x00ff_ffff).max(1)
}

// Pixel size to send frames at: the drawn size (cols x rows cells), never larger than the source
fn target_pixels(src_w: u32, src_h: u32, cols: u16, rows: u16) -> (u32, u32) {
    let (cw, ch) = crate::visuals::terminalsize::cell_pixel_size().unwrap_or((10, 20));
    let (box_w, box_h) = (u32::from(cols) * cw, u32::from(rows) * ch);
    (src_w.min(box_w).max(1), src_h.min(box_h).max(1))
}

fn zlib(data: &[u8]) -> Vec<u8> {
    use flate2::{Compression, write::ZlibEncoder};
    let mut enc = ZlibEncoder::new(Vec::with_capacity(data.len() / 4), Compression::fast());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

// GIF delays are in centiseconds. Browsers treat delays under 20ms as 100ms and GIFs are
// authored against that.
fn gif_delay_ms(centis: u16) -> u32 {
    if centis < 2 { 100 } else { u32::from(centis) * 10 }
}

// Kitty's loop count (v): 1 = forever, n = play n - 1 times. A GIF repeats `n` extra times
// after the first play; without a loop extension it plays once.
fn kitty_loops(repeat: gif::Repeat) -> u32 {
    match repeat {
        gif::Repeat::Infinite => 1,
        gif::Repeat::Finite(n) => u32::from(n) + 2,
    }
}

// Draw a decoded frame (RGBA of its own rectangle; alpha 0 where transparent) onto the canvas
fn blit(canvas: &mut [u8], canvas_w: usize, canvas_h: usize, f: &gif::Frame<'_>) {
    let (left, top, w) = (usize::from(f.left), usize::from(f.top), usize::from(f.width));
    if left >= canvas_w || w == 0 {
        return;
    }
    let visible = w.min(canvas_w - left) * 4;
    for (y, row) in f.buffer.chunks_exact(w * 4).enumerate().take(canvas_h.saturating_sub(top)) {
        let start = ((top + y) * canvas_w + left) * 4;
        let (dst, src) = (&mut canvas[start..start + visible], &row[..visible]);
        if f.transparent.is_none() {
            dst.copy_from_slice(src);
        } else {
            for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
                if s[3] != 0 {
                    *d = *s;
                }
            }
        }
    }
}

fn clear_rect(canvas: &mut [u8], canvas_w: usize, canvas_h: usize, f: &gif::Frame<'_>) {
    let x0 = usize::from(f.left).min(canvas_w);
    let x1 = (usize::from(f.left) + usize::from(f.width)).min(canvas_w);
    for cy in usize::from(f.top)..(usize::from(f.top) + usize::from(f.height)).min(canvas_h) {
        canvas[(cy * canvas_w + x0) * 4..(cy * canvas_w + x1) * 4].fill(0);
    }
}

// Zlib-compressed RGBA frames (w x h) as a Kitty protocol animation: frame 1 is transmitted
// and placed in the cols x rows box, the rest are added with their delays, then the terminal
// is told to play it `loops` times (Kitty's v: 1 = forever). The terminal runs it by itself.
fn write_animation(
    out: &mut Vec<u8>,
    frames: &[Vec<u8>],
    delays: &[u32],
    loops: u32,
    (w, h): (u32, u32),
    cols: u16,
    rows: u16,
) {
    let id = animation_id();
    write_chunked(out, &format!("a=T,i={id},f=32,o=z,s={w},v={h},c={cols},r={rows}"), &frames[0]);
    let _ = write!(out, "\x1b_Ga=a,i={id},r=1,z={},q=2\x1b\\", delays[0]);
    for (data, delay) in frames.iter().zip(delays).skip(1) {
        // X=1: replace the canvas instead of blending (frames are complete)
        write_chunked(out, &format!("a=f,i={id},f=32,o=z,s={w},v={h},X=1,z={delay}"), data);
    }
    // s=3: run the animation
    let _ = write!(out, "\x1b_Ga=a,i={id},s=3,v={loops},q=2\x1b\\");
}

// A built-in animation, drawn at the size it is shown and compressed in parallel
fn builtin_animation(out: &mut Vec<u8>, name: &str, cols: u16, rows: u16) -> Result<(), String> {
    use crate::modules::animation;
    let (box_w, box_h) = target_pixels(u32::MAX, u32::MAX, cols, rows);
    // Square; the terminal scales it up smoothly, so past ~200px the upload only grows
    let size = box_w.min(box_h).min(200);
    let frames = crate::dostuff::timed("animation: draw", || {
        animation::render(name, size, crate::visuals::colorcontrol::art_rgb())
    })
    .ok_or_else(|| format!("no animation `{name}`, available: {}", animation::NAMES.join(", ")))?;
    let encoded: Vec<Vec<u8>> = crate::dostuff::timed("animation: compress", || {
        std::thread::scope(|s| {
            let handles: Vec<_> = frames
                .chunks(frames.len().div_ceil(8))
                .map(|part| s.spawn(move || part.iter().map(|f| zlib(f)).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        })
    });
    let delays = vec![animation::DELAY_MS; encoded.len()];
    write_animation(out, &encoded, &delays, 1, (size, size), cols, rows);
    Ok(())
}

// What to draw in the image box
pub enum Source<'a> {
    // The zfetch image built into the binary
    Builtin,
    File(&'a Path),
    // A built-in animation by name; "auto" is the first one
    Animation(&'a str),
}

// Whether `source` needs a terminal that plays animations to look right
pub fn source_supported(source: &Source) -> bool {
    terminal_supports_kitty_graphics() && (!matches!(source, Source::Animation(_)) || plays_animations())
}

// An animated GIF as a Kitty protocol animation: the first frame is transmitted and placed,
// the rest are added as frames with their delays, then the terminal is told to play it.
// The terminal runs the animation by itself; zfetch is done once this is written.
// Returns None for single-frame GIFs.
//
// LZW decoding (the expensive part) runs in parallel per frame; compositing follows the GIF
// disposal rules in order; scaling + compression run in parallel behind a bounded queue.
fn gif_animation(out: &mut Vec<u8>, data: &[u8], cols: u16, rows: u16) -> Result<Option<()>, String> {
    use std::sync::{Mutex, mpsc};

    use image::RgbaImage;
    use image::imageops::{FilterType, resize};

    let err = |e: gif::DecodingError| format!("could not decode GIF: {e}");
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    options.skip_frame_decoding(true);
    let mut decoder = options.read_info(data).map_err(err)?;
    let (canvas_w, canvas_h) = (usize::from(decoder.width()), usize::from(decoder.height()));
    let global_palette = decoder.global_palette().map(<[u8]>::to_vec);
    let mut frames = Vec::new();
    while frames.len() < MAX_FRAMES {
        match decoder.read_next_frame().map_err(err)? {
            Some(f) => frames.push(f.clone()),
            None => break,
        }
    }
    if frames.len() < 2 || canvas_w == 0 || canvas_h == 0 {
        return Ok(None);
    }
    let loops = kitty_loops(decoder.repeat());

    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);

    // 1. LZW-decode every frame to RGBA of its rectangle, in parallel
    let chunk = frames.len().div_ceil(threads);
    crate::dostuff::timed("gif: decode frames", || {
        std::thread::scope(|s| {
            let workers: Vec<_> = frames
                .chunks_mut(chunk)
                .map(|part| {
                    let palette = global_palette.clone();
                    s.spawn(move || {
                        let mut opts = gif::DecodeOptions::new();
                        opts.set_color_output(gif::ColorOutput::RGBA);
                        let mut fd = gif::streaming_decoder::FrameDecoder::new(opts);
                        if let Some(p) = palette {
                            fd.set_global_palette(p);
                        }
                        part.iter_mut().try_for_each(|f| fd.decode_lzw_encoded_frame(f))
                    })
                })
                .collect();
            workers.into_iter().try_for_each(|w| w.join().unwrap_or(Ok(())))
        })
    })
    .map_err(err)?;

    // 2 + 3. Composite in order, while workers scale and compress finished canvases
    let (w, h) = target_pixels(canvas_w as u32, canvas_h as u32, cols, rows);
    let mut encoded: Vec<Vec<u8>> = vec![Vec::new(); frames.len()];
    let (tx, rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(threads * 2);
    let rx = Mutex::new(rx);
    let (done_tx, done_rx) = mpsc::channel::<(usize, Vec<u8>)>();
    crate::dostuff::timed("gif: composite, scale, compress", || {
        std::thread::scope(|s| {
            for _ in 0..threads {
                let (rx, done_tx) = (&rx, done_tx.clone());
                s.spawn(move || {
                    loop {
                        let job = rx.lock().map(|r| r.recv());
                        let Ok(Ok((i, canvas))) = job else { break };
                        let img = RgbaImage::from_raw(canvas_w as u32, canvas_h as u32, canvas).expect("canvas size");
                        let px =
                            if (w, h) == img.dimensions() { img } else { resize(&img, w, h, FilterType::Triangle) };
                        let _ = done_tx.send((i, zlib(px.as_raw())));
                    }
                });
            }
            drop(done_tx);

            let mut canvas = vec![0u8; canvas_w * canvas_h * 4];
            for (i, f) in frames.iter().enumerate() {
                let saved = (f.dispose == gif::DisposalMethod::Previous).then(|| canvas.clone());
                blit(&mut canvas, canvas_w, canvas_h, f);
                if tx.send((i, canvas.clone())).is_err() {
                    break;
                }
                match f.dispose {
                    gif::DisposalMethod::Background => clear_rect(&mut canvas, canvas_w, canvas_h, f),
                    gif::DisposalMethod::Previous => canvas = saved.unwrap_or(canvas),
                    _ => {}
                }
            }
            drop(tx);
            for (i, data) in done_rx {
                encoded[i] = data;
            }
        })
    });

    // 4. Kitty protocol
    let delays: Vec<u32> = frames.iter().map(|f| gif_delay_ms(f.delay)).collect();
    write_animation(out, &encoded, &delays, loops, (w, h), cols, rows);
    Ok(Some(()))
}

// Escape sequences that draw `source` in a cols x rows cell box at the cursor position.
pub fn render(source: &Source, cols: u16, rows: u16) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let path = match *source {
        Source::Builtin => {
            png_inline(&mut out, DEFAULT_IMAGE, cols, rows);
            return Ok(out);
        }
        Source::Animation(name) => {
            let name = if name.eq_ignore_ascii_case("auto") { crate::modules::animation::NAMES[0] } else { name };
            builtin_animation(&mut out, &name.to_ascii_lowercase(), cols, rows)?;
            return Ok(out);
        }
        Source::File(path) => path,
    };

    let abs = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = std::fs::read(&abs).map_err(|e| format!("could not read image {}: {e}", abs.display()))?;

    if is_gif(&data) && plays_animations() && gif_animation(&mut out, &data, cols, rows)?.is_some() {
        return Ok(out);
    }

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
        // JPEG/GIF/...: the protocol only takes PNG or raw pixels (GIFs show their first frame
        // in terminals that don't play animations)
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
        assert!(s.starts_with("\x1b_Ga=T,f=100,q=2,m=1;"));
        assert!(s.contains("\x1b_Gq=2,m=0;"));
        assert_eq!(s.matches("\x1b\\").count(), 2);
        assert!(is_png(DEFAULT_IMAGE));
    }

    fn test_gif(frames: usize) -> Vec<u8> {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba, RgbaImage};
        let mut data = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut data);
            enc.set_repeat(image::codecs::gif::Repeat::Infinite).unwrap();
            for i in 0..frames {
                let img = RgbaImage::from_pixel(8, 6, Rgba([i as u8 * 80, 0, 0, 255]));
                enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(50, 1))).unwrap();
            }
        }
        data
    }

    #[test]
    fn animated_gif_becomes_a_kitty_animation() {
        let mut out = Vec::new();
        assert!(gif_animation(&mut out, &test_gif(3), 20, 10).unwrap().is_some());
        let s = String::from_utf8(out).unwrap();
        assert_eq!(s.matches("\x1b_Ga=T,").count(), 1);
        assert_eq!(s.matches("\x1b_Ga=f,").count(), 2);
        assert!(s.contains(",r=1,z=50,"));
        assert!(s.contains(",X=1,z=50,q=2,"));
        assert!(s.ends_with(",s=3,v=1,q=2\x1b\\"));

        // Every frame is zlib-compressed RGBA of the announced size (source size here: it fits)
        for cmd in s.split("\x1b_G").filter(|c| c.starts_with("a=T,") || c.starts_with("a=f,")) {
            assert!(cmd.contains("s=8,v=6") && cmd.contains("o=z"));
            let b64 = &cmd[cmd.find(';').unwrap() + 1..cmd.find('\x1b').unwrap()];
            let z = B64.decode(b64).unwrap();
            let mut raw = Vec::new();
            std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&z[..]), &mut raw).unwrap();
            assert_eq!(raw.len(), 8 * 6 * 4);
        }
    }

    #[test]
    fn single_frame_gif_is_not_animated() {
        assert!(gif_animation(&mut Vec::new(), &test_gif(1), 20, 10).unwrap().is_none());
        assert!(is_gif(&test_gif(1)));
    }
}
