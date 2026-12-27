//! The patterns behind the pages, as drawings. Each app turns them into pixels.
use crate::Pattern;
use std::fmt::Write;

// Larger than most windows. The top right corner is the one of the window, so
// resizing only shows more or less of it.
pub const WIDTH: f32 = 1600.;
pub const HEIGHT: f32 = 1000.;
/// The lines of a pattern, how wide they are, and how strong where the light
/// falls.
pub struct Lines {
    path: String,
    width: f32,
    strength: f32,
}

/// The part of the whole pattern to draw.
#[derive(Clone, Copy)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl View {
    /// This much of the top right corner, where the light falls.
    pub fn corner(width: f32, height: f32) -> Self {
        Self {
            x: WIDTH - width,
            y: 0.,
            width,
            height,
        }
    }
}

pub fn lines(pattern: Pattern) -> Lines {
    let mut d = String::new();
    let (width, strength) = match pattern {
        Pattern::Plain => (0., 0.),
        Pattern::Graphite => {
            for i in 0..52 {
                let p = i as f32 / 51.;
                let _ = write!(
                    d,
                    "M533 {} C962 {} {} {} {} -85 ",
                    175. + p * 160.,
                    170. - p * 250.,
                    1116. + p * 209.,
                    105. + p * 140.,
                    1215. + p * 242.,
                );
            }
            (0.75, 0.14)
        }
        Pattern::Waves => {
            for i in 0..64 {
                let p = i as f32 / 63.;
                let _ = write!(
                    d,
                    "M100 {} C700 {} {} {} {} {} ",
                    560. + p * 300.,
                    560. - p * 330.,
                    800. + p * 330.,
                    150. + p * 420.,
                    1180. + p * 420.,
                    p * 60. - 60.,
                );
            }
            (0.9, 0.22)
        }
        Pattern::Silk => {
            for i in 0..70 {
                let p = i as f32 / 69.;
                for step in 0..=80 {
                    let u = step as f32 / 80.;
                    let spread = 0.22 + 0.78 * (u * 4.1 + 0.5).sin().powi(2);
                    let y = 330.
                        + (p - 0.5) * 820. * spread
                        + 120. * (u * 6.3 + 0.4).sin()
                        + 40. * (u * 11. + p * 3.).sin();
                    let pen = if step == 0 { 'M' } else { 'L' };
                    let _ = write!(d, "{pen}{} {y:.1} ", u * WIDTH);
                }
            }
            (0.9, 0.2)
        }
        Pattern::Contours => {
            contours(&mut d);
            (1.1, 0.19)
        }
        Pattern::Rings => {
            for i in 0..67 {
                let r = 40. + i as f32 * 22.;
                let _ = write!(
                    d,
                    "M{} 60 a{r} {r} 0 1 0 {} 0 a{r} {r} 0 1 0 {} 0 ",
                    WIDTH - 150. - r,
                    2. * r,
                    -2. * r
                );
            }
            (1., 0.17)
        }
        Pattern::Banknote => {
            rosette(&mut d);
            (0.8, 0.14)
        }
        Pattern::Dots => {
            for x in (4..WIDTH as i32).step_by(20) {
                for y in (16..HEIGHT as i32).step_by(20) {
                    let _ = write!(d, "M{x} {y}h.01 ");
                }
            }
            (2.4, 0.3)
        }
    };
    Lines {
        path: d,
        width,
        strength,
    }
}

/// The engraved rosette of a banknote: rings of waves, each a little turned.
fn rosette(d: &mut String) {
    use std::f32::consts::TAU;
    for (radius, wave, petals, turns) in [
        (130., 80., 6., 12),
        (330., 110., 10., 16),
        (590., 135., 16., 20),
        (900., 160., 22., 24),
        (1260., 185., 28., 28),
    ] {
        let steps = petals as usize * 28;
        for turn in 0..turns {
            let phase = TAU * turn as f32 / turns as f32;
            for step in 0..steps {
                let angle = TAU * step as f32 / steps as f32;
                let r = radius + wave * (petals * angle + phase).sin();
                let (x, y) = (WIDTH - 300. + r * angle.cos(), 110. + r * angle.sin());
                let pen = if step == 0 { 'M' } else { 'L' };
                let _ = write!(d, "{pen}{x:.1} {y:.1} ");
            }
            d.push_str("Z ");
        }
    }
}

