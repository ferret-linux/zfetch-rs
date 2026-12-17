// Built-in animations, drawn on the fly in the theme's art colors and played by the terminal
// through the Kitty animation protocol (see image.rs). Every animation is a function of
// t in [0, 1) whose motions complete whole cycles, so the last frame flows into the first.
// Backgrounds are transparent.

use std::f32::consts::TAU;

pub const NAMES: &[&str] = &["orbit", "rings", "pulse", "lava", "donut"];

// Frame delay; 20 fps
pub const DELAY_MS: u32 = 50;

type Rgb = [f32; 3];

// A frame being drawn: straight (non-premultiplied) RGBA in 0..1
struct Canvas {
    size: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(size: usize) -> Self {
        Self { size, px: vec![[0.0; 4]; size * size] }
    }

    // Composite `color` with coverage `a` over pixel i
    fn over(&mut self, i: usize, color: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let d = &mut self.px[i];
        let out_a = a + d[3] * (1.0 - a);
        for c in 0..3 {
            d[c] = (color[c] * a + d[c] * d[3] * (1.0 - a)) / out_a;
        }
        d[3] = out_a;
    }

    // Run `f` for every pixel with its position in [-1, 1]^2
    fn each(&mut self, mut f: impl FnMut(&mut Self, usize, f32, f32)) {
        let n = self.size as f32;
        for y in 0..self.size {
            for x in 0..self.size {
                let (u, v) = ((x as f32 + 0.5) / n * 2.0 - 1.0, (y as f32 + 0.5) / n * 2.0 - 1.0);
                f(self, y * self.size + x, u, v);
            }
        }
    }

    fn into_rgba(self) -> Vec<u8> {
        self.px.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
    }
}

// Coverage of a shape at signed distance `d` (negative inside), antialiased over `aa`
fn cover(d: f32, aa: f32) -> f32 {
    (0.5 - d / aa).clamp(0.0, 1.0)
}

fn rgb(c: [u8; 3]) -> Rgb {
    c.map(|v| v as f32 / 255.0)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

// Angle difference wrapped to [-pi, pi]
fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI
}

// Planets with fading trails circling a glowing sun
fn orbit(c: &mut Canvas, t: f32, pal: &[Rgb; 8], aa: f32) {
    // (orbit radius, turns per loop, size, color, phase) -> per-frame angle and position
    let planets = [(0.40, 3.0, 0.075, 3, 0.0), (0.62, 2.0, 0.09, 5, 0.33), (0.85, 1.0, 0.07, 2, 0.66)].map(
        |(orbit_r, speed, size, color, phase)| {
            let a = TAU * (t * speed + phase);
            (orbit_r, size, pal[color], a, orbit_r * a.cos(), orbit_r * a.sin())
        },
    );
    let m = TAU * t * 6.0;
    let moon = (planets[1].4 + 0.15 * m.cos(), planets[1].5 + 0.15 * m.sin());
    let sun = 0.15;
    c.each(|c, i, u, v| {
        let (r, ang) = ((u * u + v * v).sqrt(), v.atan2(u));
        // sun with a soft glow
        if r < sun + 0.12 {
            c.over(i, pal[1], (1.0 - (r - sun).max(0.0) / 0.12).powi(3) * 0.35);
            c.over(i, pal[1], cover(r - sun, aa));
        }
        for &(orbit_r, size, color, a, px, py) in &planets {
            // faint orbit line, brighter along the trail behind the planet
            let line = (r - orbit_r).abs();
            if line < 0.03 {
                let behind = wrap(a - ang).rem_euclid(TAU);
                let trail = (1.0 - behind / 2.2).max(0.0);
                c.over(i, color, cover(line - 0.006 - trail * 0.012, aa) * (0.18 + 0.5 * trail));
            }
            c.over(i, color, cover(((u - px).powi(2) + (v - py).powi(2)).sqrt() - size, aa));
        }
        c.over(i, pal[0], cover(((u - moon.0).powi(2) + (v - moon.1).powi(2)).sqrt() - 0.03, aa));
    });
}

