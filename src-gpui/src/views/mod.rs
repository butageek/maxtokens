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

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{Icon, Selectable, Sizable};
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
// Provider marks: OpenCode's published brand logo, and the Z.ai and OpenAI
// Blossom marks from Lobe Icons (MIT). Black paths inherit the tile's text tint.
/// z.ai's Z mark.
pub const ICON_ZAI: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="black" d="M12.105 2 9.927 4.953H.653L2.83 2h9.276zM23.254 19.048 21.078 22h-9.242l2.174-2.952h9.244zM24 2 9.264 22H0L14.736 2H24z"/></svg>"#;
/// OpenCode's 4:5 frame with the shaded lower counter.
pub const ICON_OPENCODE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="20" viewBox="0 0 24 30"><path fill="black" fill-opacity="0.24" d="M18 12H6v12h12V12Z"/><path fill="black" fill-rule="evenodd" d="M24 30H0V0h24v30ZM18 6H6v18h12V6Z"/></svg>"#;
/// OpenAI's Blossom mark, shown for the OpenAI Codex provider.
pub const ICON_CODEX: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="black" fill-rule="evenodd" d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"/></svg>"#;
/// Close glyph.
pub const ICON_CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="m4 4 8 8M12 4l-8 8" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round"/></svg>"#;
/// Simple four-point sparkle mark for Google Antigravity.
pub const ICON_ANTIGRAVITY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="black" d="M12 1.5c.4 5.3 3.7 9.6 10.5 10.5-6.8.9-10.1 5.2-10.5 10.5C11.6 17.2 8.3 12.9 1.5 12 8.3 11.1 11.6 6.8 12 1.5z"/></svg>"#;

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

/// Short name for a local-CLI provider's login in settings copy.
pub fn local_cli_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => "Antigravity",
        _ => "Codex CLI",
    }
}

/// What the local-CLI login location is called in the settings card.
pub fn local_cli_location_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => "Antigravity login folder",
        _ => "Codex config folder",
    }
}

/// How to sign in / refresh after the settings card says "not signed in".
pub fn local_cli_signin_hint(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => "Open Antigravity or run `agy`",
        _ => "Run `codex login`",
    }
}

/// The credential file name for the card's read-only note.
pub fn local_cli_credential_file(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => "the Antigravity OAuth token",
        _ => "auth.json",
    }
}

/// A provider's mark in a rounded tile: z.ai keeps its ink tile; OpenCode and
/// Codex use the quiet bordered tile.
pub fn provider_tile(p: &Palette, provider: Provider, size: f32) -> Div {
    let radius = if size >= 30.0 {
        8.0
    } else if size >= 22.0 {
        6.0
    } else {
        5.0
    };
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
                    .size(px(size * 0.66))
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
                    .size(px(size * 0.72))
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
                    .size(px(size * 0.68))
                    .text_color(rgb(p.text_primary)),
            ),
        Provider::Antigravity => div()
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
                    .data(ICON_ANTIGRAVITY)
                    .size(px(size * 0.68))
                    .text_color(rgb(p.text_primary)),
            ),
    }
}

/// A square icon button built on GPUI Component's `Button`.
pub fn square_button(
    id: impl Into<ElementId>,
    label: &'static str,
    size: f32,
    radius: f32,
    child: impl IntoElement,
) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .size(px(size))
        .p(px(0.0))
        .rounded(px(radius))
        .cursor_pointer()
        .accessibility_label(label)
        .child(child)
}

/// The shared square icon button: quiet until hovered.
pub fn icon_button(
    id: impl Into<ElementId>,
    label: &'static str,
    icon: &'static [u8],
    tint: u32,
    size: f32,
) -> Button {
    let glyph = if size <= 22.0 { 13.0 } else { 14.0 };
    let radius = if size <= 22.0 { 5.0 } else { 6.0 };
    square_button(
        id,
        label,
        size,
        radius,
        Icon::empty()
            .data(icon)
            .text_color(rgb(tint))
            .with_size(px(glyph)),
    )
}

/// A small pill button: 26 px high, 6 px radius.
pub fn pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
) -> Button {
    let label: SharedString = label.into();
    let button = Button::new(id)
        .xsmall()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        );
    if primary {
        button.primary()
    } else {
        button.secondary()
    }
}

#[derive(Clone, Copy)]
struct TagMetrics {
    height: f32,
    font_size: f32,
    pad_x: f32,
    radius: f32,
}

