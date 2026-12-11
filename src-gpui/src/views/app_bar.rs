//! The flyout's top bar: brand, Left/Used metric toggle, Refresh (spinner
//! while a refresh is in flight), Settings, and the Detailed/Compact tabs.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::prefs::{Layout, Metric};

use crate::theme::Palette;
use crate::views::{icon_button, segmented, ICON_REFRESH, ICON_SETTINGS};

use super::flyout_window::FlyoutView;

fn refresh_button(p: &Palette, refreshing: bool, this: WeakEntity<FlyoutView>) -> Stateful<Div> {
    let hover = p.hover;
    let tint = p.text_secondary;
    let icon = if refreshing {
        svg()
            .data(ICON_REFRESH)
            .size(px(14.0))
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
            .size(px(14.0))
            .text_color(rgb(tint))
            .into_any_element()
    };
    div()
        .id("refresh")
        .flex_none()
        .size(px(26.0))
        .rounded(px(6.0))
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
        .h(px(22.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(px(11.0))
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
    let metric = segmented(p, "metric", &metric_options, move |index, _window, cx| {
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
    let settings = icon_button(p, "settings", ICON_SETTINGS, p.text_secondary).on_click(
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
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .child(img("icon.png").size(px(18.0)).rounded(px(4.0)))
                .child(
                    div()
                        .text_size(px(13.0))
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
                .p(px(2.0))
                .rounded(px(6.0))
                .bg(rgb(p.surface_muted))
                .gap(px(1.0))
                .child(detailed)
                .child(compact),
        )
        .into_any_element()
}
