//! The pattern behind every page, and the glass that cards are made of.
//!
//! The pattern never moves, so a card needs no live blur. It shows its part of
//! a second picture, in which the same pattern is already blurred.
use super::theme::{Cards, Theme};
use gpui::{prelude::*, *};
use image::{Frame, RgbaImage};
use momoni_services::Pattern;
use std::{fmt::Write, sync::Arc};

// Larger than most windows. The top right corner is the one of the window, so
// resizing only shows more or less of it.
const WIDTH: f32 = 1600.;
const HEIGHT: f32 = 1000.;
/// Lines, how wide they are, and how strong where the light falls.
fn lines(pattern: Pattern) -> (String, f32, f32) {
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
    (d, width, strength)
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

/// `view` is the part to show.
fn svg(
    pattern: Pattern,
    (lines, width, strength): &(String, f32, f32),
    light: bool,
    view: Bounds<f32>,
    thicker: f32,
) -> String {
    let t = Theme::new(!light);
    let graphite = pattern == Pattern::Graphite;
    let strength = match (light, graphite) {
        (false, _) => *strength,
        (true, false) => strength * 0.85,
        (true, true) => strength * 0.6,
    };
    // Dots cover the page. Lines run out into the dark.
    let rest = if pattern == Pattern::Dots { 0.25 } else { 0. };
    let (page, glow) = match (light, graphite) {
        (false, false) => (t.page, 0x22242a),
        (true, false) => (t.page, 0xdfe2e8),
        (false, true) => (0x101114, 0x22242a),
        (true, true) => (0xf3f4f6, 0xe3e6eb),
    };
    let hex = |color: u32| format!("#{color:06x}");
    let (page, ink, glow) = (hex(page), hex(t.ink), hex(glow));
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
        <path d="{lines}" fill="none" stroke="url(#ink)" stroke-width="{}" stroke-linecap="round"/>
        </svg>"##,
        view.origin.x,
        view.origin.y,
        view.size.width,
        view.size.height,
        strength * rest,
        width * thicker,
    )
}

fn raster(svg: &str, width: f32, height: f32, renderer: &SvgRenderer) -> Arc<RenderImage> {
    let tree = renderer.parse_svg(svg.as_bytes()).expect("valid pattern");
    let size = size(DevicePixels(width as i32), DevicePixels(height as i32));
    renderer
        .render_parsed(&tree, SvgSize::ExactSize(size))
        .expect("render pattern")
}

