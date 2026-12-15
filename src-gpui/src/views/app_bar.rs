//! The flyout's top bar: brand, Left/Used metric toggle, Refresh (spinner
//! while a refresh is in flight), Settings, and the Detailed/Compact tabs.
//!
//! The controls use the shared kit-based [`crate::views::segmented`],
//! [`crate::views::icon_button`] and [`crate::views::square_button`] helpers at
//! the compact scale.

use std::time::Duration;

use gpui_kit::component::button::Button;
use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::prefs::{Layout, Metric};

use crate::theme::Palette;
use crate::views::{
    icon_button, segmented, square_button, SegmentStyle, ICON_REFRESH, ICON_SETTINGS,
};

use super::flyout_window::FlyoutView;

fn refresh_button(p: &Palette, refreshing: bool, this: WeakEntity<FlyoutView>) -> Button {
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
    square_button("refresh", "Refresh", 22.0, 5.0, icon).on_click(move |_, _window, cx| {
        let _ = this.update(cx, |this, cx| this.refresh(cx));
    })
}

pub fn render(view: &FlyoutView, p: &Palette, this: WeakEntity<FlyoutView>) -> AnyElement {
    let prefs = view.state.prefs();
    let metric_options = [
        ("Left", prefs.metric == Metric::Left),
        ("Used", prefs.metric == Metric::Used),
    ];
    let metric_this = this.clone();
    let metric = segmented(
        p,
        "metric",
        &metric_options,
        SegmentStyle::COMPACT,
        move |index, _window, cx| {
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
        },
    );

    let settings_this = this.clone();
    let settings = icon_button(
        "settings",
        "Settings",
        ICON_SETTINGS,
        p.text_secondary,
        22.0,
    )
    .on_click(move |_, _window, cx| {
        let _ = settings_this.update(cx, |this, cx| this.open_settings(cx));
    });

    let layout = segmented(
        p,
        "layout-tab",
        &[
            ("Detailed", prefs.layout == Layout::Detailed),
            ("Compact", prefs.layout == Layout::Compact),
        ],
        SegmentStyle::COMPACT_STRETCH,
        {
            let this = this.clone();
            move |index, _window, cx| {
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
            }
        },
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
        .child(layout)
        .into_any_element()
}
