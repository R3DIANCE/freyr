//! A scroll area with a visible scrollbar. GPUI scrolls with the wheel and
//! touchpad but draws no bar, so long panels gave no hint there was more below.
//!
//! The thumb shows only when the content overflows, sizes itself to the visible
//! share, can be dragged, and a click on the track jumps a page.

use std::{cell::Cell, rc::Rc};

use gpui::{
    canvas, div, point, prelude::*, px, rgb, AnyElement, ElementId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, ScrollHandle,
};

use crate::theme;

const WIDTH: f32 = 10.;
const MIN_THUMB: f32 = 24.;

/// Scroll position and drag state for one scroll area. Cheap to clone.
#[derive(Clone, Default)]
pub struct ScrollState {
    pub handle: ScrollHandle,
    /// While dragging: the pointer's offset from the thumb's top.
    drag: Rc<Cell<Option<f32>>>,
    /// The overflow the bar was last drawn for, to redraw once layout changes it.
    drawn_for: Rc<Cell<f32>>,
}

impl ScrollState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scroll_to_top(&self) {
        self.handle.set_offset(point(px(0.), px(0.)));
    }
}

/// Thumb position and size along a track, all in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub top: f32,
    pub height: f32,
}

/// Where the thumb goes for a viewport `view` tall showing content that
/// overflows by `overflow`, scrolled down by `scrolled`. None when it all fits.
pub fn thumb(view: f32, overflow: f32, scrolled: f32) -> Option<Thumb> {
    if view <= 0. || overflow < 1. {
        return None;
    }
    let height = (view * view / (view + overflow)).clamp(MIN_THUMB.min(view), view);
    let travel = view - height;
    let top = (scrolled / overflow).clamp(0., 1.) * travel;
    Some(Thumb { top, height })
}

/// The scroll offset that puts the thumb's top at `thumb_top`.
pub fn offset_for(view: f32, overflow: f32, thumb_top: f32) -> f32 {
    let Some(t) = thumb(view, overflow, 0.) else { return 0. };
    let travel = view - t.height;
    if travel <= 0. {
        return 0.;
    }
    (thumb_top / travel).clamp(0., 1.) * overflow
}

fn y(p: Pixels) -> f32 {
    f32::from(p)
}

/// Wraps `content` in a vertically scrolling area with a scrollbar on the right.
/// The caller sizes the returned element (it fills its parent's height).
pub fn scroll_area(id: impl Into<ElementId>, state: &ScrollState, content: impl IntoElement) -> AnyElement {
    let handle = state.handle.clone();
    let view = y(handle.bounds().size.height);
    let overflow = y(handle.max_offset().y).max(0.);
    let scrolled = -y(handle.offset().y);
    let bar = thumb(view, overflow, scrolled);
    state.drawn_for.set(overflow);
    let id = id.into();

    let mut root = div()
        .relative()
        .size_full()
        .min_h(px(0.))
        .child(div().id(id).size_full().overflow_y_scroll().track_scroll(&handle).child(content))
        // After layout: if the overflow changed (new tab, window resized, text
        // loaded), draw again so the bar matches what's on screen.
        .child({
            let (handle, drawn_for) = (handle.clone(), state.drawn_for.clone());
            canvas(
                move |_, window, _| {
                    let now = y(handle.max_offset().y).max(0.);
                    if (now - drawn_for.get()).abs() > 0.5 {
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });

    if let Some(t) = bar {
        let dragging = state.drag.get().is_some();
        let (down_handle, down_drag) = (handle.clone(), state.drag.clone());
        root = root.child(
            div()
                .id("scrollbar-track")
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(WIDTH))
                .group("scrollbar")
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let top = y(down_handle.bounds().origin.y);
                    let at = y(e.position.y) - top;
                    let scrolled = -y(down_handle.offset().y);
                    let overflow = y(down_handle.max_offset().y).max(0.);
                    let view = y(down_handle.bounds().size.height);
                    let Some(t) = thumb(view, overflow, scrolled) else { return };
                    if at >= t.top && at <= t.top + t.height {
                        down_drag.set(Some(at - t.top));
                    } else {
                        // A click on the track pages toward it.
                        let page = if at < t.top { -view } else { view };
                        let next = (scrolled + page * 0.9).clamp(0., overflow);
                        down_handle.set_offset(point(px(0.), px(-next)));
                    }
                    window.refresh();
                })
                .child(
                    div()
                        .absolute()
                        .right(px(2.))
                        .top(px(t.top))
                        .h(px(t.height))
                        .w(px(6.))
                        .rounded_full()
                        .bg(rgb(if dragging { theme::icon_muted() } else { theme::border_strong() }))
                        .group_hover("scrollbar", |s| s.bg(rgb(theme::icon_muted()))),
                ),
        );
    }
    // Keep a drag going when the pointer leaves the narrow track.
    let (move_handle, move_drag) = (handle.clone(), state.drag.clone());
    let (up_drag, up_out_drag) = (state.drag.clone(), state.drag.clone());
    root.on_mouse_move(move |e: &MouseMoveEvent, window, _| {
        let Some(grab) = move_drag.get() else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            move_drag.set(None);
            window.refresh();
            return;
        }
        let view = y(move_handle.bounds().size.height);
        let overflow = y(move_handle.max_offset().y).max(0.);
        let at = y(e.position.y) - y(move_handle.bounds().origin.y);
        move_handle.set_offset(point(px(0.), px(-offset_for(view, overflow, at - grab))));
        window.refresh();
    })
    .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, window, _| {
        if up_drag.take().is_some() {
            window.refresh();
        }
    })
    .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, window, _| {
        if up_out_drag.take().is_some() {
            window.refresh();
        }
    })
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_bar_when_everything_fits() {
        assert_eq!(thumb(400., 0., 0.), None);
        assert_eq!(thumb(400., 0.4, 0.), None);
        assert_eq!(thumb(0., 100., 0.), None);
    }

    #[test]
    fn thumb_shows_the_visible_share() {
        // Content twice the viewport: half-height thumb that travels the other half.
        let t = thumb(400., 400., 0.).unwrap();
        assert_eq!(t, Thumb { top: 0., height: 200. });
        assert_eq!(thumb(400., 400., 400.).unwrap().top, 200.);
        assert_eq!(thumb(400., 400., 200.).unwrap().top, 100.);
        // Out-of-range offsets (overscroll) stay on the track.
        assert_eq!(thumb(400., 400., 9999.).unwrap().top, 200.);
        assert_eq!(thumb(400., 400., -50.).unwrap().top, 0.);
    }

    #[test]
    fn long_content_keeps_a_grabbable_thumb() {
        let t = thumb(300., 100_000., 0.).unwrap();
        assert_eq!(t.height, MIN_THUMB);
    }

    #[test]
    fn dragging_maps_back_to_an_offset() {
        assert_eq!(offset_for(400., 400., 0.), 0.);
        assert_eq!(offset_for(400., 400., 100.), 200.);
        assert_eq!(offset_for(400., 400., 200.), 400.);
        assert_eq!(offset_for(400., 400., 900.), 400.);
        assert_eq!(offset_for(400., 0., 50.), 0.);
        for scrolled in [0., 37., 123., 400.] {
            let t = thumb(400., 400., scrolled).unwrap();
            assert!((offset_for(400., 400., t.top) - scrolled).abs() < 0.01);
        }
    }
}
