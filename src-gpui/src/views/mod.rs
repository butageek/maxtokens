//! The GPUI views and their small shared widgets.
//!
//! Every visual value comes from [`crate::theme::Palette`]; every string comes
//! from `maxtokens_logic::format`. The only stateful GPUI entities are the two
//! windows (their input fields and local hover/drill state); application data
//! lives in [`crate::app::AppState`].

pub mod app_bar;
pub mod empty_state;
pub mod flyout_window;
pub mod key_editor;
pub mod provider_list;
pub mod settings_window;
pub mod update_prompt;

use gpui_kit::prelude::*;
use gpui_kit::*;
use usage_core::model::Provider;

use crate::theme::Palette;

/// Circular-arrow refresh glyph.
pub const ICON_REFRESH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M13.2 7.2A5.3 5.3 0 1 1 11.6 3" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round"/><path d="M11.7 1.4v3.4H8.3" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// Sliders/settings glyph.
pub const ICON_SETTINGS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M2 4h7M11.5 4H14M2 8h3M6.5 8H14M2 12h7M11.5 12H14" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round"/><circle cx="10" cy="4" r="1.6" fill="none" stroke="black" stroke-width="1.4"/><circle cx="5" cy="8" r="1.6" fill="none" stroke="black" stroke-width="1.4"/><circle cx="10" cy="12" r="1.6" fill="none" stroke="black" stroke-width="1.4"/></svg>"#;
/// Back chevron.
pub const ICON_BACK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M9.5 3.5 5 8l4.5 4.5" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// Forward chevron.
pub const ICON_CHEVRON_RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="m6.5 3.5 4.5 4.5-4.5 4.5" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// External-link glyph.
pub const ICON_EXTERNAL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M9 2.5h4.5V7M13.3 2.7 7.5 8.5M11.5 9.5V13a.5.5 0 0 1-.5.5H3a.5.5 0 0 1-.5-.5V5a.5.5 0 0 1 .5-.5h3.5" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// z.ai's Z mark.
pub const ICON_ZAI: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M4.25 4.5H11.75L4.5 11.5H11.75" fill="none" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
/// OpenCode's document mark.
pub const ICON_OPENCODE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="3" y="2.5" width="10" height="11" rx="1.6" fill="none" stroke="black" stroke-opacity="0.35" stroke-width="1.2"/><rect x="5.5" y="6" width="5" height="5" rx="0.8" fill="black"/></svg>"#;
/// Codex's terminal-prompt mark (`>_` in a rounded tile).
pub const ICON_CODEX: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="2.5" fill="none" stroke="black" stroke-opacity="0.35" stroke-width="1.2"/><path d="M5.4 5.9 7.7 8l-2.3 2.1" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.8 10.9h2.5" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round"/></svg>"#;
/// Close glyph.
pub const ICON_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="m4 4 8 8M12 4l-8 8" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round"/></svg>"#;

/// A one-pixel hairline.
pub fn hairline(p: &Palette) -> Div {
    div().h(px(1.0)).w_full().bg(rgba(p.stroke))
}

/// 13 px body text by default.
pub fn text(content: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .child(content.into())
}

pub fn semibold(content: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .child(content.into())
}

/// A small presence dot.
pub fn status_dot(color: u32, diameter: f32) -> Div {
    div()
        .flex_none()
        .size(px(diameter))
        .rounded_full()
        .bg(rgb(color))
}

/// A provider's mark: a rounded tile with the same geometric glyphs the React
/// UI used. z.ai keeps the ink tile of its own brand; OpenCode uses the quiet
/// bordered document tile.
pub fn provider_tile(p: &Palette, provider: Provider, size: f32) -> Div {
    let radius = if size >= 30.0 {
        8.0
    } else if size >= 22.0 {
        6.0
    } else {
        4.5
    };
    let glyph = size * 0.62;
    match provider {
        Provider::Zai => div()
            .flex_none()
            .size(px(size))
            .rounded(px(radius))
            .bg(rgb(p.text_primary))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .data(ICON_ZAI)
                    .size(px(glyph))
                    .text_color(rgb(p.surface)),
            ),
        Provider::OpenCodeGo => div()
            .flex_none()
            .size(px(size))
            .rounded(px(radius))
            .border_1()
            .border_color(rgba(p.stroke_strong))
            .bg(rgb(p.surface_muted))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .data(ICON_OPENCODE)
                    .size(px(glyph))
                    .text_color(rgb(p.text_primary)),
            ),
        Provider::Codex => div()
            .flex_none()
            .size(px(size))
            .rounded(px(radius))
            .border_1()
            .border_color(rgba(p.stroke_strong))
            .bg(rgb(p.surface_muted))
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .data(ICON_CODEX)
                    .size(px(glyph))
                    .text_color(rgb(p.text_primary)),
            ),
    }
}

