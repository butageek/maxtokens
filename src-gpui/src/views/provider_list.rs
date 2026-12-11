//! The flyout's provider list: the detailed view (a hairline-separated section
//! per provider, every quota window with a pill bar, counters and an inline
//! hover detail) and the compact view (one tight summary row per provider with
//! a drill-in detail view).

use gpui_kit::prelude::*;
use gpui_kit::*;
use maxtokens_logic::format::{
    self, amount, countdown, dot_label, dot_status, is_limited, is_stale, tightest, tone,
    updated_phrase, window_percent, DotStatus,
};
use maxtokens_logic::prefs::{Layout, Metric};
use usage_core::model::{QuotaWindow, Usage};

use crate::theme::Palette;
use crate::views::{
    bar_color, message_bar, percent_text, provider_tile, quota_bar, status_dot, text, BarTone,
    ICON_BACK, ICON_CHEVRON_RIGHT,
};

use super::flyout_window::FlyoutView;

fn dot_color(p: &Palette, status: DotStatus) -> u32 {
    match status {
        DotStatus::Ok => p.success,
        DotStatus::Warn => p.caution,
        DotStatus::Error => p.danger,
        DotStatus::Waiting => p.dot_neutral,
    }
}

fn plan_badge(p: &Palette, plan: &str) -> Div {
    div()
        .flex_none()
        .h(px(16.0))
        .px(px(5.0))
        .rounded(px(4.0))
        .bg(rgba(p.brand_tint))
        .flex()
        .items_center()
        .text_size(px(9.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(p.primary))
        .child(plan.to_string())
}

fn header(p: &Palette, usage: &Usage, now: chrono::DateTime<chrono::Utc>) -> Div {
    let status = dot_status(usage, now);
    let freshness = updated_phrase(usage.fetched_at, now).or_else(|| {
        usage
            .error
            .as_ref()
            .map(|_| "last attempt failed".to_string())
    });
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(provider_tile(p, usage.provider, 24.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(p.text_primary))
                                .child(usage.name.clone()),
                        )
                        .when_some(usage.plan.clone(), |this, plan| {
                            this.child(plan_badge(p, &plan))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(status_dot(dot_color(p, status), 5.5))
                        .child(text(
                            {
                                let mut label = dot_label(status).to_string();
                                if let Some(fresh) = freshness {
                                    label.push_str(" · ");
                                    label.push_str(&fresh);
                                }
                                if is_stale(usage, now) {
                                    label.push_str(" · stale");
                                }
                                label
                            },
                            10.0,
                            p.text_tertiary,
                        )),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn window_row(
    view: &FlyoutView,
    p: &Palette,
    usage: &Usage,
    window: &QuotaWindow,
    index: usize,
    metric: Metric,
    now: chrono::DateTime<chrono::Utc>,
    this: WeakEntity<FlyoutView>,
) -> Stateful<Div> {
    let tone = tone(window);
    let color = bar_color(p, tone);
    let percent = window_percent(window, metric);
    let fraction = (percent / 100.0).clamp(0.0, 1.0);
    let hovered = view
        .hovered
        .as_ref()
        .is_some_and(|(provider, id)| provider == usage.provider.id() && id == &window.id);
    let reset = countdown(window.resets_at, now);
    let clock = format::clock(window.resets_at);
    let provider = usage.provider;
    let window_id = window.id.clone();
    let id = ElementId::named_usize(format!("window-{}-{}", provider.id(), window.id), index);
    let hover_this = this.clone();
    let hover_provider = provider;
    let hover_id = window_id.clone();

    let mut row = div()
        .id(id)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(3.5))
        .py(px(3.0))
        .on_hover(move |hovered, _window, cx| {
            let _ = hover_this.update(cx, |this, cx| {
                if *hovered {
                    this.set_hover(
                        Some((hover_provider.id().to_string(), hover_id.clone())),
                        cx,
                    );
                } else {
                    this.clear_hover_if(hover_provider.id(), &hover_id, cx);
                }
            });
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(12.0))
                        .text_color(rgb(p.text_primary))
                        .child(window.label.clone()),
                )
                .when(is_limited(window), |this| {
                    this.child(
                        div()
                            .flex_none()
                            .h(px(15.0))
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .bg(rgba(p.danger_bg))
                            .border_1()
                            .border_color(rgba(p.danger_border))
                            .text_size(px(9.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.danger_fg))
                            .child("LIMITED"),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(percent_text(percent)),
                ),
        )
        .child(quota_bar(p, fraction, color, 5.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(10.0))
                        .text_color(rgb(p.text_tertiary))
                        .child(match (&reset, &clock) {
                            (Some(reset), _) => format!("resets in {reset}"),
                            (None, Some(clock)) => format!("resets {clock}"),
                            (None, None) => "no reset time".to_string(),
                        }),
                )
                .when_some(amount(window), |this, amount| {
                    this.child(
                        div()
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(rgb(p.text_tertiary))
                            .child(amount),
                    )
                }),
        );

    if hovered {
        let used = window.used_percent.round();
        let left = window.remaining_percent.round();
        let resets = clock
            .map(|clock| format!("Resets {clock}"))
            .or_else(|| reset.map(|reset| format!("Resets in {reset}")))
            .unwrap_or_else(|| "No reset time reported".to_string());
        row = row.child(
            div()
                .w_full()
                .rounded(px(6.0))
                .border_1()
                .border_color(rgba(p.stroke))
                .bg(rgb(p.surface_muted))
                .px(px(7.0))
                .py(px(5.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(p.text_secondary))
                        .child(format!("Used {used}% · Left {left}%")),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(p.text_tertiary))
                        .child(resets),
                ),
        );
    }
    row
}

fn error_bar(p: &Palette, usage: &Usage) -> Option<Div> {
    let error = usage.error.as_ref()?;
    Some(message_bar(
        p,
        BarTone::Danger,
        format::short_error(error),
        Some(error.clone().into()),
        None,
    ))
}

fn provider_section(
    view: &FlyoutView,
    p: &Palette,
    usage: &Usage,
    now: chrono::DateTime<chrono::Utc>,
    metric: Metric,
    this: WeakEntity<FlyoutView>,
) -> Div {
    let mut section = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(header(p, usage, now));
    if let Some(error) = error_bar(p, usage) {
        section = section.child(error);
    }
    if usage.windows.is_empty() && usage.error.is_none() {
        section = section
            .child(text("Waiting for the first reading…", 11.0, p.text_secondary).py(px(3.0)));
    }
    for (index, window) in usage.windows.iter().enumerate() {
        section = section.child(window_row(
            view,
            p,
            usage,
            window,
            index,
            metric,
            now,
            this.clone(),
        ));
    }
    section
}

fn compact_row(
    p: &Palette,
    usage: &Usage,
    index: usize,
    metric: Metric,
    now: chrono::DateTime<chrono::Utc>,
    this: WeakEntity<FlyoutView>,
) -> Stateful<Div> {
    let status = dot_status(usage, now);
    let tight = tightest(usage);
    let percent = tight.map_or(0.0, |w| window_percent(w, metric));
    let color = tight.map_or(p.bar_neutral, |w| bar_color(p, tone(w)));
    let reset = tight.and_then(|w| countdown(w.resets_at, now));
    let provider = usage.provider;
    let open_this = this.clone();
    let mut row = div()
        .id(("compact-row", index))
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |this| this.bg(rgba(p.hover)))
        .on_click(move |_, _window, cx| {
            let _ = open_this.update(cx, |this, cx| this.open_compact_detail(provider, cx));
        })
        .child(provider_tile(p, usage.provider, 24.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(p.text_primary))
                                .child(usage.name.clone()),
                        )
                        .child(status_dot(dot_color(p, status), 5.0)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(p.text_tertiary))
                                .child(match reset {
                                    Some(reset) => format!("resets in {reset}"),
                                    None => tight
                                        .map(|w| w.label.clone())
                                        .unwrap_or_else(|| "no reading".to_string()),
                                }),
                        )
                        .when_some(tight.and_then(amount), |this, amount| {
                            this.child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(p.text_tertiary))
                                    .child(amount),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex_none()
                .w(px(54.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(quota_bar(p, percent / 100.0, color, 4.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(color))
                        .text_right()
                        .child(percent_text(percent)),
                ),
        )
        .child(
            svg()
                .data(ICON_CHEVRON_RIGHT)
                .size(px(12.0))
                .text_color(rgb(p.text_tertiary)),
        );
    if tight.is_some_and(is_limited) {
        row = row.child(
            div()
                .flex_none()
                .text_size(px(9.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(p.danger_fg))
                .child("LIMITED"),
        );
    }
    row
}

pub fn render(
    view: &FlyoutView,
    p: &Palette,
    readings: &[Usage],
    this: WeakEntity<FlyoutView>,
    _cx: &mut Context<FlyoutView>,
) -> AnyElement {
    let prefs = view.state.prefs();
    let metric = prefs.metric;
    let now = chrono::Utc::now();

    if prefs.layout == Layout::Compact {
        if let Some(provider) = view.compact_detail {
            if let Some(usage) = readings.iter().find(|u| u.provider == provider) {
                let back_this = this.clone();
                let back = div()
                    .id("compact-back")
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .h(px(24.0))
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(rgb(p.text_secondary))
                    .hover(move |this| this.text_color(rgb(p.text_primary)))
                    .on_click(move |_, _window, cx| {
                        let _ = back_this.update(cx, |this, cx| this.close_compact_detail(cx));
                    })
                    .child(
                        svg()
                            .data(ICON_BACK)
                            .size(px(12.0))
                            .text_color(rgb(p.text_secondary)),
                    )
                    .child("All providers");
                return div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(back)
                    .child(provider_section(view, p, usage, now, metric, this))
                    .into_any_element();
            }
        }
        let mut list = div().w_full().flex().flex_col().gap(px(1.0));
        for (index, usage) in readings.iter().enumerate() {
            list = list.child(compact_row(p, usage, index, metric, now, this.clone()));
        }
        return list.into_any_element();
    }

    let mut list = div().w_full().flex().flex_col();
    for (index, usage) in readings.iter().enumerate() {
        if index > 0 {
            list = list.child(div().w_full().py(px(7.0)).child(crate::views::hairline(p)));
        }
        list = list.child(provider_section(view, p, usage, now, metric, this.clone()));
    }
    list.into_any_element()
}