// Concentric arcs rotating in alternating directions while they grow and shrink
fn rings(c: &mut Canvas, t: f32, pal: &[Rgb; 8], aa: f32) {
    let width = 0.075;
    // (radius, color, arc middle, arc length) for this frame
    let mut k = 0.0;
    let rings = [(0.22, 2.0, 3), (0.44, -1.0, 4), (0.66, 1.0, 5), (0.88, -2.0, 0)].map(|(radius, speed, color)| {
        let len = std::f32::consts::PI * (1.0 + 0.6 * (TAU * t + k * 1.3).sin());
        k += 1.0;
        (radius, pal[color], TAU * t * speed + len / 2.0, len)
    });
    c.each(|c, i, u, v| {
        let r = (u * u + v * v).sqrt();
        if !(0.22 - width..=0.88 + width).contains(&r) {
            return;
        }
        let ang = v.atan2(u);
        for &(radius, color, mid, len) in &rings {
            if (r - radius).abs() > width {
                continue;
            }
            // distance along the ring from the arc, then to a capsule around the arc
            let off = (wrap(ang - mid).abs() - len / 2.0).max(0.0) * radius;
            let d = (off * off + (r - radius).powi(2)).sqrt() - width / 2.0;
            c.over(i, color, cover(d, aa));
        }
    });
}

// Rings of dots swelling in a wave that travels outward, each ring drifting one dot per loop
fn pulse(c: &mut Canvas, t: f32, pal: &[Rgb; 8], aa: f32) {
    let colors = [3, 4, 5, 0, 1];
    c.each(|c, i, u, v| {
        let (r, ang) = ((u * u + v * v).sqrt(), v.atan2(u));
        let wave = |ring: f32| 0.5 + 0.5 * (TAU * (t - ring / 6.0)).cos();
        // center dot
        c.over(i, pal[2], cover(r - (0.05 + 0.04 * wave(0.0)), aa));
        let ring = (r / 0.18).round();
        if !(1.0..=5.0).contains(&ring) {
            return;
        }
        let count = 6.0 * ring;
        let dir = if ring as i32 % 2 == 0 { -1.0 } else { 1.0 };
        let spin = dir * TAU * t / count;
        let slot = ((ang - spin) / TAU * count).round();
        let a = slot / count * TAU + spin;
        let (dx, dy) = (u - ring * 0.18 * a.cos(), v - ring * 0.18 * a.sin());
        let size = 0.022 + 0.034 * wave(ring);
        c.over(i, pal[colors[ring as usize - 1]], cover((dx * dx + dy * dy).sqrt() - size, aa));
    });
}

// Metaballs drifting on looping paths, blending their colors where they merge
fn lava(c: &mut Canvas, t: f32, pal: &[Rgb; 8], _aa: f32) {
    // (x amp, x freq, y amp, y freq, phase, radius, color)
    let balls = [
        (0.45, 1.0, 0.50, 2.0, 0.0, 0.24, 0),
        (0.50, 2.0, 0.40, 1.0, 0.25, 0.20, 1),
        (0.40, 1.0, 0.55, 1.0, 0.5, 0.22, 5),
        (0.55, 1.0, 0.35, 3.0, 0.7, 0.17, 3),
        (0.30, 3.0, 0.45, 2.0, 0.1, 0.19, 4),
    ];
    let centers: Vec<_> = balls
        .iter()
        .map(|&(ax, fx, ay, fy, ph, r, col)| {
            (ax * (TAU * (fx * t + ph)).sin(), ay * (TAU * (fy * t + ph * 1.7)).cos(), r * r, pal[col])
        })
        .collect();
    let edge = 2.0 / c.size as f32 * 6.0;
    c.each(|c, i, u, v| {
        // flat colors (the strongest blob's) compress far better than blended gradients
        let (mut field, mut best, mut color) = (0.0, 0.0, [0.0; 3]);
        for &(x, y, r2, col) in &centers {
            let f = r2 / ((u - x).powi(2) + (v - y).powi(2)).max(1e-5);
            field += f;
            if f > best {
                (best, color) = (f, col);
            }
        }
        let a = ((field - 1.0) / edge + 0.5).clamp(0.0, 1.0);
        // a lighter core band
        let core = if field > 2.6 { 0.3 } else { 0.0 };
        c.over(i, mix(color, [1.0; 3], core), a);
    });
}

