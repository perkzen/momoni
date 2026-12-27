//! The system's own switch in a page that GPUI draws.
//!
//! AppKit draws it below the page, which leaves a clear rectangle for it. So the
//! card around its round ends is drawn here too, and it fades in by itself.
use super::{backdrop, theme::Theme};
use gpui::{prelude::*, *};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAnimatablePropertyContainer, NSBitmapImageRep, NSColor, NSColorSpace,
    NSControlStateValue, NSControlStateValueOff, NSControlStateValueOn, NSDeviceRGBColorSpace,
    NSImage, NSImageScaling, NSImageView, NSSwitch,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSSize};
use std::{ptr::NonNull, rc::Rc};

/// The shadow of the knob reaches past the switch.
const ROOM: f32 = 12.;

type Run = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Box<dyn Fn()>]
    struct Target;

    impl Target {
        #[unsafe(method(flip:))]
        fn flip(&self, _: &AnyObject) {
            (self.ivars())();
        }
    }
);

impl Target {
    fn new(run: Box<dyn Fn()>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(run);
        // SAFETY: this is how an NSObject starts.
        unsafe { msg_send![super(this), init] }
    }
}

/// Green like on an iPhone. Apple does not document this setter, so it may be gone
/// one day. Then a switch has the color that the owner chose for the whole Mac.
fn paint_green(switch: &NSSwitch) {
    if switch.respondsToSelector(sel!(setTrackColor:)) {
        // SAFETY: the switch has it, and it takes a color.
        unsafe {
            let _: () = msg_send![switch, setTrackColor: &*NSColor::systemGreenColor()];
        }
    }
}

/// One pixel for each point, red first.
fn picture(pixels: &[u8], width: usize) -> Option<Retained<NSImage>> {
    let (wide, high) = (width as isize, (pixels.len() / 4 / width) as isize);
    // SAFETY: without planes it makes room for the pixels itself.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            wide,
            high,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            4 * wide,
            32,
        )
    }?;
    // SAFETY: that room is as large as the rows and columns asked for.
    unsafe { bitmap.bitmapData().copy_from(pixels.as_ptr(), pixels.len()) };
    let bitmap = bitmap.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let size = NSSize::new(wide as f64, high as f64);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    image.addRepresentation(&bitmap);
    Some(image)
}

fn state(on: bool) -> NSControlStateValue {
    if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}

/// The parts that AppKit draws, kept while the switch is on the page.
struct Native {
    switch: Retained<NSSwitch>,
    ground: Retained<NSImageView>,
    /// The pixels of the card in `ground`.
    card: Vec<u8>,
    /// A switch does not keep its target.
    _target: Retained<Target>,
    view: Option<NativeView>,
    size: Size<Pixels>,
    run: Option<Run>,
}

impl Native {
    fn new(on: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mtm = MainThreadMarker::new().expect("a window is drawn on the main thread");
        let (this, page) = (cx.weak_entity(), window.to_async(cx));
        // AppKit is still handling the click, so answer it right after.
        let click = move || {
            let this = this.clone();
            page.spawn(async move |cx| {
                let _ = cx.update(|window, cx| {
                    let run = this.read_with(cx, |this, _| this.run.clone());
                    if let Ok(Some(run)) = run {
                        run(&ClickEvent::Mouse(Default::default()), window, cx);
                    }
                    // Goes back by itself when the setting stayed as it was.
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
            })
            .detach();
        };
        let target = Target::new(Box::new(click), mtm);
        let switch = NSSwitch::new(mtm);
        let NSSize { width, height } = switch.intrinsicContentSize();
        switch.setFrameSize(NSSize::new(width, height));
        switch.setFrameOrigin(NSPoint::new(ROOM.into(), ROOM.into()));
        // The page already tells VoiceOver about it, in the right place.
        switch.setAccessibilityElement(false);
        // SAFETY: the target has this method and lives as long as the switch.
        unsafe {
            switch.setTarget(Some(&target));
            switch.setAction(Some(sel!(flip:)));
        }
        paint_green(&switch);
        switch.setState(state(on));
        let ground = NSImageView::new(mtm);
        ground.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        ground.setAccessibilityElement(false);
        ground.addSubview(&switch);
        // SAFETY: it is an NSView in no other window.
        let view = unsafe { NativeView::new(NonNull::from(&*ground).cast(), window, cx) };
        Self {
            switch,
            ground,
            _target: target,
            view: view.ok(),
            size: size(px(width as f32), px(height as f32)),
            card: vec![],
            run: None,
        }
    }

    fn show(&self, on: bool, shown: f32, animate: bool) {
        self.switch.setAlphaValue(shown.into());
        let state = state(on);
        if self.switch.state() == state {
            return;
        }
        if animate {
            self.switch.animator().setState(state);
        } else {
            self.switch.setState(state);
        }
    }

    /// Continue the card below the switch.
    fn paint_ground(&mut self, card: Vec<u8>, width: usize, cx: &mut App) {
        if card == self.card {
            return;
        }
        self.ground.setImage(picture(&card, width).as_deref());
        if let (Some(view), [r, g, b, ..]) = (&self.view, &card[card.len() / 2..]) {
            let color = u32::from_be_bytes([0, *r, *g, *b]);
            view.set_background(rgb(color), cx);
        }
        self.card = card;
    }
}

#[derive(IntoElement)]
pub(super) struct Switch {
    t: Theme,
    id: &'static str,
    label: &'static str,
    on: bool,
    /// How much of it is there while its page or group fades in.
    shown: f32,
    animate: bool,
    run: Run,
}

impl Switch {
    pub(super) fn fade(mut self, shown: f32) -> Self {
        self.shown *= shown;
        self
    }
    pub(super) fn on_click(
        mut self,
        run: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.run = Rc::new(run);
        self
    }
}

impl crate::Dashboard {
    /// `on` has to stay what was asked for while a question about it is open, or the
    /// switch goes back and forth.
    pub(super) fn switch(
        &self,
        t: Theme,
        id: &'static str,
        label: &'static str,
        on: bool,
    ) -> Switch {
        Switch {
            t,
            id,
            label,
            on,
            shown: self.arrival.shown(),
            animate: self.moves(),
            run: Rc::new(|_, _, _| {}),
        }
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { t, shown, run, .. } = self;
        let native =
            window.use_keyed_state(self.id, cx, |window, cx| Native::new(self.on, window, cx));
        let (view, size) = native.update(cx, |native, _| {
            native.run = Some(run.clone());
            native.show(self.on, shown, self.animate);
            (native.view.clone(), native.size)
        });
        let ground = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let (card, width) = backdrop::card_at(bounds, t, shown, window, cx);
                native.update(cx, |native, cx| native.paint_ground(card, width, cx));
            },
        );
        div()
            .id(self.id)
            .role(Role::Switch)
            .aria_label(self.label)
            .aria_toggled(if self.on {
                Toggled::True
            } else {
                Toggled::False
            })
            .focusable()
            .tab_stop(true)
            .flex_shrink_0()
            .p(px(2.))
            .rounded_full()
            .border_1()
            .border_color(rgba(0))
            .focus_visible(|r| r.border_color(rgb(t.ink)))
            // The mouse reaches the system's switch instead.
            .on_click(move |event, window, cx| run(event, window, cx))
            .child(
                div().relative().w(size.width).h(size.height).child(
                    div()
                        .absolute()
                        .inset(px(-ROOM))
                        .child(ground.absolute().inset_0().size_full())
                        .children(view),
                ),
            )
    }
}
