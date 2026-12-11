//! MaxTokens' palette, ported from the React app's `ui/src/index.css`:
//! flat Notion paper Light (`#ffffff` surface, warm stone `#f7f7f5` shell,
//! warm ink) and matte Dark (`#191919` surface, `#202020` shell), with
//! emerald / amber / red quota bars and a Notion-blue brand accent.
//!
//! Every colour is an `0xRRGGBB` or `0xRRGGBBAA` literal so the views keep the
//! token names of the stylesheet (`surface`, `stroke`, `text-secondary`, …)
//! and there are no `dark:` pairs to keep in sync. `Palette::resolve` follows
//! the persisted [`crate::prefs::Theme`] and, for `System`, the window's
//! appearance (which GPUI updates from `WM_SETTINGCHANGE`).

use gpui_kit::*;

use maxtokens_logic::prefs::Theme;

/// One resolved colour set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// The window/flyout surface (`--surface`).
    pub surface: u32,
    /// The settings sidebar (`--shell`).
    pub shell: u32,
    /// A hairline-above card (`--surface-card`).
    pub surface_card: u32,
    /// Muted chip/field ground (`--surface-muted`).
    pub surface_muted: u32,
    /// The selected segment of a control (`--segment-active`).
    pub segment_active: u32,
    /// Hover / pressed washes behind quiet controls.
    pub hover: u32,
    pub pressed: u32,

    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_tertiary: u32,
    pub text_disabled: u32,

    pub primary: u32,
    pub primary_hover: u32,
    pub primary_pressed: u32,
    pub primary_foreground: u32,
    pub brand_tint: u32,
    pub brand_tint_hover: u32,
    pub link: u32,

    pub stroke: u32,
    pub stroke_strong: u32,
    pub stroke_faint: u32,
    pub focus_ring: u32,

    pub bar_ok: u32,
    pub bar_neutral: u32,
    pub track: u32,
    pub dot_neutral: u32,

    pub success: u32,
    pub success_fg: u32,
    pub success_bg: u32,
    pub success_border: u32,
    pub caution: u32,
    pub caution_fg: u32,
    pub caution_bg: u32,
    pub caution_border: u32,
    pub danger: u32,
    pub danger_fg: u32,
    pub danger_bg: u32,
    pub danger_border: u32,
}

impl Palette {
    pub fn light() -> Palette {
        Palette {
            dark: false,
            surface: 0xffffff,
            shell: 0xf7f7f5,
            surface_card: 0xffffff,
            surface_muted: 0xf7f7f5,
            segment_active: 0xefefed,
            hover: 0x37352f0e,
            pressed: 0x37352f18,

            text_primary: 0x1f1e1b,
            text_secondary: 0x787774,
            text_tertiary: 0x9b9a97,
            text_disabled: 0xb4b4b0,

            primary: 0x2383e2,
            primary_hover: 0x0075d4,
            primary_pressed: 0x0066be,
            primary_foreground: 0xffffff,
            brand_tint: 0x2383e21a,
            brand_tint_hover: 0x2383e22e,
            link: 0x2383e2,

            stroke: 0x37352f17,
            stroke_strong: 0x37352f29,
            stroke_faint: 0x37352f0e,
            focus_ring: 0x2383e247,

            bar_ok: 0x0f9d68,
            bar_neutral: 0xa6a5a1,
            track: 0xefefed,
            dot_neutral: 0x9b9a97,

            success: 0x0f9d68,
            success_fg: 0x0f7b52,
            success_bg: 0xedf7f1ff,
            success_border: 0x0f7b5238,
            caution: 0xd9730d,
            caution_fg: 0xb85d00,
            caution_bg: 0xfdf5ecff,
            caution_border: 0xd9730d42,
            danger: 0xe03e3e,
            danger_fg: 0xc93434,
            danger_bg: 0xfdebebff,
            danger_border: 0xe03e3e3d,
        }
    }