// A spinning, shaded torus
fn donut(c: &mut Canvas, t: f32, pal: &[Rgb; 8], _aa: f32) {
    let (big_r, small_r) = (0.58, 0.26);
    let (a, b) = (TAU * t, TAU * t * 2.0);
    let (sa, ca, sb, cb) = (a.sin(), a.cos(), b.sin(), b.cos());
    let n = c.size;
    let scale = n as f32 / 2.0 * 0.98;
    let mut depth = vec![f32::MIN; n * n];
    let mut shade = vec![-1.0f32; n * n];
    let steps_around = n * 3;
    let steps_tube = n;
    let table = |n: usize| (0..n).map(|k| (TAU * k as f32 / n as f32).sin_cos()).collect::<Vec<_>>();
    let around = table(steps_around);
    for (st, ct) in table(steps_tube) {
        for &(sp, cp) in &around {
            // point and normal on the torus, rotated about x (a) then z (b)
            let (x0, y0, z0) = ((big_r + small_r * ct) * cp, (big_r + small_r * ct) * sp, small_r * st);
            let (nx0, ny0, nz0) = (ct * cp, ct * sp, st);
            let rot = |x: f32, y: f32, z: f32| {
                let (y1, z1) = (y * ca - z * sa, y * sa + z * ca);
                (x * cb - y1 * sb, x * sb + y1 * cb, z1)
            };
            let (x, y, z) = rot(x0, y0, z0);
            let (nx, ny, nz) = rot(nx0, ny0, nz0);
            let px = (n as f32 / 2.0 + x * scale) as isize;
            let py = (n as f32 / 2.0 - y * scale) as isize;
            if px < 0 || py < 0 || px >= n as isize || py >= n as isize {
                continue;
            }
            let idx = py as usize * n + px as usize;
            if z > depth[idx] {
                depth[idx] = z;
                // light from the upper left, toward the viewer
                shade[idx] = (nx * -0.45 + ny * 0.55 + nz * 0.70).max(0.0);
            }
        }
    }
    let (dark, light) = (pal[4], pal[3]);
    for (i, &s) in shade.iter().enumerate() {
        if s >= 0.0 {
            // a few flat shading bands: stylized, and compresses far better than a gradient
            let lum = 0.25 + 0.75 * ((s * 6.0).floor() / 5.0).min(1.0);
            c.over(i, mix(dark.map(|v| v * 0.45), light, lum), 1.0);
        }
    }
}

fn frame_count(name: &str) -> usize {
    match name {
        "orbit" | "lava" => 96,
        "donut" => 72,
        _ => 60,
    }
}

// Every frame of animation `name` as RGBA, `size` x `size` pixels. None for an unknown name.
pub fn render(name: &str, size: u32, palette: [[u8; 3]; 8]) -> Option<Vec<Vec<u8>>> {
    let draw: fn(&mut Canvas, f32, &[Rgb; 8], f32) = match name {
        "orbit" => orbit,
        "rings" => rings,
        "pulse" => pulse,
        "lava" => lava,
        "donut" => donut,
        _ => return None,
    };
    let pal = palette.map(rgb);
    let size = size.clamp(16, 1024) as usize;
    let aa = 2.0 / size as f32 * 1.5;
    let count = frame_count(name);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let mut frames = vec![Vec::new(); count];
    std::thread::scope(|s| {
        for (part, chunk) in frames.chunks_mut(count.div_ceil(threads)).enumerate() {
            let pal = &pal;
            s.spawn(move || {
                let first = part * count.div_ceil(threads);
                for (k, out) in chunk.iter_mut().enumerate() {
                    let mut c = Canvas::new(size);
                    draw(&mut c, (first + k) as f32 / count as f32, pal, aa);
                    *out = c.into_rgba();
                }
            });
        }
    });
    Some(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_animation_renders_and_loops() {
        let pal = [
            [255, 0, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 255, 255],
            [0, 0, 255],
            [255, 0, 255],
            [128, 0, 0],
            [128, 0, 128],
        ];
        for name in NAMES {
            let frames = render(name, 48, pal).unwrap();
            assert_eq!(frames.len(), frame_count(name));
            assert!(frames.iter().all(|f| f.len() == 48 * 48 * 4));
            // Something visible, and it moves
            assert!(frames[0].chunks(4).any(|p| p[3] > 0), "{name} draws nothing");
            assert_ne!(frames[0], frames[frames.len() / 3], "{name} doesn't move");
            // The frame after the last is the first one again: drawing t = 1 matches t = 0
            let mut end = Canvas::new(48);
            let draw: fn(&mut Canvas, f32, &[Rgb; 8], f32) = match *name {
                "orbit" => orbit,
                "rings" => rings,
                "pulse" => pulse,
                "lava" => lava,
                _ => donut,
            };
            draw(&mut end, 1.0, &pal.map(rgb), 2.0 / 48.0 * 1.5);
            let diff = end.into_rgba().iter().zip(&frames[0]).filter(|(a, b)| a.abs_diff(**b) > 8).count();
            assert!(diff < 48 * 48 * 4 / 100, "{name} doesn't loop seamlessly ({diff} differing channels)");
        }
        assert!(render("nope", 48, pal).is_none());
    }
}
