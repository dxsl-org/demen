//! Appearance presets for Demen: Lipos official house style (`lipos_designs::LIPOS`)
//! and warm editorial `Paper` (`PAPER_THEME` palette + refined Lipos `Look` & metrics).

use lipos::prelude::Color;
use lipos::render::BoxShadow;
use lipos::theme::{
    Design, Elevation, FocusRing, Look, Metrics, PAPER_THEME, Shape, StateLayer, SystemPalette,
    Theme,
};
use lipos_designs::{LIPOS, LiposLook};

/// User-selectable appearance preset switching both `Design` and `SystemPalette`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppearancePreset {
    /// Crisp Lipos light design (Linear-inspired hairline borders, indigo accent).
    #[default]
    LiposLight,
    /// Warm sepia cream paper design (`#F6F3EB` canvas, `#FAF8F3` elevated page, terracotta `#9C5B28`).
    Paper,
    /// Graphite Lipos dark design.
    LiposDark,
    /// Lipos design following OS light/dark appearance.
    LiposSystem,
}

impl AppearancePreset {
    pub const ALL: [AppearancePreset; 4] = [
        AppearancePreset::LiposLight,
        AppearancePreset::Paper,
        AppearancePreset::LiposDark,
        AppearancePreset::LiposSystem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AppearancePreset::LiposLight => "Lipos Sáng",
            AppearancePreset::Paper => "Paper (Giấy)",
            AppearancePreset::LiposDark => "Lipos Tối",
            AppearancePreset::LiposSystem => "Lipos Hệ thống",
        }
    }

    pub fn next(self) -> Self {
        match self {
            AppearancePreset::LiposLight => AppearancePreset::Paper,
            AppearancePreset::Paper => AppearancePreset::LiposDark,
            AppearancePreset::LiposDark => AppearancePreset::LiposSystem,
            AppearancePreset::LiposSystem => AppearancePreset::LiposLight,
        }
    }

    pub fn design(self) -> &'static dyn Design {
        match self {
            AppearancePreset::Paper => &DEMEN_PAPER_DESIGN,
            AppearancePreset::LiposLight
            | AppearancePreset::LiposDark
            | AppearancePreset::LiposSystem => &LIPOS,
        }
    }

    pub fn palette(self, sys: SystemPalette) -> SystemPalette {
        match self {
            AppearancePreset::LiposLight => SystemPalette::Light,
            AppearancePreset::Paper => SystemPalette::Paper,
            AppearancePreset::LiposDark => SystemPalette::Dark,
            AppearancePreset::LiposSystem => sys,
        }
    }

    pub fn is_dark(self, sys: SystemPalette) -> bool {
        self.palette(sys) == SystemPalette::Dark
    }

    pub fn accent_color(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Paper => Color::rgb(0x9C, 0x5B, 0x28),
            _ => Color::rgb(0x5E, 0x6A, 0xD2),
        }
    }

    /// Background of the centered editorial `.demen` document page.
    pub fn page_surface(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Dark => Color::rgb(0x17, 0x18, 0x1A),
            SystemPalette::Paper => Color::rgb(0xFF, 0xFE, 0xFA),
            _ => Color::rgb(0xFF, 0xFF, 0xFF),
        }
    }

    /// Soft hairline border around unselected blocks or the document page.
    pub fn subtle_border(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Dark => Color::rgb(0x26, 0x27, 0x2B),
            SystemPalette::Paper => Color::rgb(0xDF, 0xDA, 0xCE),
            _ => Color::rgb(0xE8, 0xE8, 0xEC),
        }
    }

    /// Subtle tint shown when hovering a selectable block on the editorial page.
    pub fn hover_tint(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Dark => Color::rgba(0xEE, 0xEF, 0xF1, 10),
            SystemPalette::Paper => Color::rgba(0x9C, 0x5B, 0x28, 12),
            _ => Color::rgba(0x5E, 0x6A, 0xD2, 10),
        }
    }

    /// Subtle highlight fill for the currently selected block.
    pub fn selection_tint(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Dark => Color::rgba(0x5E, 0x6A, 0xD2, 26),
            SystemPalette::Paper => Color::rgba(0x9C, 0x5B, 0x28, 18),
            _ => Color::rgba(0x5E, 0x6A, 0xD2, 16),
        }
    }

    /// Elevated surface fill used for spreadsheet cards & active editors inside the page.
    pub fn card_surface(self, sys: SystemPalette) -> Color {
        match self.palette(sys) {
            SystemPalette::Dark => Color::rgb(0x1D, 0x1E, 0x22),
            SystemPalette::Paper => Color::rgb(0xF6, 0xF3, 0xEB),
            _ => Color::rgb(0xF8, 0xF8, 0xFA),
        }
    }
}

const PAPER_SHAPE: Shape = Shape::DEFAULT
    .with_control_radius(6.0)
    .with_panel_radius(8.0)
    .with_border_width(1.0);