    pub fn dark() -> Palette {
        Palette {
            dark: true,
            surface: 0x191919,
            shell: 0x202020,
            surface_card: 0x1f1f1f,
            surface_muted: 0x252525,
            segment_active: 0x2f2f2f,
            hover: 0xffffff0e,
            pressed: 0xffffff18,

            text_primary: 0xebebea,
            text_secondary: 0x9b9a97,
            text_tertiary: 0x6e6e6b,
            text_disabled: 0x555552,

            primary: 0x2383e2,
            primary_hover: 0x3b95ec,
            primary_pressed: 0x1b72c9,
            primary_foreground: 0xffffff,
            brand_tint: 0x2383e229,
            brand_tint_hover: 0x2383e242,
            link: 0x529cca,

            stroke: 0xffffff17,
            stroke_strong: 0xffffff26,
            stroke_faint: 0xffffff0e,
            focus_ring: 0x529cca57,

            bar_ok: 0x2ea06e,
            bar_neutral: 0x6b6b68,
            track: 0x2c2c2c,
            dot_neutral: 0x7a7a77,

            success: 0x2ea06e,
            success_fg: 0x4cc38a,
            success_bg: 0x2ea06e26,
            success_border: 0x4cc38a47,
            caution: 0xe88b2e,
            caution_fg: 0xffa344,
            caution_bg: 0xe88b2e26,
            caution_border: 0xffa34447,
            danger: 0xe5534b,
            danger_fg: 0xff7369,
            danger_bg: 0xe5534b29,
            danger_border: 0xff73694d,
        }
    }

    /// The palette for a preference + the window's actual appearance.
    pub fn resolve(theme: Theme, appearance: WindowAppearance) -> Palette {
        let system_dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        match theme {
            Theme::Dark => Palette::dark(),
            Theme::Light => Palette::light(),
            Theme::System if system_dark => Palette::dark(),
            Theme::System => Palette::light(),
        }
    }
}

/// Translate the palette into GPUI Component's theme, which the API-key input
/// (and any future component) reads. Called on the UI thread whenever the
/// resolved mode changes.
pub fn apply_component_theme(cx: &mut App, dark: bool) {
    use gpui_kit::component::{Theme, ThemeMode};

    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    let p = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    let theme = Theme::global_mut(cx);
    theme.font_size = px(13.0);
    theme.radius = px(6.0);
    theme.radius_lg = px(8.0);
    theme.colors.background = rgb(p.surface).into();
    theme.colors.foreground = rgb(p.text_primary).into();
    theme.colors.muted_foreground = rgb(p.text_secondary).into();
    theme.colors.border = rgba(p.stroke_strong).into();
    theme.colors.input = rgba(p.stroke_strong).into();
    theme.colors.ring = rgb(p.primary).into();
    theme.colors.primary = rgb(p.primary).into();
    theme.colors.primary_foreground = rgb(p.primary_foreground).into();
    theme.colors.primary_hover = rgb(p.primary_hover).into();
    theme.colors.primary_active = rgb(p.primary_pressed).into();
    theme.colors.caret = rgb(p.primary).into();
    theme.colors.selection = rgba(p.brand_tint_hover).into();
    theme.colors.accent = rgb(p.surface_muted).into();
    theme.colors.accent_foreground = rgb(p.text_primary).into();
    theme.colors.popover = rgb(p.surface_card).into();
    theme.colors.popover_foreground = rgb(p.text_primary).into();
    theme.colors.muted = rgb(p.surface_muted).into();
    theme.colors.danger = rgb(p.danger).into();
    theme.colors.danger_foreground = rgb(p.danger_fg).into();
    theme.colors.success = rgb(p.success).into();
    theme.colors.success_foreground = rgb(p.success_fg).into();
    theme.colors.warning = rgb(p.caution).into();
    theme.colors.warning_foreground = rgb(p.caution_fg).into();
    theme.colors.button = rgb(p.surface_muted).into();
    theme.colors.button_hover = rgba(p.hover).into();
    theme.colors.button_active = rgba(p.pressed).into();
    theme.colors.button_foreground = rgb(p.text_primary).into();
    theme.colors.link = rgb(p.link).into();
    theme.colors.scrollbar = rgba(p.stroke_strong).into();
}

/// A quick check used to decide whether the component theme needs updating.
pub fn resolved_is_dark(theme: Theme, appearance: WindowAppearance) -> bool {
    Palette::resolve(theme, appearance).dark
}