const TAG_METRICS: TagMetrics = TagMetrics {
    height: 18.0,
    font_size: 9.5,
    pad_x: 6.0,
    radius: 4.0,
};
const MINI_TAG_METRICS: TagMetrics = TagMetrics {
    height: 15.0,
    font_size: 9.0,
    pad_x: 4.5,
    radius: 3.5,
};

/// A small status tag built on GPUI Component's `Tag`.
fn tag_with(
    label: impl Into<SharedString>,
    bg: u32,
    ink: u32,
    border: Option<u32>,
    metrics: TagMetrics,
) -> Tag {
    let label: SharedString = label.into();
    let mut tag = Tag::custom(
        rgba(bg).into(),
        rgb(ink).into(),
        rgba(border.unwrap_or(bg)).into(),
    )
    .xsmall()
    .flex_none()
    .h(px(metrics.height))
    .px(px(metrics.pad_x))
    .py(px(0.0))
    .rounded(px(metrics.radius))
    .text_size(px(metrics.font_size))
    .font_weight(FontWeight::MEDIUM)
    .child(label);
    if border.is_none() {
        tag = tag.border_0();
    }
    tag
}

/// An 18 px status tag (key states).
pub fn tag(label: impl Into<SharedString>, bg: u32, ink: u32, border: Option<u32>) -> Tag {
    tag_with(label, bg, ink, border, TAG_METRICS)
}

/// A 15 px inline tag (plan badges, LIMITED).
pub fn mini_tag(label: impl Into<SharedString>, bg: u32, ink: u32, border: Option<u32>) -> Tag {
    tag_with(label, bg, ink, border, MINI_TAG_METRICS)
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

/// Geometry for the shared segmented control.
#[derive(Clone, Copy)]
pub struct SegmentStyle {
    height: f32,
    font_size: f32,
    pad_x: f32,
    pad: f32,
    radius: f32,
    outer_radius: f32,
    stretch: bool,
}

impl SegmentStyle {
    pub const STANDARD: Self = Self {
        height: 20.0,
        font_size: 11.0,
        pad_x: 8.0,
        pad: 2.0,
        radius: 4.0,
        outer_radius: 6.0,
        stretch: false,
    };
    pub const COMPACT: Self = Self {
        height: 19.0,
        font_size: 10.5,
        pad_x: 6.0,
        pad: 1.5,
        radius: 3.5,
        outer_radius: 5.0,
        stretch: false,
    };
    pub const COMPACT_STRETCH: Self = Self {
        height: 19.0,
        font_size: 10.5,
        pad_x: 6.0,
        pad: 1.5,
        radius: 3.5,
        outer_radius: 5.0,
        stretch: true,
    };
}

/// A small segmented control, used for Left/Used and the layout tabs. Built
/// from GPUI Component's `Button` so the segments share its focus, keyboard and
/// accessibility behaviour. `on_select` receives the clicked option's index.
pub fn segmented(
    p: &Palette,
    id_prefix: &'static str,
    options: &[(&'static str, bool)],
    style: SegmentStyle,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = Rc::new(on_select);
    let mut row = div()
        .flex_none()
        .when(style.stretch, |this| this.w_full())
        .flex()
        .items_center()
        .p(px(style.pad))
        .rounded(px(style.outer_radius))
        .bg(rgb(p.surface_muted))
        .gap(px(1.0));
    for (index, (label, active)) in options.iter().copied().enumerate() {
        let on_select = Rc::clone(&on_select);
        let ink = if active {
            p.text_primary
        } else {
            p.text_secondary
        };
        let mut button = Button::new((id_prefix, index))
            .ghost()
            .selected(active)
            .xsmall()
            .h(px(style.height))
            .px(px(style.pad_x))
            .rounded(px(style.radius))
            .cursor_pointer()
            .when(style.stretch, |this| this.flex_1().min_w(px(0.0)))
            .child(
                div()
                    .text_size(px(style.font_size))
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(ink))
                    .child(label),
            )
            .on_click(move |_, window, cx| on_select(index, window, cx));
        if active {
            button = button
                .bg(rgb(p.surface))
                .border_1()
                .border_color(rgba(p.stroke));
        }
        row = row.child(button);
    }
    row
}

/// Formats a percent for the big number: whole numbers, no `.0`.
pub fn percent_text(value: f64) -> String {
    format!("{}%", value.round())
}