const PAPER_METRICS: Metrics = Metrics::DEFAULT
    .with_control_pad(10.0, 4.0)
    .with_control_min_height(28.0)
    .with_row_height(28.0)
    .with_indicator(14.0, 1.75)
    .with_label_gap(8.0)
    .with_slider(3.0, 7.0)
    .with_scrollbar(6.0, 24.0)
    .with_rows(28.0, 28.0, 4.0)
    .with_field(28.0, 5.0);

const PAPER_FOCUS: FocusRing = FocusRing::new(Color::rgba(0x9C, 0x5B, 0x28, 178))
    .with_width(2.0)
    .with_offset(1.0)
    .with_follows_shape(true);

static PAPER_LOOK: LiposLook = LiposLook {
    on_accent: Color::WHITE,
    raised: Color::rgb(0xFF, 0xFE, 0xFA),
    raised_hovered: Color::rgb(0xEC, 0xE7, 0xDC),
    border_hovered: Color::rgb(0xC2, 0xBA, 0xA8),
    mark_border: Color::rgb(0x7A, 0x74, 0x69),
    highlight: Color::TRANSPARENT,
    row_hovered: Color::rgb(0xEE, 0xEA, 0xDF),
    knob: Color::rgb(0x2B, 0x2B, 0x2A),
    thumb: Color::rgba(0x2B, 0x2B, 0x2A, 60),
};

/// Warm cream-paper theme combining Lipos's official `PAPER_THEME` colors with
/// `LiposLook` precision geometry and shadows.
pub struct DemenPaperTheme;

impl Theme for DemenPaperTheme {
    fn bg(&self) -> Color {
        PAPER_THEME.bg()
    }
    fn surface(&self) -> Color {
        Color::rgb(0xFA, 0xF8, 0xF3)
    }
    fn border(&self) -> Color {
        PAPER_THEME.border()
    }
    fn text_primary(&self) -> Color {
        PAPER_THEME.text_primary()
    }
    fn text_secondary(&self) -> Color {
        PAPER_THEME.text_secondary()
    }
    fn accent(&self) -> Color {
        PAPER_THEME.accent()
    }
    fn button_normal(&self) -> Color {
        Color::rgb(0xFC, 0xFA, 0xF5)
    }
    fn button_hovered(&self) -> Color {
        Color::rgb(0xEC, 0xE7, 0xDC)
    }
    fn button_pressed(&self) -> Color {
        Color::rgb(0xE1, 0xDB, 0xCE)
    }
    fn input_bg(&self) -> Color {
        PAPER_THEME.input_bg()
    }
    fn input_focused_bg(&self) -> Color {
        PAPER_THEME.input_focused_bg()
    }
    fn input_focused_border(&self) -> Color {
        PAPER_THEME.input_focused_border()
    }
    fn list_selected_bg(&self) -> Color {
        Color::rgb(0xF1, 0xE4, 0xD8)
    }
    fn list_selected_fg(&self) -> Color {
        PAPER_THEME.text_primary()
    }
    fn divider(&self) -> Color {
        Color::rgb(0xE3, 0xDE, 0xD2)
    }
    fn shape(&self) -> Shape {
        PAPER_SHAPE
    }
    fn metrics(&self) -> Metrics {
        PAPER_METRICS
    }
    fn state_layer(&self) -> StateLayer {
        StateLayer::DEFAULT.with_hover(10).with_pressed(20)
    }
    fn focus_ring(&self) -> FocusRing {
        PAPER_FOCUS
    }
    fn elevation(&self, level: Elevation) -> Option<BoxShadow> {
        match level {
            Elevation::Popup => Some(BoxShadow {
                color: Color::rgba(0x3A, 0x2E, 0x20, 42),
                blur: 18.0,
                offset_x: 0.0,
                offset_y: 6.0,
            }),
            Elevation::Dialog | _ => Some(BoxShadow {
                color: Color::rgba(0x3A, 0x2E, 0x20, 56),
                blur: 30.0,
                offset_x: 0.0,
                offset_y: 12.0,
            }),
        }
    }
    fn look(&self) -> &dyn Look {
        &PAPER_LOOK
    }
    fn badge_dirty(&self) -> Color {
        PAPER_THEME.badge_dirty()
    }
    fn badge_attention(&self) -> Color {
        PAPER_THEME.badge_attention()
    }
    fn badge_error(&self) -> Color {
        PAPER_THEME.badge_error()
    }
    fn badge_success(&self) -> Color {
        Color::rgb(0x2C, 0x74, 0x49)
    }
    fn link(&self) -> Color {
        PAPER_THEME.link()
    }
}

pub static DEMEN_PAPER_THEME: DemenPaperTheme = DemenPaperTheme;

/// Editorial warm paper `Design` for Demen.
pub struct DemenPaperDesign;

pub static DEMEN_PAPER_DESIGN: DemenPaperDesign = DemenPaperDesign;

impl Design for DemenPaperDesign {
    fn name(&self) -> &'static str {
        "Demen Paper"
    }

    fn theme(&self, _palette: SystemPalette) -> &'static dyn Theme {
        &DEMEN_PAPER_THEME
    }

    fn follows_system_accent(&self) -> bool {
        false
    }
}
