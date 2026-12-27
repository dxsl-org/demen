//! Appearance presets for Demen powered directly by Lipos 0.5.0 official designs:
//! `lipos_designs::CELLOS` (Linear-inspired workspace) and `lipos_designs::PAPER`
//! (warm book-page light & dark reading design).

use lipos::prelude::Color;
use lipos::theme::{Design, SystemPalette};
use lipos_designs::{CELLOS, PAPER};

/// User-selectable appearance preset switching both official `Design` and `SystemPalette`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppearancePreset {
    /// Cellos house workspace look, light palette (hairline borders, indigo accent).
    #[default]
    CellosLight,
    /// Official Paper light look (warm cream `#F6F3EB`, terracotta accent `#9C5B28`).
    PaperLight,
    /// Official Paper dark look (warm walnut/espresso `#1C1916`, amber terracotta `#D98A4E`).
    PaperDark,
    /// Cellos house workspace look, graphite dark palette.
    CellosDark,
    /// Cellos house design following the operating system's light/dark palette.
    CellosSystem,
}

impl AppearancePreset {
    pub const ALL: [AppearancePreset; 5] = [
        AppearancePreset::CellosLight,
        AppearancePreset::PaperLight,
        AppearancePreset::PaperDark,
        AppearancePreset::CellosDark,
        AppearancePreset::CellosSystem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AppearancePreset::CellosLight => "Cellos Sáng",
            AppearancePreset::PaperLight => "Paper Sáng",
            AppearancePreset::PaperDark => "Paper Tối",
            AppearancePreset::CellosDark => "Cellos Tối",
            AppearancePreset::CellosSystem => "Cellos Hệ thống",
        }
    }

    pub fn to_key(self) -> &'static str {
        match self {
            AppearancePreset::CellosLight => "cellos_light",
            AppearancePreset::PaperLight => "paper_light",
            AppearancePreset::PaperDark => "paper_dark",
            AppearancePreset::CellosDark => "cellos_dark",
            AppearancePreset::CellosSystem => "cellos_system",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "cellos_light" => Some(AppearancePreset::CellosLight),
            "paper_light" => Some(AppearancePreset::PaperLight),
            "paper_dark" => Some(AppearancePreset::PaperDark),
            "cellos_dark" => Some(AppearancePreset::CellosDark),
            "cellos_system" => Some(AppearancePreset::CellosSystem),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            AppearancePreset::CellosLight => AppearancePreset::PaperLight,
            AppearancePreset::PaperLight => AppearancePreset::PaperDark,
            AppearancePreset::PaperDark => AppearancePreset::CellosDark,
            AppearancePreset::CellosDark => AppearancePreset::CellosSystem,
            AppearancePreset::CellosSystem => AppearancePreset::CellosLight,
        }
    }

    pub fn design(self) -> &'static dyn Design {
        match self {
            AppearancePreset::PaperLight | AppearancePreset::PaperDark => &PAPER,
            AppearancePreset::CellosLight
            | AppearancePreset::CellosDark
            | AppearancePreset::CellosSystem => &CELLOS,
        }
    }

    pub fn palette(self, sys: SystemPalette) -> SystemPalette {
        match self {
            AppearancePreset::CellosLight | AppearancePreset::PaperLight => SystemPalette::Light,
            AppearancePreset::CellosDark | AppearancePreset::PaperDark => SystemPalette::Dark,
            AppearancePreset::CellosSystem => sys,
        }
    }

    pub fn is_dark(self, sys: SystemPalette) -> bool {
        self.palette(sys) == SystemPalette::Dark
    }

    fn is_paper(self) -> bool {
        matches!(
            self,
            AppearancePreset::PaperLight | AppearancePreset::PaperDark
        )
    }

    pub fn accent_color(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgb(0x9C, 0x5B, 0x28),
            (true, true) => Color::rgb(0xD9, 0x8A, 0x4E),
            (false, _) => Color::rgb(0x5E, 0x6A, 0xD2),
        }
    }

    /// Background of the centered editorial `.demen` document page.
    pub fn page_surface(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgb(0xFF, 0xFE, 0xFA),
            (true, true) => Color::rgb(0x25, 0x21, 0x1D),
            (false, false) => Color::rgb(0xFF, 0xFF, 0xFF),
            (false, true) => Color::rgb(0x17, 0x18, 0x1A),
        }
    }

    /// Soft hairline border around the editorial page or unselected cards.
    pub fn subtle_border(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgb(0xDA, 0xD5, 0xC8),
            (true, true) => Color::rgb(0x3E, 0x38, 0x31),
            (false, false) => Color::rgb(0xE4, 0xE4, 0xE8),
            (false, true) => Color::rgb(0x26, 0x27, 0x2B),
        }
    }

    /// Subtle tint shown when hovering a selectable block on the editorial page.
    pub fn hover_tint(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgba(0x9C, 0x5B, 0x28, 12),
            (true, true) => Color::rgba(0xD9, 0x8A, 0x4E, 14),
            (false, false) => Color::rgba(0x5E, 0x6A, 0xD2, 10),
            (false, true) => Color::rgba(0xEE, 0xEF, 0xF1, 10),
        }
    }

    /// Subtle highlight fill for the currently selected block.
    pub fn selection_tint(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgba(0x9C, 0x5B, 0x28, 20),
            (true, true) => Color::rgba(0xD9, 0x8A, 0x4E, 26),
            (false, false) => Color::rgba(0x5E, 0x6A, 0xD2, 16),
            (false, true) => Color::rgba(0x5E, 0x6A, 0xD2, 26),
        }
    }

    /// Elevated surface fill used for spreadsheet cards & active blocks inside the page.
    pub fn card_surface(self, sys: SystemPalette) -> Color {
        let dark = self.is_dark(sys);
        match (self.is_paper(), dark) {
            (true, false) => Color::rgb(0xFA, 0xF8, 0xF3),
            (true, true) => Color::rgb(0x2C, 0x27, 0x22),
            (false, false) => Color::rgb(0xF8, 0xF8, 0xFA),
            (false, true) => Color::rgb(0x1D, 0x1E, 0x22),
        }
    }
}