/// The height lines of a smooth landscape, by marching squares.
fn contours(d: &mut String) {
    const STEP: f32 = 10.;
    let (columns, rows) = ((WIDTH / STEP) as usize, (HEIGHT / STEP) as usize);
    let land = |column: usize, row: usize| {
        let (x, y) = (column as f32 * STEP / 310., row as f32 * STEP / 310.);
        (x * 1.1 + 0.6 * (y * 1.3).sin()).sin()
            + (y * 1.2 - 0.7 * (x * 0.9 + 1.).sin()).cos()
            + 0.5 * (x * 2.1 + y * 1.7).sin()
            + 0.3 * (x * 0.7 - y * 2.6).cos()
    };
    let land: Vec<Vec<f32>> = (0..=rows)
        .map(|row| (0..=columns).map(|column| land(column, row)).collect())
        .collect();
    for level in 0..32 {
        let level = level as f32 * 0.17 - 2.6;
        for row in 0..rows {
            for column in 0..columns {
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| {
                    let (x, y) = (column + x, row + y);
                    (x as f32 * STEP, y as f32 * STEP, land[y][x] - level)
                });
                let mut pen = 'M';
                for i in 0..4 {
                    let ((ax, ay, a), (bx, by, b)) = (corners[i], corners[(i + 1) % 4]);
                    if a * b < 0. {
                        let p = a / (a - b);
                        let _ = write!(
                            d,
                            "{pen}{:.1} {:.1} ",
                            ax + (bx - ax) * p,
                            ay + (by - ay) * p
                        );
                        pen = if pen == 'M' { 'L' } else { 'M' };
                    }
                }
            }
        }
    }
}

/// `page` and `ink` are the colors of the theme, and `thicker` makes the lines
/// of a small picture strong enough.
pub fn svg(
    pattern: Pattern,
    lines: &Lines,
    light: bool,
    (page, ink): (u32, u32),
    view: View,
    thicker: f32,
) -> String {
    let Lines {
        path,
        width,
        strength,
    } = lines;
    let graphite = pattern == Pattern::Graphite;
    let strength = match (light, graphite) {
        (false, _) => *strength,
        (true, false) => strength * 0.85,
        (true, true) => strength * 0.6,
    };
    // Dots cover the page. Lines run out into the dark.
    let rest = if pattern == Pattern::Dots { 0.25 } else { 0. };
    let (page, glow) = match (light, graphite) {
        (false, false) => (page, 0x22242a),
        (true, false) => (page, 0xdfe2e8),
        (false, true) => (0x101114, 0x22242a),
        (true, true) => (0xf3f4f6, 0xe3e6eb),
    };
    let hex = |color: u32| format!("#{color:06x}");
    let (page, ink, glow) = (hex(page), hex(ink), hex(glow));
    // Graphite fades straight down, and its lines come in from the left.
    // Elsewhere the light falls from the top right.
    let (kind, light, fade) = if graphite {
        (
            "linearGradient",
            r#"x1="0" y1="0" x2="0" y2="475""#.to_string(),
            r#"x1="1435" y1="0" x2="654" y2="0""#.to_string(),
        )
    } else {
        (
            "radialGradient",
            format!(r#"cx="{}" cy="-150" r="1000""#, WIDTH - 300.),
            format!(r#"cx="{}" cy="0" r="1300""#, WIDTH - 200.),
        )
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}"><defs>
        <{kind} id="light" gradientUnits="userSpaceOnUse" {light}>
          <stop offset="0" stop-color="{glow}"/>
          <stop offset="1" stop-color="{glow}" stop-opacity="0"/>
        </{kind}>
        <{kind} id="ink" gradientUnits="userSpaceOnUse" {fade}>
          <stop offset="0" stop-color="{ink}" stop-opacity="{strength}"/>
          <stop offset="1" stop-color="{ink}" stop-opacity="{}"/>
        </{kind}></defs>
        <rect width="{WIDTH}" height="{HEIGHT}" fill="{page}"/>
        <rect width="{WIDTH}" height="{HEIGHT}" fill="url(#light)"/>
        <path d="{path}" fill="none" stroke="url(#ink)" stroke-width="{}" stroke-linecap="round"/>
        </svg>"##,
        view.x,
        view.y,
        view.width,
        view.height,
        strength * rest,
        width * thicker,
    )
}

/// How much of a pattern a small picture of it has to show. Bands need more
/// room to show their shape than single lines do.
pub fn zoom(pattern: Pattern) -> f32 {
    match pattern {
        Pattern::Waves | Pattern::Silk => 4.5,
        _ => 3.,
    }
}

/// Fine paper grain. Without it the soft light would show its steps. Coarse
/// grain is there to be seen.
pub fn grain(pixels: &mut [u8], coarse: bool, strip: usize) {
    let mut seed = 0x7e35_43ad_u32 ^ (strip as u32).wrapping_mul(0x9e37_79b1);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let speck = (seed >> 30) as i8 - 1;
        // Black or white, and mostly clear.
        let (tone, cover) = (if seed & 1 == 0 { 0 } else { 255 }, seed >> 28);
        for part in &mut pixel[..3] {
            *part = if coarse {
                ((u32::from(*part) * (255 - cover) + tone * cover) / 255) as u8
            } else {
                part.saturating_add_signed(speck)
            };
        }
    }
}

