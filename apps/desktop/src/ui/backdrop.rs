//! Stationary paper grain and a fine engraved curve behind the page chrome.
use super::theme::Theme;
use gpui::{prelude::*, *};
use image::{Frame, Rgba, RgbaImage};
use std::sync::{Arc, LazyLock};

const EDGE: u32 = 256;

// One monochrome tile for all scales and themes. Black and white specks
// have different coverage so the result stays subtle on either surface.
static GRAIN: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let mut seed = 0x7e35_43ad_u32;
    let tile = RgbaImage::from_fn(EDGE, EDGE, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = if seed & 1 == 0 { 0 } else { 255 };
        Rgba([v, v, v, (seed >> 28) as u8])
    });
    Arc::new(RenderImage::new([Frame::new(tile)]))
});

// Rasterize the engraving once per appearance. Resizing, scrolling and
// chart interactions only composite this layer, even on Retina displays.
#[derive(Default)]
pub(crate) struct Backdrop {
    curves: [Option<Arc<RenderImage>>; 2],
}

fn engraving(light: bool, cx: &App) -> Arc<RenderImage> {
    use std::fmt::Write;
    let (ink, opacity) = if light {
        ("#151517", 0.08)
    } else {
        ("#f7f8fa", 0.14)
    };
    let mut lines = String::new();
    for i in 0..52 {
        let p = i as f32 / 51.;
        write!(
            lines,
            "M30 {} C420 {} {} {} {} -85 ",
            175. + p * 160.,
            170. - p * 250.,
            560. + p * 190.,
            105. + p * 140.,
            650. + p * 220.
        )
        .unwrap();
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 250">
        <defs><linearGradient id="fade">
          <stop offset="14%" stop-color="{ink}" stop-opacity="0"/>
          <stop offset="85%" stop-color="{ink}" stop-opacity="{opacity}"/>
        </linearGradient></defs>
        <path d="{lines}" stroke="url(#fade)" fill="none" stroke-width=".7"/>
    </svg>"#
    );
    let renderer = cx.svg_renderer();
    let tree = renderer.parse_svg(svg.as_bytes()).expect("valid engraving");
    renderer
        .render_parsed(
            &tree,
            SvgSize::ExactSize(size(DevicePixels(2400), DevicePixels(600))),
        )
        .expect("render engraving")
}

impl Backdrop {
    pub(super) fn render(&mut self, t: Theme, cx: &App) -> impl IntoElement + use<> {
        let curves = self.curves[t.light() as usize]
            .get_or_insert_with(|| engraving(t.light(), cx))
            .clone();
        let (top, bottom) = if t.light() {
            (0xe3e6eb, 0xf3f4f6)
        } else {
            (0x22242a, 0x101114)
        };
        div()
            .absolute()
            .inset_0()
            .size_full()
            .bg(rgb(bottom))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .w_full()
                    .h(px(475.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgb(top), 0.),
                        linear_color_stop(rgb(bottom), 1.),
                    )),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let header = Bounds::new(bounds.origin, size(bounds.size.width, px(250.)));
                        let _ = window.paint_image(
                            bounds,
                            header,
                            Corners::default(),
                            curves,
                            0,
                            false,
                        );
                        let side = px(EDGE as f32 / window.scale_factor());
                        let mut y = bounds.top();
                        while y < bounds.bottom() {
                            let mut x = bounds.left();
                            while x < bounds.right() {
                                let tile = Bounds::new(point(x, y), size(side, side));
                                let _ = window.paint_image(
                                    bounds,
                                    tile,
                                    Corners::default(),
                                    GRAIN.clone(),
                                    0,
                                    false,
                                );
                                x += side;
                            }
                            y += side;
                        }
                    },
                )
                .size_full(),
            )
    }
}
