//! A search field that edits like every other text field on the Mac.
use super::theme::Theme;
use crate::DismissOverlay;
use gpui::{prelude::*, *};
use std::{ops::Range, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

/// More than anyone searches for, and little enough to draw on one line.
const MOST: usize = 128;
const CARET: Pixels = px(1.5);
const HEIGHT: Pixels = px(20.);
const BLINK: Duration = Duration::from_millis(530);

/// How far a key moves the caret, or how much it deletes.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = field, no_json)]
struct Move {
    step: Step,
    select: bool,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = field, no_json)]
struct Erase(Step);

actions!(field, [SelectAll, Copy, Cut, Paste]);

pub(crate) fn bind_keys(cx: &mut App) {
    const FIELD: Option<&str> = Some("Field");
    let moves = [
        ("left", "shift-left", Step::Left),
        ("right", "shift-right", Step::Right),
        ("alt-left", "shift-alt-left", Step::WordLeft),
        ("alt-right", "shift-alt-right", Step::WordRight),
        ("cmd-left", "shift-cmd-left", Step::Start),
        ("cmd-right", "shift-cmd-right", Step::End),
        ("up", "shift-up", Step::Start),
        ("down", "shift-down", Step::End),
        ("home", "shift-home", Step::Start),
        ("end", "shift-end", Step::End),
        ("ctrl-a", "shift-ctrl-a", Step::Start),
        ("ctrl-e", "shift-ctrl-e", Step::End),
    ];
    let erases = [
        ("backspace", Step::Left),
        ("shift-backspace", Step::Left),
        ("delete", Step::Right),
        ("alt-backspace", Step::WordLeft),
        ("alt-delete", Step::WordRight),
        ("cmd-backspace", Step::Start),
        ("cmd-delete", Step::End),
        ("ctrl-k", Step::End),
    ];
    cx.bind_keys(moves.into_iter().flat_map(|(keys, shifted, step)| {
        let go = |select| Move { step, select };
        [
            KeyBinding::new(keys, go(false), FIELD),
            KeyBinding::new(shifted, go(true), FIELD),
        ]
    }));
    cx.bind_keys(erases.map(|(keys, step)| KeyBinding::new(keys, Erase(step), FIELD)));
    cx.bind_keys([
        KeyBinding::new("cmd-a", SelectAll, FIELD),
        KeyBinding::new("cmd-c", Copy, FIELD),
        KeyBinding::new("cmd-x", Cut, FIELD),
        KeyBinding::new("cmd-v", Paste, FIELD),
    ]);
}

/// The text with its selection. All offsets are bytes on character boundaries.
#[derive(Default)]
struct Line {
    text: String,
    selected: Range<usize>,
    /// The caret is at the start of the selection instead of its end.
    reversed: bool,
    /// Text an input method is still composing.
    marked: Option<Range<usize>>,
}

impl Line {
    fn caret(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn select(&mut self, range: Range<usize>) {
        self.selected = range;
        self.reversed = false;
    }

    /// Move the caret and keep the other end of the selection.
    fn extend(&mut self, to: usize) {
        let anchor = if self.reversed {
            self.selected.end
        } else {
            self.selected.start
        };
        self.reversed = to < anchor;
        self.selected = anchor.min(to)..anchor.max(to);
    }

    fn target(&self, step: Step) -> usize {
        let (text, at) = (&self.text, self.caret());
        let words = || {
            text.split_word_bound_indices()
                .filter(|(_, word)| word.contains(char::is_alphanumeric))
        };
        match step {
            Step::Left => text[..at]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i),
            Step::Right => text[at..]
                .graphemes(true)
                .next()
                .map_or(at, |g| at + g.len()),
            Step::WordLeft => words()
                .map(|(i, _)| i)
                .take_while(|&i| i < at)
                .last()
                .unwrap_or(0),
            Step::WordRight => words()
                .map(|(i, word)| i + word.len())
                .find(|&end| end > at)
                .unwrap_or(text.len()),
            Step::Start => 0,
            Step::End => text.len(),
        }
    }