/// How far glass smooths the pattern behind it, in points.
pub const BLUR: f32 = 2.5;

/// Work on strips of a picture at the same time. `work` gets the number of the
/// strip, its first row and its part of `data`, which has `row` items per row.
pub fn strips<T: Send>(data: &mut [T], row: usize, work: impl Fn(usize, usize, &mut [T]) + Sync) {
    const STRIPS: usize = 8;
    let rows = (data.len() / row).div_ceil(STRIPS).max(1);
    std::thread::scope(|scope| {
        for (i, part) in data.chunks_mut(rows * row).enumerate() {
            let work = &work;
            scope.spawn(move || work(i, i * rows, part));
        }
    });
}

/// A softer picture, `step` times smaller. `sigma` is in its own pixels. The
/// fourth part of each pixel is taken to be full.
pub fn soften(pixels: &[u8], width: usize, step: usize, sigma: f32) -> Vec<u8> {
    let (columns, rows) = (width / step, pixels.len() / 4 / width / step);
    let reach = (sigma * 3.).ceil() as usize;
    let mut weights: Vec<f32> = (0..=2 * reach)
        .map(|i| (-(i as f32 - reach as f32).powi(2) / (2. * sigma * sigma)).exp())
        .collect();
    let sum: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|w| *w /= sum);
    // The last pixel goes on past each edge.
    let near = |at: usize, i: usize, count: usize| (at + i).saturating_sub(reach).min(count - 1);

    let mut across = vec![[0_f32; 3]; columns * rows];
    strips(&mut across, columns, |_, first, part| {
        let mut small = vec![[0_f32; 3]; columns];
        for (y, out) in part.chunks_mut(columns).enumerate() {
            for (x, small) in small.iter_mut().enumerate() {
                let mut sum = [0_u32; 3];
                for row in 0..step {
                    let at = (((first + y) * step + row) * width + x * step) * 4;
                    for pixel in pixels[at..at + step * 4].as_chunks::<4>().0 {
                        for (sum, part) in sum.iter_mut().zip(pixel) {
                            *sum += u32::from(*part);
                        }
                    }
                }
                *small = sum.map(|sum| sum as f32 / (step * step) as f32);
            }
            for (x, out) in out.iter_mut().enumerate() {
                for (i, weight) in weights.iter().enumerate() {
                    let pixel = small[near(x, i, columns)];
                    for (out, part) in out.iter_mut().zip(pixel) {
                        *out += part * weight;
                    }
                }
            }
        }
    });
    let mut soft = vec![255; columns * rows * 4];
    strips(&mut soft, columns * 4, |_, first, part| {
        let mut line = vec![[0_f32; 3]; columns];
        for (y, out) in part.chunks_mut(columns * 4).enumerate() {
            line.fill([0.; 3]);
            for (i, weight) in weights.iter().enumerate() {
                let row = near(first + y, i, rows) * columns;
                for (sum, pixel) in line.iter_mut().zip(&across[row..row + columns]) {
                    for (sum, part) in sum.iter_mut().zip(pixel) {
                        *sum += part * weight;
                    }
                }
            }
            for (out, pixel) in out.as_chunks_mut::<4>().0.iter_mut().zip(&line) {
                for (out, part) in out.iter_mut().zip(pixel) {
                    *out = part.round() as u8;
                }
            }
        }
    });
    soft
}
