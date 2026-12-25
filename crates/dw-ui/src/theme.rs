//! Design tokens and Lipos `Theme`/`Design` implementations for Demen Office.

use lipos::prelude::Color;
use lipos::theme::{Design, Metrics, Shape, SystemPalette, Theme};

/// User-selectable theme mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Follow the operating system's light/dark appearance.
    #[default]
    System,
    /// Warm paper light theme.
    Light,
    /// Warm charcoal dark theme.
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "Hệ thống",
            ThemeMode::Light => "Sáng",
            ThemeMode::Dark => "Tối",
        }
    }
}

/// Semantic accent and status colors beyond `lipos::theme::Theme`.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub paper: Color,
    pub surface_raised: Color,
    pub text_subtle: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl ThemePalette {
    pub const LIGHT: Self = Self {
        paper: Color::rgb(0xff, 0xfd, 0xf8),
        surface_raised: Color::rgb(0xff, 0xff, 0xff),
        text_subtle: Color::rgb(0x66, 0x5f, 0x56),
        accent_soft: Color::rgb(0xe7, 0xec, 0xf6),
        success: Color::rgb(0x2c, 0x74, 0x49),
        warning: Color::rgb(0x8a, 0x5a, 0x0c),
        danger: Color::rgb(0xa8, 0x36, 0x36),
    };

    pub const DARK: Self = Self {
        paper: Color::rgb(0x1e, 0x1d, 0x1a),
        surface_raised: Color::rgb(0x22, 0x21, 0x1e),
        text_subtle: Color::rgb(0xa3, 0x9c, 0x91),
        accent_soft: Color::rgb(0x24, 0x2d, 0x42),
        success: Color::rgb(0x7f, 0xc4, 0x9a),
        warning: Color::rgb(0xdc, 0xae, 0x63),
        danger: Color::rgb(0xec, 0x94, 0x8c),
    };
}

/// Returns the semantic palette for the given resolved `SystemPalette`.
pub fn palette_for(system: SystemPalette) -> &'static ThemePalette {
    match system {
        SystemPalette::Dark => &ThemePalette::DARK,
        SystemPalette::Light | SystemPalette::Paper | _ => &ThemePalette::LIGHT,
    }
}

/// Warm-paper light theme (`#f5f2ec` canvas, `#34508a` ink-blue accent).
pub struct DemenLightTheme;

impl Theme for DemenLightTheme {
    fn bg(&self) -> Color {
        Color::rgb(0xf5, 0xf2, 0xec)
    }
    fn surface(&self) -> Color {
        Color::rgb(0xfa, 0xf8, 0xf4)
    }
    fn border(&self) -> Color {
        Color::rgb(0xcd, 0xc5, 0xb8)
    }
    fn text_primary(&self) -> Color {
        Color::rgb(0x24, 0x22, 0x1f)
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(0x57, 0x52, 0x49)
    }
    fn accent(&self) -> Color {
        Color::rgb(0x34, 0x50, 0x8a)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(0xfa, 0xf8, 0xf4)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(0xed, 0xe9, 0xe1)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(0xe4, 0xdf, 0xd5)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(0xff, 0xfd, 0xf8)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(0xff, 0xff, 0xff)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(0x34, 0x50, 0x8a)
    }
    fn shape(&self) -> Shape {
        Shape::DEFAULT
    }
    fn metrics(&self) -> Metrics {
        Metrics::DEFAULT
    }
    fn badge_dirty(&self) -> Color {
        Color::rgb(0x8a, 0x5a, 0x0c)
    }
    fn badge_attention(&self) -> Color {
        Color::rgb(0x34, 0x50, 0x8a)
    }
    fn badge_error(&self) -> Color {
        Color::rgb(0xa8, 0x36, 0x36)
    }
    fn badge_success(&self) -> Color {
        Color::rgb(0x2c, 0x74, 0x49)
    }
}

/// Warm-charcoal dark theme (`#151413` canvas, `#9db1de` ink-blue accent).
pub struct DemenDarkTheme;

impl Theme for DemenDarkTheme {
    fn bg(&self) -> Color {
        Color::rgb(0x15, 0x14, 0x13)
    }
    fn surface(&self) -> Color {
        Color::rgb(0x1b, 0x1a, 0x18)
    }
    fn border(&self) -> Color {
        Color::rgb(0x45, 0x42, 0x3d)
    }
    fn text_primary(&self) -> Color {
        Color::rgb(0xec, 0xe8, 0xe1)
    }
    fn text_secondary(&self) -> Color {
        Color::rgb(0xbd, 0xb6, 0xab)
    }
    fn accent(&self) -> Color {
        Color::rgb(0x9d, 0xb1, 0xde)
    }
    fn button_normal(&self) -> Color {
        Color::rgb(0x22, 0x21, 0x1e)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(0x2a, 0x28, 0x25)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(0x33, 0x31, 0x2d)
    }
    fn input_bg(&self) -> Color {
        Color::rgb(0x1e, 0x1d, 0x1a)
    }
    fn input_focused_bg(&self) -> Color {
        Color::rgb(0x22, 0x21, 0x1e)
    }
    fn input_focused_border(&self) -> Color {
        Color::rgb(0x9d, 0xb1, 0xde)
    }
    fn shape(&self) -> Shape {
        Shape::DEFAULT
    }
    fn metrics(&self) -> Metrics {
        Metrics::DEFAULT
    }
    fn badge_dirty(&self) -> Color {
        Color::rgb(0xdc, 0xae, 0x63)
    }
    fn badge_attention(&self) -> Color {
        Color::rgb(0x9d, 0xb1, 0xde)
    }
    fn badge_error(&self) -> Color {
        Color::rgb(0xec, 0x94, 0x8c)
    }
    fn badge_success(&self) -> Color {
        Color::rgb(0x7f, 0xc4, 0x9a)
    }
}

pub static DEMEN_LIGHT: DemenLightTheme = DemenLightTheme;
pub static DEMEN_DARK: DemenDarkTheme = DemenDarkTheme;

/// Lipos `Design` wrapping `DemenLightTheme` and `DemenDarkTheme`.
pub struct DemenDesign;

pub static DEMEN_DESIGN: DemenDesign = DemenDesign;

impl Design for DemenDesign {
    fn name(&self) -> &'static str {
        "Demen"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &DEMEN_DARK,
            SystemPalette::Light | SystemPalette::Paper | _ => &DEMEN_LIGHT,
        }
    }

    fn follows_system_accent(&self) -> bool {
        false
    }
}