    fn step(&mut self, step: Step, select: bool) {
        let to = match step {
            // The arrows leave a selection at the side they point to.
            Step::Left if !select && !self.selected.is_empty() => self.selected.start,
            Step::Right if !select && !self.selected.is_empty() => self.selected.end,
            _ => self.target(step),
        };
        if select {
            self.extend(to);
        } else {
            self.select(to..to);
        }
    }

    fn erase(&mut self, step: Step) {
        if self.selected.is_empty() {
            self.extend(self.target(step));
        }
        self.insert(None, "");
    }

    /// Replace the range, the composed text or the selection. The new text's range.
    fn insert(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let range = range
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selected.clone());
        let room = MOST
            .saturating_sub(self.text.chars().count() - self.text[range.clone()].chars().count());
        let new: String = new
            .chars()
            .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .take(room)
            .collect();
        self.text.replace_range(range.clone(), &new);
        let end = range.start + new.len();
        self.marked = None;
        self.select(end..end);
        range.start..end
    }

    fn word_at(&self, at: usize) -> Range<usize> {
        self.text
            .split_word_bound_indices()
            .map(|(i, word)| i..i + word.len())
            .find(|word| at < word.end)
            .unwrap_or_else(|| self.target(Step::WordLeft)..self.text.len())
    }

    /// macOS counts in UTF-16.
    fn utf16(&self, range: &Range<usize>) -> Range<usize> {
        let count = |at: usize| self.text[..at].encode_utf16().count();
        count(range.start)..count(range.end)
    }

    fn bytes(&self, range: &Range<usize>) -> Range<usize> {
        let find = |at: usize| {
            let mut units = 0;
            self.text
                .char_indices()
                .find(|(_, c)| {
                    let here = units;
                    units += c.len_utf16();
                    here >= at
                })
                .map_or(self.text.len(), |(i, _)| i)
        };
        let start = find(range.start);
        start..find(range.end).max(start)
    }
}

pub(super) struct Field {
    line: Line,
    focus: FocusHandle,
    /// Where the text was drawn last, to find the letter under the pointer.
    shaped: Option<ShapedLine>,
    bounds: Bounds<Pixels>,
    /// How much of a long text is hidden on the left.
    scroll: Pixels,
    dragging: bool,
    lit: bool,
    blink: Option<Task<()>>,
    _watch: [Subscription; 2],
}

impl Field {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        // Both also run when the window itself comes and goes.
        let watch = [
            cx.on_focus(&focus, window, |this, _, cx| this.wake(cx)),
            cx.on_blur(&focus, window, |this, _, cx| {
                this.blink = None;
                this.dragging = false;
                cx.notify();
            }),
        ];
        Self {
            line: Line::default(),
            focus,
            shaped: None,
            bounds: Bounds::default(),
            scroll: px(0.),
            dragging: false,
            lit: false,
            blink: None,
            _watch: watch,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.line.text
    }

    pub(super) fn focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub(super) fn clear(&mut self, cx: &mut Context<Self>) {
        self.line = Line::default();
        cx.notify();
    }