/// Fine paper grain. Without it the soft light would show its steps. Coarse
/// grain is there to be seen.
fn grain(bgra: &mut [u8], coarse: bool, strip: usize) {
    let mut seed = 0x7e35_43ad_u32 ^ (strip as u32).wrapping_mul(0x9e37_79b1);
    for pixel in bgra.as_chunks_mut::<4>().0 {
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

fn picture(bgra: Vec<u8>, width: usize, height: usize) -> Arc<RenderImage> {
    let image = RgbaImage::from_raw(width as u32, height as u32, bgra).expect("the same size");
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// Work on strips of a picture at the same time. `work` gets the number of the
/// strip, its first row and its part of `data`, which has `row` items per row.
fn strips<T: Send>(data: &mut [T], row: usize, work: impl Fn(usize, usize, &mut [T]) + Sync) {
    const STRIPS: usize = 8;
    let rows = (data.len() / row).div_ceil(STRIPS).max(1);
    std::thread::scope(|scope| {
        for (i, part) in data.chunks_mut(rows * row).enumerate() {
            let work = &work;
            scope.spawn(move || work(i, i * rows, part));
        }
    });
}

/// A softer picture, `step` times smaller. `sigma` is in its own pixels.
fn soften(bgra: &[u8], width: usize, step: usize, sigma: f32) -> Vec<u8> {
    let (columns, rows) = (width / step, bgra.len() / 4 / width / step);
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
                    for pixel in bgra[at..at + step * 4].as_chunks::<4>().0 {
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

/// Sharp for the page, blurred for cards.
type Pair = [Arc<RenderImage>; 2];

#[derive(Clone, Copy, PartialEq)]
struct Look {
    pattern: Pattern,
    light: bool,
    scale: f32,
}

impl Look {
    fn draw(self, renderer: &SvgRenderer) -> Pair {
        const BLUR: f32 = 2.5;
        let (width, height) = (
            (WIDTH * self.scale) as usize,
            (HEIGHT * self.scale) as usize,
        );
        let lines = lines(self.pattern);
        let mut sharp = vec![0; width * height * 4];
        strips(&mut sharp, width * 4, |_, first, part| {
            // Lines are cut a little differently at the edge of a picture, so
            // draw past the strip and leave that out.
            const SPARE: usize = 4;
            let rows = part.len() / 4 / width + 2 * SPARE;
            let view = Bounds::new(
                point(0., (first as f32 - SPARE as f32) / self.scale),
                size(WIDTH, rows as f32 / self.scale),
            );
            let svg = svg(self.pattern, &lines, self.light, view, 1.);
            let image = raster(&svg, width as f32, rows as f32, renderer);
            let bytes = image.as_bytes(0).expect("one frame");
            part.copy_from_slice(&bytes[SPARE * width * 4..][..part.len()]);
        });
        let step = (self.scale.round() as usize).max(1);
        let mut soft = soften(&sharp, width, step, BLUR * self.scale / step as f32);
        // Glass smooths the paper behind it.
        let coarse = self.pattern == Pattern::Graphite;
        strips(&mut sharp, width * 4, |i, _, part| grain(part, coarse, i));
        strips(&mut soft, width / step * 4, |i, _, part| {
            grain(part, false, i)
        });
        [
            picture(sharp, width, height),
            picture(soft, width / step, height / step),
        ]
    }
}

/// How many looks stay while one is being chosen, so going back is instant.
const KEPT: usize = 3;

#[derive(Default)]
struct Backdrop {
    /// None without a pattern.
    look: Option<Look>,
    /// The one shown last comes first.
    drawn: Vec<(Look, Pair)>,
    drawing: Vec<Look>,
}
impl Global for Backdrop {}

impl Backdrop {
    /// The last pattern stays until the new one is there, but not across themes.
    fn images(&self) -> Option<Pair> {
        let look = self.look?;
        let (first, images) = self.drawn.first()?;
        (first.light == look.light).then(|| images.clone())
    }

    /// Put the chosen look first once it is there.
    fn show(&mut self) {
        if let Some(i) = self.drawn.iter().position(|(l, _)| Some(*l) == self.look) {
            self.drawn[..=i].rotate_right(1);
        }
    }
}

/// The pictures are large, so old ones leave the memory at once.
fn keep(count: usize, cx: &mut App) {
    let drawn = &mut cx.default_global::<Backdrop>().drawn;
    let old = drawn.split_off(count.min(drawn.len()));
    for image in old.into_iter().flat_map(|(_, images)| images) {
        cx.drop_image(image, None);
    }
}

/// Draw a look away from the main thread, unless it is there already.
fn draw(look: Look, cx: &mut App) {
    let backdrop = cx.default_global::<Backdrop>();
    let known = backdrop.drawn.iter().any(|(l, _)| *l == look);
    if look.pattern == Pattern::Plain || known || backdrop.drawing.contains(&look) {
        return;
    }
    backdrop.drawing.push(look);
    let renderer = cx.svg_renderer();
    let drawing = cx
        .background_executor()
        .spawn(async move { look.draw(&renderer) });
    cx.spawn(async move |cx| {
        let images = drawing.await;
        cx.update(|cx| {
            let backdrop = cx.default_global::<Backdrop>();
            backdrop.drawing.retain(|l| *l != look);
            // Behind the one that is shown.
            let place = backdrop.drawn.len().min(1);
            backdrop.drawn.insert(place, (look, images));
            backdrop.show();
            let chosen = backdrop.look == Some(look);
            keep(KEPT, cx);
            if chosen {
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// Show the chosen pattern. `choosing` keeps the looks chosen before.
pub(super) fn prepare(pattern: Pattern, t: Theme, scale: f32, choosing: bool, cx: &mut App) {
    let look = (pattern != Pattern::Plain).then_some(Look {
        pattern,
        light: t.light(),
        scale,
    });
    let backdrop = cx.default_global::<Backdrop>();
    if backdrop.look != look {
        backdrop.look = look;
        backdrop.show();
    }
    if let Some(look) = look {
        draw(look, cx);
    }
    if !choosing {
        keep(usize::from(look.is_some()), cx);
    }
}

/// Have a look ready before it is chosen, because the pointer is on it.
pub(super) fn expect(pattern: Pattern, light: bool, scale: f32, cx: &mut App) {
    draw(
        Look {
            pattern,
            light,
            scale,
        },
        cx,
    );
}

/// Where the whole pattern lies in a window.
fn place(window: &Window) -> Bounds<Pixels> {
    let view = window.viewport_size();
    let scale = (view.width / px(WIDTH))
        .max(view.height / px(HEIGHT))
        .max(1.);
    let all = size(px(WIDTH * scale), px(HEIGHT * scale));
    Bounds::new(point(view.width - all.width, px(0.)), all)
}

/// The layer behind a page.
pub(super) fn backdrop() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, cx| {
            let images = cx.try_global::<Backdrop>().and_then(Backdrop::images);
            if let Some([sharp, _]) = images {
                let all = place(window);
                let _ = window.paint_image(bounds, all, Corners::default(), sharp, 0, false);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// What a card is made of: glass over a pattern, otherwise a flat colour.
pub(super) fn surface(d: Div, t: Theme, radius: f32) -> Div {
    let d = d.rounded(px(radius));
    if t.cards != Cards::Glass {
        return d.bg(rgb(t.rail)).when(t.cards == Cards::Edged, |d| {
            // A shadow takes no room, so nothing moves.
            d.shadow(vec![BoxShadow {
                color: Hsla::from(rgb(t.ink)).alpha(0.07),
                offset: Point::default(),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            }])
        });
    }
    d.child(pane(t, radius, false)).relative()
}

/// What a menu is made of. Its glass is brighter than the cards it lies on, and
/// hides their text like every glass here, since only the pattern shows through.
pub(super) fn menu(t: Theme, radius: f32) -> Div {
    let d = div().rounded(px(radius));
    if t.cards == Cards::Glass {
        return d.child(pane(t, radius, true)).relative();
    }
    d.bg(rgb(t.raised))
        .border_1()
        .border_color(rgb(t.rule))
        .shadow_lg()
}

fn pane(t: Theme, radius: f32, raised: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| glass(bounds, t, radius, raised, window, cx),
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// How far the edge of the glass bends what is behind it, and how wide it is.
const BEND: f32 = 16.;
const EDGE: f32 = 9.;
const RINGS: usize = 6;

fn glass(
    bounds: Bounds<Pixels>,
    t: Theme,
    radius: f32,
    raised: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let white = |alpha: f32| Hsla::from(rgb(0xffffff)).alpha(alpha);
    let light = t.light();
    window.paint_drop_shadows(
        bounds,
        Corners::all(px(radius)),
        &[BoxShadow {
            color: Hsla::from(rgb(0)).alpha(match (light, raised) {
                (true, false) => 0.06,
                (true, true) => 0.16,
                (false, false) => 0.28,
                (false, true) => 0.5,
            }),
            offset: point(px(0.), px(8.)),
            blur_radius: px(30.),
            spread_radius: px(0.),
            inset: false,
        }],
    );
    let images = cx.try_global::<Backdrop>().and_then(Backdrop::images);
    let Some([_, blurred]) = images else {
        let color = if raised { t.raised } else { t.rail };
        window.paint_quad(fill(bounds, rgb(color)).corner_radii(px(radius)));
        return;
    };
    let all = place(window);
    for ring in 0..=RINGS {
        let p = ring as f32 / RINGS as f32;
        let inset = px(EDGE * p);
        let part = bounds.inset(inset);
        if part.size.width <= px(0.) || part.size.height <= px(0.) {
            break;
        }
        // Bent most at the rim and not at all inside.
        let bend = BEND * (1. - p) * (1. - p);
        let zoom = |length: Pixels| 1. + 2. * bend / f32::from(length).max(80.);
        let (x, y) = (zoom(bounds.size.width), zoom(bounds.size.height));
        let middle = bounds.center();
        let image = Bounds::new(
            point(
                middle.x + (all.left() - middle.x) * x,
                middle.y + (all.top() - middle.y) * y,
            ),
            size(all.size.width * x, all.size.height * y),
        );
        let round = px(radius) - inset;
        // An edge outside the window is not a rounded one.
        let corner = |inside: bool| if inside { round } else { px(0.) };
        let (above, below) = (part.top() >= image.top(), part.bottom() <= image.bottom());
        let corners = Corners {
            top_left: corner(above),
            top_right: corner(above),
            bottom_left: corner(below),
            bottom_right: corner(below),
        };
        let _ = window.paint_image(part, image, corners, blurred.clone(), 0, false);
    }
    let (top, bottom, edge, shine) = match (light, raised) {
        (true, false) => (0.62, 0.5, 0.7, 1.),
        (true, true) => (0.78, 0.68, 0.9, 1.),
        (false, false) => (0.085, 0.05, 0.07, 0.26),
        (false, true) => (0.15, 0.115, 0.13, 0.36),
    };
    let tint = linear_gradient(
        180.,
        linear_color_stop(white(top), 0.),
        linear_color_stop(white(bottom), 1.),
    );
    window.paint_quad(quad(
        bounds,
        px(radius),
        tint,
        px(1.),
        white(edge),
        BorderStyle::Solid,
    ));
    // Light on the upper edge, strongest in the middle.
    let half = bounds.size.width / 2. - px(radius);
    for (x, from, to) in [
        (bounds.left() + px(radius), 0., shine),
        (bounds.center().x, shine, 0.),
    ] {
        let line = Bounds::new(point(x, bounds.top()), size(half, px(1.)));
        let shade = linear_gradient(
            90.,
            linear_color_stop(white(from), 0.),
            linear_color_stop(white(to), 1.),
        );
        window.paint_quad(fill(line, shade));
    }
}

/// A small picture of a pattern, for choosing one.
pub(super) fn preview(
    pattern: Pattern,
    light: bool,
    scale: f32,
    renderer: &SvgRenderer,
) -> Arc<RenderImage> {
    // Bands need more room to show their shape than single lines do.
    let zoom = match pattern {
        Pattern::Waves | Pattern::Silk => 4.5,
        _ => 3.,
    };
    let (width, height) = (214., 124.);
    let view = size(width * zoom, height * zoom);
    let view = Bounds::new(point(WIDTH - view.width, 0.), view);
    let svg = svg(pattern, &lines(pattern), light, view, zoom * 0.55);
    let image = raster(&svg, width * scale, height * scale, renderer);
    if pattern == Pattern::Graphite {
        let mut bytes = image.as_bytes(0).expect("one frame").to_vec();
        grain(&mut bytes, true, 0);
        let size = image.size(0);
        return picture(bytes, size.width.0 as usize, size.height.0 as usize);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::{HEIGHT, Look, Pattern, WIDTH, lines, preview, raster, svg};
    use gpui::{Bounds, SvgRenderer, point, size};
    use std::sync::Arc;

    #[test]
    fn strips_make_one_picture_without_seams() {
        let renderer = SvgRenderer::new(Arc::new(()));
        for pattern in [Pattern::Graphite, Pattern::Waves, Pattern::Rings] {
            let look = Look {
                pattern,
                light: false,
                scale: 1.,
            };
            let [sharp, soft] = look.draw(&renderer);
            assert_eq!(sharp.size(0), soft.size(0));
            let all = Bounds::new(point(0., 0.), size(WIDTH, HEIGHT));
            let whole = svg(pattern, &lines(pattern), false, all, 1.);
            let whole = raster(&whole, WIDTH, HEIGHT, &renderer);
            let off = |(a, b): (&u8, &u8)| a.abs_diff(*b);
            // The whole one is itself a little off at its own top edge.
            let edge = 2 * 4 * WIDTH as usize;
            let pixels = sharp.as_bytes(0).unwrap().iter();
            let pixels = pixels.zip(whole.as_bytes(0).unwrap()).skip(edge);
            let most = pixels.map(off).max();
            // The grain alone changes up to 15.
            assert!(most <= Some(16), "{pattern:?} is off by {most:?}");
        }
    }

    #[test]
    fn every_pattern_draws_something_of_its_own() {
        let renderer = SvgRenderer::new(Arc::new(()));
        for light in [false, true] {
            let mut seen = vec![];
            for pattern in Pattern::ALL {
                let image = preview(pattern, light, 1., &renderer);
                let bytes = image.as_bytes(0).unwrap().to_vec();
                assert!(bytes.chunks(4).all(|pixel| pixel[3] == 255));
                assert!(!seen.contains(&bytes), "{pattern:?}");
                seen.push(bytes);
            }
        }
    }
}
