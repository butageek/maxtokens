//! The flyout's top bar: brand, Left/Used metric toggle, Refresh (spinner
//! while a refresh is in flight), Settings, and the Detailed/Compact tabs.
//!
//! The bar is sized for the flyout's 312 px surface, so it carries its own
//! compact toggle and icon buttons; the shared [`crate::views::segmented`]
//! and [`crate::views::icon_button`] keep their roomier size for Settings.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::prefs::{Layout, Metric};

use crate::theme::Palette;
use crate::views::{ICON_REFRESH, ICON_SETTINGS};

use super::flyout_window::FlyoutView;

/// A 22 px, 5 px-radius icon button with a 13 px glyph.
fn compact_icon_button(
    p: &Palette,
    id: &'static str,
    icon: &'static [u8],
    tint: u32,
) -> Stateful<Div> {
    let hover = p.hover;
    div()
        .id(id)
        .flex_none()
        .size(px(22.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |this| this.bg(rgba(hover)))
        .child(svg().data(icon).size(px(13.0)).text_color(rgb(tint)))
}

fn refresh_button(p: &Palette, refreshing: bool, this: WeakEntity<FlyoutView>) -> Stateful<Div> {
    let hover = p.hover;
    let tint = p.text_secondary;
    let icon = if refreshing {
        svg()
            .data(ICON_REFRESH)
            .size(px(13.0))
            .text_color(rgb(tint))
            .with_animation(
                ("refresh-spinner", 0usize),
                Animation::new(Duration::from_millis(900)).repeat_synced(),
                |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
            )
            .into_any_element()
    } else {
        svg()
            .data(ICON_REFRESH)
            .size(px(13.0))
            .text_color(rgb(tint))
            .into_any_element()
    };
    div()
        .id("refresh")
        .flex_none()
        .size(px(22.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |this| this.bg(rgba(hover)))
        .child(icon)
        .on_click(move |_, _window, cx| {
            let _ = this.update(cx, |this, cx| this.refresh(cx));
        })
}

/// A two-option toggle at the flyout's scale: 18 px tall segments, 10.5 px
/// labels, a 5 px outer radius. Same behaviour as [`crate::views::segmented`].
fn compact_toggle(
    p: &Palette,
    id_prefix: &'static str,
    options: &[(&'static str, bool)],
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = Rc::new(on_select);
    let mut row = div()
        .flex_none()
        .flex()
        .items_center()
        .p(px(1.5))
        .rounded(px(5.0))
        .bg(rgb(p.surface_muted))
        .gap(px(1.0));
    for (index, (label, active)) in options.iter().copied().enumerate() {
        let on_select = Rc::clone(&on_select);
        let active_bg = p.surface;
        let hover = p.hover;
        let ink = if active {
            p.text_primary
        } else {
            p.text_secondary
        };
        row = row.child(
            div()
                .id((id_prefix, index))
                .h(px(18.0))
                .px(px(6.0))
                .rounded(px(3.5))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(10.5))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(rgb(ink))
                .when(active, move |this| {
                    this.bg(rgb(active_bg))
                        .border_1()
                        .border_color(rgba(p.stroke))
                })
                .when(!active, move |this| this.hover(move |s| s.bg(rgba(hover))))
                .child(label)
                .on_click(move |_, window, cx| on_select(index, window, cx)),
        );
    }
    row
}

fn layout_tab(
    p: &Palette,
    index: usize,
    label: &'static str,
    active: bool,
    this: WeakEntity<FlyoutView>,
) -> Stateful<Div> {
    let (ink, hover) = if active {
        (p.text_primary, p.hover)
    } else {
        (p.text_secondary, p.hover)
    };
    let ground = if active { p.surface } else { p.surface_muted };
    let stroke = p.stroke;
    div()
        .id(("layout-tab", index))
        .flex_1()
        .h(px(19.0))
        .rounded(px(3.5))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(10.5))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(ink))
        .bg(rgb(ground))
        .when(active, move |s| s.border_1().border_color(rgba(stroke)))
        .when(!active, move |s| s.hover(move |s| s.bg(rgba(hover))))
        .child(label)
        .on_click(move |_, _window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.set_layout(
                    if index == 0 {
                        Layout::Detailed
                    } else {
                        Layout::Compact
                    },
                    cx,
                )
            });
        })
}

pub fn render(view: &FlyoutView, p: &Palette, this: WeakEntity<FlyoutView>) -> AnyElement {
    let prefs = view.state.prefs();
    let metric_options = [
        ("Left", prefs.metric == Metric::Left),
        ("Used", prefs.metric == Metric::Used),
    ];
    let metric_this = this.clone();
    let metric = compact_toggle(p, "metric", &metric_options, move |index, _window, cx| {
        let _ = metric_this.update(cx, |this, cx| {
            this.set_metric(
                if index == 0 {
                    Metric::Left
                } else {
                    Metric::Used
                },
                cx,
            )
        });
    });

    let settings_this = this.clone();
    let settings = compact_icon_button(p, "settings", ICON_SETTINGS, p.text_secondary).on_click(
        move |_, _window, cx| {
            let _ = settings_this.update(cx, |this, cx| this.open_settings(cx));
        },
    );

    let detailed = layout_tab(
        p,
        0,
        "Detailed",
        prefs.layout == Layout::Detailed,
        this.clone(),
    );
    let compact = layout_tab(
        p,
        1,
        "Compact",
        prefs.layout == Layout::Compact,
        this.clone(),
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(img("icon.png").size(px(16.0)).rounded(px(4.0)))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.text_primary))
                        .child("MaxTokens"),
                )
                .child(div().flex_1())
                .child(metric)
                .child(refresh_button(p, view.is_refreshing(), this.clone()))
                .child(settings),
        )
        .child(
            div()
                .flex()
                .w_full()
                .p(px(1.5))
                .rounded(px(5.0))
                .bg(rgb(p.surface_muted))
                .gap(px(1.0))
                .child(detailed)
                .child(compact),
        )
        .into_any_element()
}