/// A square icon button: 26 px, 6 px radius, quiet until hovered.
pub fn icon_button(p: &Palette, id: &'static str, icon: &'static [u8], tint: u32) -> Stateful<Div> {
    let hover = p.hover;
    div()
        .id(id)
        .flex_none()
        .size(px(26.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |this| this.bg(rgba(hover)))
        .child(svg().data(icon).size(px(14.0)).text_color(rgb(tint)))
}

/// A small pill button: 24 px high, 6 px radius.
pub fn pill_button(
    p: &Palette,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Stateful<Div> {
    let (ground, ink, hover) = if primary {
        (p.primary, p.primary_foreground, p.primary_hover)
    } else {
        (p.surface_muted, p.text_primary, p.hover)
    };
    div()
        .id(id)
        .flex_none()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ground))
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ink))
        .cursor_pointer()
        .hover(move |this| this.bg(if primary { rgb(hover) } else { rgba(hover) }))
        .child(label.into())
}

/// A one-line tinted message bar (errors, update notes).
pub fn message_bar(
    p: &Palette,
    tone: BarTone,
    title: impl Into<SharedString>,
    detail: Option<SharedString>,
    action: Option<AnyElement>,
) -> Div {
    let (bg, border, ink) = match tone {
        BarTone::Info => (p.brand_tint, p.brand_tint_hover, p.text_primary),
        BarTone::Success => (p.success_bg, p.success_border, p.success_fg),
        BarTone::Caution => (p.caution_bg, p.caution_border, p.caution_fg),
        BarTone::Danger => (p.danger_bg, p.danger_border, p.danger_fg),
    };
    div()
        .w_full()
        .rounded(px(6.0))
        .border_1()
        .border_color(rgba(border))
        .bg(rgba(bg))
        .px(px(8.0))
        .py(px(6.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(11.5))
                .text_color(rgb(ink))
                .child(title.into())
                .when_some(detail, |this, detail| {
                    this.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(p.text_secondary))
                            .child(detail),
                    )
                }),
        )
        .when_some(action, |this, action| this.child(action))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarTone {
    Info,
    Success,
    Caution,
    Danger,
}

/// The fill colour of a quota bar / its text.
pub fn bar_color(p: &Palette, tone: maxtokens_logic::format::Tone) -> u32 {
    use maxtokens_logic::format::Tone;
    match tone {
        Tone::Ok => p.bar_ok,
        Tone::Warn => p.caution,
        Tone::Danger => p.danger,
    }
}

/// A rounded-pill quota bar. `fraction` is 0.0–1.0 of the bar to fill.
pub fn quota_bar(p: &Palette, fraction: f64, color: u32, height: f32) -> Div {
    let fraction = fraction.clamp(0.0, 1.0) as f32;
    div()
        .flex_none()
        .w_full()
        .h(px(height))
        .rounded_full()
        .bg(rgb(p.track))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(rgb(color))
                .w(relative(fraction)),
        )
}

/// A tiny two-option segmented control, used for Left/Used and the layout
/// tabs. `on_select` receives the clicked option's index.
pub fn segmented(
    p: &Palette,
    id_prefix: &'static str,
    options: &[(&'static str, bool)],
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = std::rc::Rc::new(on_select);
    let mut row = div()
        .flex_none()
        .flex()
        .items_center()
        .p(px(2.0))
        .rounded(px(6.0))
        .bg(rgb(p.surface_muted))
        .gap(px(1.0));
    for (index, (label, active)) in options.iter().copied().enumerate() {
        let on_select = std::rc::Rc::clone(&on_select);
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
                .h(px(20.0))
                .px(px(8.0))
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

/// Formats a percent for the big number: whole numbers, no `.0`.
pub fn percent_text(value: f64) -> String {
    format!("{}%", value.round())
}