    /// Ready to type a new search over the old one.
    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.line.select(0..self.line.text.len());
        self.wake(cx);
    }

    /// Show the caret now and blink again from here.
    fn wake(&mut self, cx: &mut Context<Self>) {
        self.lit = true;
        self.blink = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let flip = this.update(cx, |this, cx| {
                    this.lit = !this.lit;
                    cx.notify();
                });
                if flip.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn moved(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        self.wake(cx);
    }

    fn edited(&mut self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        self.wake(cx);
    }

    fn index_at(&self, x: Pixels) -> usize {
        self.shaped
            .as_ref()
            .filter(|shaped| shaped.text.as_ref() == self.line.text)
            .map_or(0, |shaped| {
                shaped.closest_index_for_x(x - self.bounds.left() + self.scroll)
            })
    }

    fn press(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.dragging = true;
        let at = self.index_at(e.position.x);
        match e.click_count {
            1 if e.modifiers.shift => self.line.extend(at),
            1 => self.line.select(at..at),
            2 => self.line.select(self.line.word_at(at)),
            _ => self.line.select(0..self.line.text.len()),
        }
        self.moved(window, cx);
    }

    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let text = &self.line.text[self.line.selected.clone()];
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        true
    }

    /// The first Escape empties the field, the next one leaves it.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.line.text.is_empty() {
            window.blur(cx);
        } else {
            self.line = Line::default();
            self.edited(window, cx);
        }
    }

    /// Lay the text out and keep the caret in sight.
    fn shape(
        &mut self,
        hint: &'static str,
        t: Theme,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> ShapedLine {
        let style = window.text_style();
        let empty = self.line.text.is_empty();
        let text: SharedString = if empty {
            hint.into()
        } else {
            self.line.text.clone().into()
        };
        let color = rgb(if empty { t.muted } else { t.ink }).into();
        let marked = self.line.marked.clone().unwrap_or(0..0);
        let runs: Vec<_> = [
            (marked.start, false),
            (marked.len(), true),
            (text.len() - marked.end, false),
        ]
        .into_iter()
        .filter(|(len, _)| *len > 0)
        .map(|(len, marked)| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: marked.then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: None,
        })
        .collect();
        let size = style.font_size.to_pixels(window.rem_size());
        let shaped = window.text_system().shape_line(text, size, &runs, None);
        let room = bounds.size.width - CARET;
        let (caret, width) = if empty {
            (px(0.), px(0.))
        } else {
            (shaped.x_for_index(self.line.caret()), shaped.width)
        };
        self.scroll = self
            .scroll
            .min(caret)
            .max(caret - room)
            .min(width - room)
            .max(px(0.));
        self.bounds = bounds;
        self.shaped = Some(shaped.clone());
        shaped
    }
}

