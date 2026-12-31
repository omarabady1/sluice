//! Signal Scope design tokens, cached `Kit` palettes (`OnceLock`), and crisp
//! precision vector icons.

use std::sync::OnceLock;

use rune::{Color, Icon, TextStyle};
use rune_kit::{Kit, PaletteFocus, PaletteSeed, Radius};

/// Semantic palette and `rune_kit::Kit` resolved for Light or Dark mode.
///
/// Cached statically in [`OnceLock`] so `root_view` never re-runs OKLab
/// contrast derivation on hot frames.
pub struct NetTheme {
    pub kit: Kit,
    pub ty_title: TextStyle,
    pub ty_section: TextStyle,
    pub ty_kpi: TextStyle,
    pub ty_num: TextStyle,
    pub ty_num_small: TextStyle,
    pub ty_mono_path: TextStyle,
    pub bg_canvas: Color,
    pub bg_rail: Color,
    pub bg_card: Color,
    pub bg_card_hover: Color,
    pub bg_card_selected: Color,
    pub bg_well: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub border_control: Color,
    pub grid_line: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent_down: Color,
    pub accent_down_bg: Color,
    pub accent_up: Color,
    pub accent_positive: Color,
    pub accent_positive_bg: Color,
    pub accent_danger: Color,
    pub accent_danger_bg: Color,
    pub accent_warn: Color,
    pub accent_warn_bg: Color,
    pub pill_neutral_bg: Color,
    pub pill_neutral_fg: Color,
}

static DARK_THEME: OnceLock<NetTheme> = OnceLock::new();
static LIGHT_THEME: OnceLock<NetTheme> = OnceLock::new();

