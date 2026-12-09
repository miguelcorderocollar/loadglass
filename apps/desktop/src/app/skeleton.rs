//! Loading states at their final size: while the first scan runs, the list
//! shows placeholder rows built like real rows (same padding and line
//! heights, so nothing jumps when the data arrives), pulsing slowly. A
//! rescan keeps the current data on screen instead.

use super::widgets::{shimmer, skeleton_bar};
use super::{InventoryApp, r};
use crate::theme::Theme;
use gpui::{
    Animation, AnimationExt, AnyElement, IntoElement, div, ease_in_out, prelude::*, relative,
};
use std::time::Duration;

/// Placeholder rows in the first-scan list.
const ROWS: usize = 8;

/// A line as tall as text at `size`, with a bar of `width` inside it.
fn line(th: &Theme, size: f32, width: f32) -> AnyElement {
    div()
        .relative()
        .w_full()
        .text_size(r(size))
        .child("\u{a0}")
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .child(skeleton_bar(th, relative(width), size * 0.7)),
        )
        .into_any_element()
}

/// A thin bar with a segment sliding along it, for progress of unknown
/// length.
pub fn indeterminate_bar(th: &Theme, width: f32) -> AnyElement {
    let segment = width * 0.3;
    let accent = th.accent;
    div()
        .w(r(width))
        .h(r(3.))
        .flex_none()
        .relative()
        .overflow_hidden()
        .rounded(th.round(2.))
        .bg(th.fg(0.1))
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(r(segment))
                .rounded(th.round(2.))
                .bg(accent)
                .with_animation(
                    "indeterminate",
                    Animation::new(Duration::from_millis(1300))
                        .repeat()
                        .with_easing(ease_in_out),
                    move |el, delta| el.left(r((width + segment) * delta - segment)),
                ),
        )
        .into_any_element()
}

impl InventoryApp {
    pub(super) fn list_skeleton(&self) -> AnyElement {
        let th = self.theme;
        let widths = [0.42, 0.3, 0.55, 0.36, 0.48, 0.26, 0.5, 0.38];
        let mut col = div().w_full().flex().flex_col();
        for i in 0..ROWS {
            let w = widths[i % widths.len()];
            col = col.child(
                div().w_full().pb(r(2.)).child(
                    div()
                        .flex()
                        .gap(r(10.))
                        .w_full()
                        .px(th.space(12.))
                        .py(th.space(7.))
                        .border_l_2()
                        .border_color(gpui::transparent_black())
                        .child(
                            div()
                                .pt(r(1.))
                                .text_size(r(11.))
                                .text_color(th.fg(0.2))
                                .child("○"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(r(2.))
                                .child(
                                    div()
                                        .flex()
                                        .gap(r(10.))
                                        .items_center()
                                        .child(div().flex_1().child(line(&th, 13.5, w)))
                                        .child(div().flex().gap(r(6.)).children((0..3).map(
                                            |_| {
                                                skeleton_bar(&th, r(16.).into(), 16.)
                                                    .rounded_full()
                                                    .into_any_element()
                                            },
                                        ))),
                                )
                                .child(line(&th, 12., (w + 0.35).min(0.95))),
                        ),
                ),
            );
        }
        shimmer("list-skeleton", col)
    }
}