/// The whole pill: icon, text and clear button. `hint` is also its spoken name.
pub(super) fn search(
    field: &Entity<Field>,
    hint: &'static str,
    icons: [impl IntoElement; 2],
    t: Theme,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let this = field.read(cx);
    let focused = this.focused(window);
    let empty = this.line.text.is_empty();
    let [glass, cross] = icons;
    let (shaping, painting) = (field.clone(), field.clone());
    let text = canvas(
        move |bounds, window, cx| shaping.update(cx, |this, _| this.shape(hint, t, bounds, window)),
        move |bounds, shaped, window, cx| {
            let this = painting.read(cx);
            let focus = this.focus.clone();
            let left = bounds.left() - this.scroll;
            let selected = this.line.selected.clone();
            let block = |from: Pixels, to: Pixels| {
                Bounds::from_corners(
                    point(left + from, bounds.top()),
                    point(left + to, bounds.bottom()),
                )
            };
            let active = focus.is_focused(window) && window.is_window_active();
            if !selected.is_empty() {
                let shade = if active { t.accent() } else { t.muted };
                window.paint_quad(fill(
                    block(
                        shaped.x_for_index(selected.start),
                        shaped.x_for_index(selected.end),
                    ),
                    rgb(shade).alpha(0.3),
                ));
            } else if active && this.lit {
                let x = if this.line.text.is_empty() {
                    px(0.)
                } else {
                    shaped.x_for_index(selected.end)
                };
                window.paint_quad(fill(block(x, x + CARET), rgb(t.ink)));
            }
            window.handle_input(
                &focus,
                ElementInputHandler::new(bounds, painting.clone()),
                cx,
            );
            let _ = shaped.paint(
                point(left, bounds.top()),
                HEIGHT,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            // A drag goes on outside the field.
            let field = painting.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() && field.read(cx).dragging {
                    field.update(cx, |this, cx| {
                        this.line.extend(this.index_at(e.position.x));
                        this.moved(window, cx);
                    });
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase.capture() && painting.read(cx).dragging {
                    painting.update(cx, |this, _| this.dragging = false);
                }
            });
        },
    )
    .w_full()
    .h(HEIGHT);
    div()
        .flex()
        .items_center()
        .id("search")
        .key_context("Field")
        .track_focus(&this.focus)
        .role(Role::SearchInput)
        .aria_label(hint)
        .aria_value(this.line.text.clone())
        .cursor_text()
        .rounded_full()
        .pl_3()
        .pr(px(9.))
        .h(px(38.))
        .gap_2()
        .border_1()
        .border_color(rgb(t.ink).alpha(if focused { 0.3 } else { 0. }))
        .bg(rgb(t.ink).alpha(0.055))
        .text_size(px(14.))
        .on_mouse_down(MouseButton::Left, window.listener_for(field, Field::press))
        .on_action(window.listener_for(field, |this, e: &Move, window, cx| {
            this.line.step(e.step, e.select);
            this.moved(window, cx);
        }))
        .on_action(window.listener_for(field, |this, e: &Erase, window, cx| {
            this.line.erase(e.0);
            this.edited(window, cx);
        }))
        .on_action(
            window.listener_for(field, |this, _: &SelectAll, window, cx| {
                this.line.select(0..this.line.text.len());
                this.moved(window, cx);
            }),
        )
        .on_action(window.listener_for(field, |this, _: &Copy, _, cx| {
            this.copy(cx);
        }))
        .on_action(window.listener_for(field, |this, _: &Cut, window, cx| {
            if this.copy(cx) {
                this.line.insert(None, "");
                this.edited(window, cx);
            }
        }))
        .on_action(window.listener_for(field, |this, _: &Paste, window, cx| {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                this.line.insert(None, &text);
                this.edited(window, cx);
            }
        }))
        .on_action(
            window.listener_for(field, |this, _: &DismissOverlay, window, cx| {
                this.escape(window, cx)
            }),
        )
        .child(glass)
        .child(div().flex_1().min_w_0().overflow_hidden().child(text))
        .when(!empty, |pill| {
            pill.child(
                div()
                    .child(cross)
                    .id("clear-search")
                    .role(Role::Button)
                    .aria_label("Clear search")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .size(px(20.))
                    .rounded_full()
                    .cursor_pointer()
                    .bg(rgb(t.ink).alpha(0.08))
                    .hover(|s| s.bg(rgb(t.ink).alpha(0.16)))
                    .on_click(window.listener_for(field, |this, _, window, cx| {
                        this.line = Line::default();
                        this.edited(window, cx);
                    })),
            )
        })
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.line.bytes(&range);
        *actual = Some(self.line.utf16(&range));
        Some(self.line.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.line.utf16(&self.line.selected),
            reversed: self.line.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.select(self.line.bytes(&range));
        self.moved(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.line.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.line.marked.as_ref().map(|r| self.line.utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.line.marked = None;
        self.edited(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.line.bytes(&r));
        self.line.insert(range, text);
        self.edited(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.line.bytes(&r));
        let new = self.line.insert(range, text);
        if let Some(selected) = selected {
            // Counted from the start of the composed text.
            let from = self.line.utf16(&new);
            let within = |at: usize| (from.start + at).min(from.end);
            let selected = self
                .line
                .bytes(&(within(selected.start)..within(selected.end)));
            self.line.select(selected);
        }
        self.line.marked = (!new.is_empty()).then_some(new);
        self.edited(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let shaped = self.shaped.as_ref()?;
        let range = self.line.bytes(&range);
        let x = |at| bounds.left() - self.scroll + shaped.x_for_index(at);
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.index_at(point.x);
        Some(self.line.utf16(&(at..at)).start)
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, MOST, Step};

    /// `|` marks the caret and `[` the other end of a selection.
    fn line(shown: &str) -> Line {
        let text = shown.replace(['|', '['], "");
        let caret = shown.replace('[', "").find('|').unwrap();
        let mut line = Line {
            text,
            ..Line::default()
        };
        let anchor = shown.replace('|', "").find('[').unwrap_or(caret);
        line.select(anchor..anchor);
        line.extend(caret);
        line
    }
    fn shown(line: &Line) -> String {
        let mut text = line.text.clone();
        let (caret, anchor) = if line.reversed {
            (line.selected.start, line.selected.end)
        } else {
            (line.selected.end, line.selected.start)
        };
        if anchor == caret {
            text.insert(caret, '|');
        } else if anchor < caret {
            text.insert(caret, '|');
            text.insert(anchor, '[');
        } else {
            text.insert(anchor, '[');
            text.insert(caret, '|');
        }
        text
    }

    #[test]
    fn keys_move_the_caret() {
        for (from, step, select, to) in [
            ("caf\u{e9}|", Step::Left, false, "caf|\u{e9}"),
            (
                "a\u{1f468}\u{200d}\u{1f469}|b",
                Step::Left,
                false,
                "a|\u{1f468}\u{200d}\u{1f469}b",
            ),
            ("|e\u{301}x", Step::Right, false, "e\u{301}|x"),
            ("|abc", Step::Left, false, "|abc"),
            ("abc|", Step::Right, false, "abc|"),
            ("corner cafe|", Step::WordLeft, false, "corner |cafe"),
            ("corner |cafe", Step::WordLeft, false, "|corner cafe"),
            ("|corner cafe", Step::WordRight, false, "corner| cafe"),
            ("corner| cafe", Step::WordRight, false, "corner cafe|"),
            ("corner|", Step::Start, false, "|corner"),
            ("corner|", Step::Left, true, "corne|r["),
            ("corn|er", Step::Start, true, "|corn[er"),
            ("a[bc|d", Step::Left, false, "a|bcd"),
            ("a|bc[d", Step::Right, false, "abc|d"),
            ("a|bc[d", Step::Right, true, "ab|c[d"),
            ("a|b[cd", Step::End, true, "ab[cd|"),
        ] {
            let mut line = line(from);
            line.step(step, select);
            assert_eq!(shown(&line), to, "from {from}");
        }
    }

    #[test]
    fn keys_erase_text() {
        for (from, step, to) in [
            ("cafe|", Step::Left, "caf|"),
            ("|cafe", Step::Left, "|cafe"),
            ("|cafe", Step::Right, "|afe"),
            ("corner cafe|", Step::WordLeft, "corner |"),
            ("corner| cafe", Step::Start, "| cafe"),
            ("corner| cafe", Step::End, "corner|"),
            ("co[rn|er", Step::WordLeft, "co|er"),
        ] {
            let mut line = line(from);
            line.erase(step);
            assert_eq!(shown(&line), to, "from {from}");
        }
    }

    #[test]
    fn typing_and_pasting_replace_the_selection() {
        let mut line = line("a|bc[d");
        line.insert(None, "x\ny\u{7}");
        assert_eq!(shown(&line), "ax y|d");
        line.insert(None, &"z".repeat(MOST * 2));
        assert_eq!(line.text.chars().count(), MOST);
        assert!(line.text.ends_with('d'));
    }

    #[test]
    fn composed_text_is_replaced_by_the_next_one() {
        let mut line = line("a|");
        let first = line.insert(None, "\u{b4}");
        line.marked = Some(first);
        line.insert(None, "\u{e9}");
        assert_eq!(shown(&line), "a\u{e9}|");
        assert!(line.marked.is_none());
    }

    #[test]
    fn a_double_click_takes_the_word() {
        let line = line("corner cafe|");
        assert_eq!(line.word_at(2), 0..6);
        assert_eq!(line.word_at(6), 6..7);
        assert_eq!(line.word_at(11), 7..11);
        assert_eq!(Line::default().word_at(0), 0..0);
    }

    #[test]
    fn macos_ranges_count_in_utf16() {
        let line = line("\u{1f600}\u{e9}b|");
        assert_eq!(line.utf16(&(4..7)), 2..4);
        assert_eq!(line.bytes(&(2..4)), 4..7);
        // The middle of a pair and past the end stay on a letter.
        assert_eq!(line.bytes(&(1..99)), 4..7);
        #[allow(clippy::reversed_empty_ranges)]
        let backwards = line.bytes(&(4..2));
        assert_eq!(backwards, 7..7);
    }
}