impl NetTheme {
    /// Returns the statically cached Signal Scope Light or Dark theme.
    pub fn resolve(dark: bool) -> &'static Self {
        if dark {
            DARK_THEME.get_or_init(|| Self::build(true))
        } else {
            LIGHT_THEME.get_or_init(|| Self::build(false))
        }
    }

    fn build(dark: bool) -> Self {
        if dark {
            let bg_canvas = Color::srgb(0x141416);
            let bg_surface = Color::srgb(0x0e0e10);
            let text_primary = Color::srgb(0xf4f4f5);
            let accent_down = Color::srgb(0x4a90d9);
            let mut kit = Kit::from_palette_focus(
                PaletteSeed {
                    bg: bg_canvas,
                    fg: text_primary,
                    accent: accent_down,
                },
                PaletteFocus::Accent,
            );
            kit.segments_fit_labels = true;
            kit.radius = Radius {
                xs: 2.0,
                sm: 4.0,
                md: 4.0,
                lg: 6.0,
                xl: 8.0,
            };
            kit.c.page = bg_canvas;
            kit.c.bg_base = bg_canvas;
            kit.c.layer_01 = bg_surface;
            kit.c.layer_02 = Color::srgb(0x1a1a1e);
            kit.c.layer_03 = Color::srgb(0x232328);
            kit.c.border_base = Color::srgb(0x252529);
            kit.c.border_strong = Color::srgb(0x3a3a40);
            kit.c.std_border = Color::srgb(0x3a3a40);

            let ty_title = TextStyle {
                size: 18.0,
                weight: 600.0,
                line_height: 24.0,
                ..kit.ty.body_medium
            };
            let ty_section = TextStyle {
                size: 14.0,
                weight: 600.0,
                line_height: 20.0,
                ..kit.ty.ui_medium
            };
            let ty_kpi = TextStyle {
                size: 22.0,
                weight: 550.0,
                line_height: 28.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_num = TextStyle {
                size: 12.5,
                weight: 500.0,
                line_height: 18.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_num_small = TextStyle {
                size: 11.5,
                weight: 400.0,
                line_height: 16.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_mono_path = TextStyle {
                size: 11.5,
                weight: 400.0,
                line_height: 16.0,
                ..kit.ty.mono
            };

            Self {
                kit,
                ty_title,
                ty_section,
                ty_kpi,
                ty_num,
                ty_num_small,
                ty_mono_path,
                bg_canvas,
                bg_rail: bg_surface,
                bg_card: bg_surface,
                bg_card_hover: Color::srgb(0x1b1b20),
                bg_card_selected: Color::srgb(0x161c24),
                bg_well: Color::srgb(0x19191d),
                border: Color::srgb(0x252529),
                border_subtle: Color::srgb(0x1d1d21),
                border_control: Color::srgb(0x3a3a40),
                grid_line: Color::srgb(0x232328),
                text_primary,
                text_secondary: Color::srgb(0xa6a9b0),
                text_muted: Color::srgb(0x848790),
                accent_down,
                accent_down_bg: Color::srgb(0x162230),
                accent_up: Color::srgb(0xd9913b),
                accent_positive: Color::srgb(0x5fc39c),
                accent_positive_bg: Color::srgb(0x172722),
                accent_danger: Color::srgb(0xf06d83),
                accent_danger_bg: Color::srgb(0x2b191e),
                accent_warn: Color::srgb(0xe0b04f),
                accent_warn_bg: Color::srgb(0x292214),
                pill_neutral_bg: Color::srgb(0x202024),
                pill_neutral_fg: Color::srgb(0xc2c4ca),
            }
        } else {
            let bg_canvas = Color::srgb(0xf1f2f4);
            let bg_surface = Color::srgb(0xffffff);
            let text_primary = Color::srgb(0x121316);
            let accent_down = Color::srgb(0x1d5fbf);
            let mut kit = Kit::from_palette_focus(
                PaletteSeed {
                    bg: bg_canvas,
                    fg: text_primary,
                    accent: accent_down,
                },
                PaletteFocus::Accent,
            );
            kit.segments_fit_labels = true;
            kit.radius = Radius {
                xs: 2.0,
                sm: 4.0,
                md: 4.0,
                lg: 6.0,
                xl: 8.0,
            };
            kit.c.page = bg_canvas;
            kit.c.bg_base = bg_canvas;
            kit.c.layer_01 = bg_surface;
            kit.c.layer_02 = Color::srgb(0xf6f7f9);
            kit.c.layer_03 = Color::srgb(0xebedf0);
            kit.c.border_base = Color::srgb(0xd9dce2);
            kit.c.border_strong = Color::srgb(0xc3c8d1);
            kit.c.std_border = Color::srgb(0xc3c8d1);

            let ty_title = TextStyle {
                size: 18.0,
                weight: 600.0,
                line_height: 24.0,
                ..kit.ty.body_medium
            };
            let ty_section = TextStyle {
                size: 14.0,
                weight: 600.0,
                line_height: 20.0,
                ..kit.ty.ui_medium
            };
            let ty_kpi = TextStyle {
                size: 22.0,
                weight: 550.0,
                line_height: 28.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_num = TextStyle {
                size: 12.5,
                weight: 500.0,
                line_height: 18.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_num_small = TextStyle {
                size: 11.5,
                weight: 400.0,
                line_height: 16.0,
                features: "'tnum' 1",
                ..kit.ty.mono
            };
            let ty_mono_path = TextStyle {
                size: 11.5,
                weight: 400.0,
                line_height: 16.0,
                ..kit.ty.mono
            };

            Self {
                kit,
                ty_title,
                ty_section,
                ty_kpi,
                ty_num,
                ty_num_small,
                ty_mono_path,
                bg_canvas,
                bg_rail: bg_surface,
                bg_card: bg_surface,
                bg_card_hover: Color::srgb(0xebedf0),
                bg_card_selected: Color::srgb(0xe8eef5),
                bg_well: Color::srgb(0xf6f7f9),
                border: Color::srgb(0xd9dce2),
                border_subtle: Color::srgb(0xeaecf0),
                border_control: Color::srgb(0xc3c8d1),
                grid_line: Color::srgb(0xe3e5ea),
                text_primary,
                text_secondary: Color::srgb(0x4f535b),
                text_muted: Color::srgb(0x666a73),
                accent_down,
                accent_down_bg: Color::srgb(0xe4edf9),
                accent_up: Color::srgb(0xb8660a),
                accent_positive: Color::srgb(0x0c3d22),
                accent_positive_bg: Color::srgb(0xdcfae5),
                accent_danger: Color::srgb(0x831c1e),
                accent_danger_bg: Color::srgb(0xffedea),
                accent_warn: Color::srgb(0x7d3806),
                accent_warn_bg: Color::srgb(0xfff6dc),
                pill_neutral_bg: Color::srgb(0xe8eaee),
                pill_neutral_fg: Color::srgb(0x2c2f36),
            }
        }
    }
}

/// Crisp 1.5px outline vector icons for Signal Scope.
pub mod icons {
    use super::Icon;

    /// Sluice Headgate monogram matching the Windows app icon.
    pub static BRAND_SCOPE: Icon = Icon {
        name: "sluice-brand-scope",
        view: 24.0,
        body: r#"<path d="M2 22V8.6A3.1 3.1 0 0 1 5.1 5.5H8.2V17H22V22Z" fill="currentColor"/><path d="M10.5 2H22V6.2H14.7V14.7H10.5Z" fill="currentColor"/>"#,
    };

    pub static ACTIVITY: Icon = Icon {
        name: "sluice-activity",
        view: 16.0,
        body: r#"<path d="M1.75 8.5H4.5L6.25 3.5L9.5 12.5L11.25 8.5H14.25" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    };

    pub static SLIDERS: Icon = Icon {
        name: "sluice-sliders",
        view: 16.0,
        body: r#"<path d="M2.5 4.5H13.5M2.5 8H13.5M2.5 11.5H13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><circle cx="5.5" cy="4.5" r="1.5" fill="currentColor"/><circle cx="10.5" cy="8" r="1.5" fill="currentColor"/><circle cx="6.5" cy="11.5" r="1.5" fill="currentColor"/>"#,
    };

    pub static CHART_BAR: Icon = Icon {
        name: "sluice-chart-bar",
        view: 16.0,
        body: r#"<path d="M2.5 13.5H13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/><path d="M4.5 13.5V8.5M8 13.5V3.5M11.5 13.5V6.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
    };

    pub static BELL: Icon = Icon {
        name: "sluice-bell",
        view: 16.0,
        body: r#"<path d="M8 2.25A3.5 3.5 0 0 0 4.5 5.75V8.5L3.25 10.5H12.75L11.5 8.5V5.75A3.5 3.5 0 0 0 8 2.25Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round" fill="none"/><path d="M6.5 12.25A1.5 1.5 0 0 0 9.5 12.25" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" fill="none"/>"#,
    };

    pub static SETTINGS: Icon = Icon {
        name: "sluice-settings",
        view: 16.0,
        body: r#"<circle cx="8" cy="8" r="2.2" stroke="currentColor" stroke-width="1.35" fill="none"/><path d="M8 2.2V3.6M8 12.4V13.8M2.2 8H3.6M12.4 8H13.8M3.9 3.9L4.9 4.9M11.1 11.1L12.1 12.1M12.1 3.9L11.1 4.9M4.9 11.1L3.9 12.1" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>"#,
    };

    pub static SEARCH: Icon = Icon {
        name: "sluice-search",
        view: 16.0,
        body: r#"<circle cx="7" cy="7" r="4" stroke="currentColor" stroke-width="1.35" fill="none"/><path d="M10.2 10.2L13.2 13.2" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>"#,
    };

    pub static CLOSE: Icon = Icon {
        name: "sluice-close",
        view: 16.0,
        body: r#"<path d="M4.2 4.2L11.8 11.8M11.8 4.2L4.2 11.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
    };

    pub static REFRESH: Icon = Icon {
        name: "sluice-refresh",
        view: 16.0,
        body: r#"<path d="M12.8 8A4.8 4.8 0 1 1 11.4 4.6L13.2 6.2M13.2 2.8V6.2H9.8" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
    };
}
