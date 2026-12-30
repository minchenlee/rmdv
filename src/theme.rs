use iced::Color;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    OneDark,
    OneLight,
    GitHubDark,
    GitHubLight,
    Solarized,
    SolarizedLight,
    GruvboxDark,
    Nord,
    Dracula,
    TokyoNight,
    MacLight,
    MacDark,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 12] = [
        ThemePreset::OneLight,
        ThemePreset::OneDark,
        ThemePreset::MacLight,
        ThemePreset::MacDark,
        ThemePreset::GitHubLight,
        ThemePreset::GitHubDark,
        ThemePreset::SolarizedLight,
        ThemePreset::Solarized,
        ThemePreset::GruvboxDark,
        ThemePreset::Nord,
        ThemePreset::Dracula,
        ThemePreset::TokyoNight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::OneDark => "One Dark",
            ThemePreset::OneLight => "One Light",
            ThemePreset::GitHubDark => "GitHub Dark",
            ThemePreset::GitHubLight => "GitHub Light",
            ThemePreset::Solarized => "Solarized Dark",
            ThemePreset::SolarizedLight => "Solarized Light",
            ThemePreset::GruvboxDark => "Gruvbox Dark",
            ThemePreset::Nord => "Nord",
            ThemePreset::Dracula => "Dracula",
            ThemePreset::TokyoNight => "Tokyo Night",
            ThemePreset::MacLight => "macOS Light",
            ThemePreset::MacDark => "macOS Dark",
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(
            self,
            ThemePreset::OneDark
                | ThemePreset::GitHubDark
                | ThemePreset::Solarized
                | ThemePreset::GruvboxDark
                | ThemePreset::Nord
                | ThemePreset::Dracula
                | ThemePreset::TokyoNight
                | ThemePreset::MacDark
        )
    }

    pub fn next(self) -> ThemePreset {
        let idx = ThemePreset::ALL
            .iter()
            .position(|t| *t == self)
            .unwrap_or(0);
        ThemePreset::ALL[(idx + 1) % ThemePreset::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub sidebar: Color,
    pub fg: Color,
    pub muted: Color,
    pub subtle: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub code_bg: Color,
    pub code_border: Color,
    pub rule: Color,
    pub selection: Color,
    pub match_bg: Color,
    pub match_current_bg: Color,
    pub scroller: Color,
    pub scroller_hover: Color,
    pub indent_guide: Color,
    pub tree_selected_bg: Color,
    pub tree_selected_border: Color,
    pub syntax: SyntaxPalette,
}

/// Per-theme syntax highlighting colors. Maps directly to `HlStyle` variants.
/// Upstream-accurate values pulled from each theme's canonical spec — see the
/// `// Source:` comment on each preset constant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxPalette {
    pub keyword: Color,
    pub type_: Color,
    pub function: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub operator: Color,
    pub constant: Color,
    pub variable: Color,
    pub punctuation: Color,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}
const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

impl SyntaxPalette {
    // Atom One Dark — atom/one-dark-syntax
    pub const ONE_DARK: SyntaxPalette = SyntaxPalette {
        keyword: rgb(198, 120, 221),
        type_: rgb(229, 192, 123),
        function: rgb(97, 175, 239),
        string: rgb(152, 195, 121),
        number: rgb(209, 154, 102),
        comment: rgb(92, 99, 112),
        operator: rgb(86, 182, 194),
        constant: rgb(209, 154, 102),
        variable: rgb(224, 108, 117),
        punctuation: rgb(171, 178, 191),
    };

    // Atom One Light — atom/one-light-syntax
    pub const ONE_LIGHT: SyntaxPalette = SyntaxPalette {
        keyword: rgb(166, 38, 164),
        type_: rgb(193, 132, 1),
        function: rgb(64, 120, 242),
        string: rgb(80, 161, 79),
        number: rgb(152, 104, 1),
        comment: rgb(160, 161, 167),
        operator: rgb(1, 132, 188),
        constant: rgb(152, 104, 1),
        variable: rgb(228, 86, 73),
        punctuation: rgb(56, 58, 66),
    };

    // GitHub Dark — primer/primitives
    pub const GITHUB_DARK: SyntaxPalette = SyntaxPalette {
        keyword: rgb(255, 123, 114),
        type_: rgb(255, 166, 87),
        function: rgb(210, 168, 255),
        string: rgb(165, 214, 255),
        number: rgb(121, 192, 255),
        comment: rgb(139, 148, 158),
        operator: rgb(255, 123, 114),
        constant: rgb(121, 192, 255),
        variable: rgb(255, 166, 87),
        punctuation: rgb(201, 209, 217),
    };

    // GitHub Light — primer/primitives
    pub const GITHUB_LIGHT: SyntaxPalette = SyntaxPalette {
        keyword: rgb(207, 34, 46),
        type_: rgb(149, 60, 0),
        function: rgb(130, 80, 223),
        string: rgb(10, 48, 105),
        number: rgb(5, 80, 174),
        comment: rgb(106, 115, 125),
        operator: rgb(207, 34, 46),
        constant: rgb(5, 80, 174),
        variable: rgb(149, 60, 0),
        punctuation: rgb(36, 41, 47),
    };

    // Solarized Dark — ethanschoonover/solarized
    pub const SOLARIZED_DARK: SyntaxPalette = SyntaxPalette {
        keyword: rgb(133, 153, 0),   // green
        type_: rgb(181, 137, 0),     // yellow
        function: rgb(38, 139, 210), // blue
        string: rgb(42, 161, 152),   // cyan
        number: rgb(211, 54, 130),   // magenta
        comment: rgb(88, 110, 117),  // base01
        operator: rgb(203, 75, 22),  // orange
        constant: rgb(211, 54, 130),
        variable: rgb(108, 113, 196), // violet
        punctuation: rgb(147, 161, 161),
    };

    // Solarized Light — ethanschoonover/solarized
    pub const SOLARIZED_LIGHT: SyntaxPalette = SyntaxPalette {
        keyword: rgb(133, 153, 0),
        type_: rgb(181, 137, 0),
        function: rgb(38, 139, 210),
        string: rgb(42, 161, 152),
        number: rgb(211, 54, 130),
        comment: rgb(147, 161, 161),
        operator: rgb(203, 75, 22),
        constant: rgb(211, 54, 130),
        variable: rgb(108, 113, 196),
        punctuation: rgb(101, 123, 131),
    };

    // Gruvbox Dark (medium) — morhetz/gruvbox
    pub const GRUVBOX_DARK: SyntaxPalette = SyntaxPalette {
        keyword: rgb(251, 73, 52),   // red
        type_: rgb(250, 189, 47),    // yellow
        function: rgb(184, 187, 38), // green
        string: rgb(184, 187, 38),
        number: rgb(211, 134, 155),  // purple
        comment: rgb(146, 131, 116), // gray
        operator: rgb(254, 128, 25), // orange
        constant: rgb(211, 134, 155),
        variable: rgb(131, 165, 152), // aqua
        punctuation: rgb(235, 219, 178),
    };

    // Nord — nordtheme/nord (nord7..nord15)
    pub const NORD: SyntaxPalette = SyntaxPalette {
        keyword: rgb(129, 161, 193),  // nord9
        type_: rgb(143, 188, 187),    // nord7
        function: rgb(136, 192, 208), // nord8
        string: rgb(163, 190, 140),   // nord14
        number: rgb(180, 142, 173),   // nord15
        comment: rgb(97, 110, 136),   // nord3 brightened
        operator: rgb(129, 161, 193),
        constant: rgb(180, 142, 173),
        variable: rgb(216, 222, 233), // nord4
        punctuation: rgb(216, 222, 233),
    };

    // Dracula — dracula/dracula-theme
    pub const DRACULA: SyntaxPalette = SyntaxPalette {
        keyword: rgb(255, 121, 198), // pink
        type_: rgb(139, 233, 253),   // cyan
        function: rgb(80, 250, 123), // green
        string: rgb(241, 250, 140),  // yellow
        number: rgb(189, 147, 249),  // purple
        comment: rgb(98, 114, 164),  // comment
        operator: rgb(255, 121, 198),
        constant: rgb(189, 147, 249),
        variable: rgb(248, 248, 242), // fg
        punctuation: rgb(248, 248, 242),
    };

    // Tokyo Night (Storm) — folke/tokyonight.nvim
    pub const TOKYO_NIGHT: SyntaxPalette = SyntaxPalette {
        keyword: rgb(187, 154, 247),  // purple
        type_: rgb(42, 195, 222),     // cyan1
        function: rgb(122, 162, 247), // blue
        string: rgb(158, 206, 106),   // green
        number: rgb(255, 158, 100),   // orange
        comment: rgb(86, 95, 137),    // comment
        operator: rgb(137, 221, 255), // cyan
        constant: rgb(255, 158, 100),
        variable: rgb(192, 202, 245), // fg
        punctuation: rgb(169, 177, 214),
    };

    // Xcode's default light and dark source colors
    pub const MAC_LIGHT: SyntaxPalette = SyntaxPalette {
        keyword: rgb(155, 35, 147),
        type_: rgb(57, 0, 160),
        function: rgb(50, 109, 116),
        string: rgb(196, 26, 22),
        number: rgb(28, 0, 207),
        comment: rgb(93, 108, 121),
        operator: rgb(38, 38, 38),
        constant: rgb(28, 0, 207),
        variable: rgb(15, 104, 160),
        punctuation: rgb(38, 38, 38),
    };

    pub const MAC_DARK: SyntaxPalette = SyntaxPalette {
        keyword: rgb(252, 95, 163),
        type_: rgb(208, 168, 255),
        function: rgb(103, 183, 164),
        string: rgb(252, 106, 93),
        number: rgb(208, 191, 105),
        comment: rgb(127, 140, 152),
        operator: rgb(221, 221, 221),
        constant: rgb(208, 191, 105),
        variable: rgb(65, 161, 192),
        punctuation: rgb(221, 221, 221),
    };
}

impl Palette {
    // Atom / Zed One Dark
    pub const ONE_DARK: Palette = Palette {
        bg: rgb(40, 44, 52),
        surface: rgb(33, 37, 43),
        surface_alt: rgb(47, 52, 61),
        sidebar: rgb(33, 37, 43),
        fg: rgb(220, 223, 228),
        muted: rgb(150, 156, 167),
        subtle: rgb(100, 106, 117),
        accent: rgb(229, 160, 107),
        accent_fg: rgb(26, 18, 12),
        code_bg: rgb(48, 51, 59),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(229, 160, 107, 0.35),
        match_bg: rgba(229, 192, 123, 0.45),
        match_current_bg: rgba(229, 130, 50, 0.85),
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.06),
        tree_selected_bg: rgba(229, 160, 107, 0.14),
        tree_selected_border: rgb(229, 160, 107),
        syntax: SyntaxPalette::ONE_DARK,
    };

    // Atom / Zed One Light
    pub const ONE_LIGHT: Palette = Palette {
        bg: rgb(250, 250, 250),
        surface: rgb(255, 255, 255),
        surface_alt: rgb(240, 240, 241),
        sidebar: rgb(242, 242, 243),
        fg: rgb(56, 58, 66),
        muted: rgb(112, 116, 124),
        subtle: rgb(160, 164, 172),
        accent: rgb(217, 119, 87),
        accent_fg: rgb(255, 255, 255),
        code_bg: rgb(241, 241, 241),       // bg + ink(0.035)
        code_border: rgba(0, 0, 0, 0.108), // hairline(0.08)
        rule: rgba(0, 0, 0, 0.08),
        selection: rgba(217, 119, 87, 0.24),
        match_bg: rgba(252, 207, 80, 0.65),
        match_current_bg: rgba(252, 130, 30, 0.90),
        scroller: rgba(0, 0, 0, 0.0),
        scroller_hover: rgba(0, 0, 0, 0.30),
        indent_guide: rgba(0, 0, 0, 0.08),
        tree_selected_bg: rgba(217, 119, 87, 0.10),
        tree_selected_border: rgb(217, 119, 87),
        syntax: SyntaxPalette::ONE_LIGHT,
    };

    // GitHub Dark
    pub const GITHUB_DARK: Palette = Palette {
        bg: rgb(13, 17, 23),
        surface: rgb(22, 27, 34),
        surface_alt: rgb(33, 38, 45),
        sidebar: rgb(13, 17, 23),
        fg: rgb(201, 209, 217),
        muted: rgb(139, 148, 158),
        subtle: rgb(110, 118, 129),
        accent: rgb(253, 140, 115),
        accent_fg: rgb(13, 17, 23),
        code_bg: rgb(21, 25, 31),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgb(48, 54, 61),
        selection: rgba(253, 140, 115, 0.35),
        match_bg: rgba(187, 128, 9, 0.45),
        match_current_bg: rgba(255, 140, 30, 0.85),
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgb(33, 38, 45),
        tree_selected_bg: rgba(253, 140, 115, 0.14),
        tree_selected_border: rgb(253, 140, 115),
        syntax: SyntaxPalette::GITHUB_DARK,
    };

    // GitHub Light
    pub const GITHUB_LIGHT: Palette = Palette {
        bg: rgb(255, 255, 255),
        surface: rgb(246, 248, 250),
        surface_alt: rgb(234, 238, 242),
        sidebar: rgb(246, 248, 250),
        fg: rgb(36, 41, 47),
        muted: rgb(101, 109, 118),
        subtle: rgb(140, 149, 159),
        accent: rgb(188, 76, 0),
        accent_fg: rgb(255, 255, 255),
        code_bg: rgb(246, 246, 246), // bg + ink(0.035)
        code_border: rgb(208, 215, 222),
        rule: rgb(208, 215, 222),
        selection: rgba(188, 76, 0, 0.24),
        match_bg: rgba(252, 207, 80, 0.65),
        match_current_bg: rgba(252, 130, 30, 0.90),
        scroller: rgba(0, 0, 0, 0.0),
        scroller_hover: rgba(0, 0, 0, 0.30),
        indent_guide: rgb(208, 215, 222),
        tree_selected_bg: rgba(188, 76, 0, 0.10),
        tree_selected_border: rgb(188, 76, 0),
        syntax: SyntaxPalette::GITHUB_LIGHT,
    };

    // Solarized Dark
    pub const SOLARIZED_DARK: Palette = Palette {
        bg: rgb(0, 43, 54),
        surface: rgb(7, 54, 66),
        surface_alt: rgb(20, 67, 79),
        sidebar: rgb(0, 38, 48),
        fg: rgb(147, 161, 161),
        muted: rgb(101, 123, 131),
        subtle: rgb(88, 110, 117),
        accent: rgb(203, 75, 22),
        accent_fg: rgb(253, 246, 227),
        code_bg: rgb(9, 50, 61),                // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(203, 75, 22, 0.35),
        match_bg: rgba(181, 137, 0, 0.55),
        match_current_bg: rgba(203, 75, 22, 0.90),
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.07),
        tree_selected_bg: rgba(203, 75, 22, 0.14),
        tree_selected_border: rgb(203, 75, 22),
        syntax: SyntaxPalette::SOLARIZED_DARK,
    };

    // Solarized Light
    pub const SOLARIZED_LIGHT: Palette = Palette {
        bg: rgb(253, 246, 227),
        surface: rgb(238, 232, 213),
        surface_alt: rgb(228, 222, 203),
        sidebar: rgb(245, 238, 219),
        // One tone darker than canonical (base01 / base00) so body and muted
        // text clear the 4.5 / 3.0 contrast floors on base3.
        fg: rgb(88, 110, 117),
        muted: rgb(101, 123, 131),
        subtle: rgb(147, 161, 161),
        accent: rgb(203, 75, 22),
        accent_fg: rgb(253, 246, 227),
        code_bg: rgb(244, 237, 219),       // bg + ink(0.035)
        code_border: rgba(0, 0, 0, 0.108), // hairline(0.08)
        rule: rgba(0, 0, 0, 0.10),
        selection: rgba(203, 75, 22, 0.24),
        match_bg: rgba(181, 137, 0, 0.45),
        match_current_bg: rgba(203, 75, 22, 0.85),
        scroller: rgba(0, 0, 0, 0.0),
        scroller_hover: rgba(0, 0, 0, 0.30),
        indent_guide: rgba(0, 0, 0, 0.08),
        tree_selected_bg: rgba(203, 75, 22, 0.10),
        tree_selected_border: rgb(203, 75, 22),
        syntax: SyntaxPalette::SOLARIZED_LIGHT,
    };

    // Gruvbox Dark (medium) — Source: github.com/morhetz/gruvbox
    pub const GRUVBOX_DARK: Palette = Palette {
        bg: rgb(40, 40, 40),          // bg0
        surface: rgb(50, 48, 47),     // bg1
        surface_alt: rgb(60, 56, 54), // bg2
        sidebar: rgb(32, 32, 32),     // bg0_h
        fg: rgb(235, 219, 178),       // fg1
        muted: rgb(168, 153, 132),    // fg4
        subtle: rgb(124, 111, 100),   // gray
        accent: rgb(254, 128, 25),    // orange bright
        accent_fg: rgb(29, 32, 33),
        code_bg: rgb(48, 48, 48),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(254, 128, 25, 0.35),
        match_bg: rgba(250, 189, 47, 0.45),
        match_current_bg: rgba(254, 128, 25, 0.85),
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.06),
        tree_selected_bg: rgba(254, 128, 25, 0.14),
        tree_selected_border: rgb(254, 128, 25),
        syntax: SyntaxPalette::GRUVBOX_DARK,
    };

    // Nord — Source: github.com/nordtheme/nord
    pub const NORD: Palette = Palette {
        bg: rgb(46, 52, 64),          // nord0
        surface: rgb(59, 66, 82),     // nord1
        surface_alt: rgb(67, 76, 94), // nord2
        sidebar: rgb(40, 46, 57),
        fg: rgb(216, 222, 233), // nord4
        muted: rgb(136, 146, 168),
        subtle: rgb(97, 110, 136),  // nord3 brightened
        accent: rgb(136, 192, 208), // nord8
        accent_fg: rgb(46, 52, 64),
        code_bg: rgb(53, 59, 71),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(136, 192, 208, 0.35),
        match_bg: rgba(235, 203, 139, 0.45),         // nord13
        match_current_bg: rgba(208, 135, 112, 0.85), // nord12
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.06),
        tree_selected_bg: rgba(136, 192, 208, 0.14),
        tree_selected_border: rgb(136, 192, 208),
        syntax: SyntaxPalette::NORD,
    };

    // Dracula — Source: github.com/dracula/dracula-theme
    pub const DRACULA: Palette = Palette {
        bg: rgb(40, 42, 54),      // background
        surface: rgb(68, 71, 90), // current line
        surface_alt: rgb(80, 84, 105),
        sidebar: rgb(33, 34, 44),
        fg: rgb(248, 248, 242), // foreground
        muted: rgb(149, 154, 184),
        subtle: rgb(98, 114, 164),  // comment
        accent: rgb(189, 147, 249), // purple
        accent_fg: rgb(40, 42, 54),
        code_bg: rgb(48, 49, 61),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(189, 147, 249, 0.35),
        match_bg: rgba(241, 250, 140, 0.45),
        match_current_bg: rgba(255, 184, 108, 0.85), // orange
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.06),
        tree_selected_bg: rgba(189, 147, 249, 0.14),
        tree_selected_border: rgb(189, 147, 249),
        syntax: SyntaxPalette::DRACULA,
    };

    // Tokyo Night (Storm) — Source: github.com/folke/tokyonight.nvim
    pub const TOKYO_NIGHT: Palette = Palette {
        bg: rgb(36, 40, 59),      // bg
        surface: rgb(41, 46, 66), // bg_highlight
        surface_alt: rgb(52, 59, 88),
        sidebar: rgb(31, 35, 53),   // bg_dark
        fg: rgb(192, 202, 245),     // fg
        muted: rgb(154, 165, 206),  // fg_dark
        subtle: rgb(86, 95, 137),   // comment
        accent: rgb(122, 162, 247), // blue
        accent_fg: rgb(36, 40, 59),
        code_bg: rgb(44, 48, 66),               // bg + ink(0.035)
        code_border: rgba(255, 255, 255, 0.08), // hairline(0.08)
        rule: rgba(255, 255, 255, 0.07),
        selection: rgba(122, 162, 247, 0.35),
        match_bg: rgba(224, 175, 104, 0.45),         // yellow
        match_current_bg: rgba(255, 158, 100, 0.85), // orange
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.06),
        tree_selected_bg: rgba(122, 162, 247, 0.14),
        tree_selected_border: rgb(122, 162, 247),
        syntax: SyntaxPalette::TOKYO_NIGHT,
    };

    // The system's own light colors: text, label, and separator tones as on
    // white document windows. The accent follows System Settings.
    pub const MAC_LIGHT: Palette = Palette {
        bg: rgb(255, 255, 255),
        surface: rgb(255, 255, 255),
        surface_alt: rgb(240, 240, 243),
        sidebar: rgb(243, 243, 246),
        fg: rgb(38, 38, 38),
        muted: rgb(108, 108, 112),
        subtle: rgb(154, 154, 160),
        accent: rgb(0, 122, 255),
        accent_fg: rgb(255, 255, 255),
        code_bg: rgb(246, 246, 246),
        code_border: rgba(0, 0, 0, 0.108),
        rule: rgba(0, 0, 0, 0.10),
        selection: rgba(0, 122, 255, 0.24),
        match_bg: rgba(255, 214, 10, 0.55),
        match_current_bg: rgba(255, 149, 0, 0.85),
        scroller: rgba(0, 0, 0, 0.0),
        scroller_hover: rgba(0, 0, 0, 0.30),
        indent_guide: rgba(0, 0, 0, 0.08),
        tree_selected_bg: rgba(0, 122, 255, 0.10),
        tree_selected_border: rgb(0, 122, 255),
        syntax: SyntaxPalette::MAC_LIGHT,
    };

    // The system's own dark colors, with the sidebar a step above the document
    // as in macOS apps. The accent follows System Settings.
    pub const MAC_DARK: Palette = Palette {
        bg: rgb(30, 30, 30),
        surface: rgb(36, 36, 38),
        surface_alt: rgb(50, 50, 52),
        sidebar: rgb(40, 40, 42),
        fg: rgb(221, 221, 221),
        muted: rgb(154, 154, 160),
        subtle: rgb(110, 110, 115),
        accent: rgb(10, 132, 255),
        accent_fg: rgb(255, 255, 255),
        code_bg: rgb(38, 38, 38),
        code_border: rgba(255, 255, 255, 0.08),
        rule: rgba(255, 255, 255, 0.10),
        selection: rgba(10, 132, 255, 0.35),
        match_bg: rgba(255, 214, 10, 0.40),
        match_current_bg: rgba(255, 159, 10, 0.85),
        scroller: rgba(255, 255, 255, 0.0),
        scroller_hover: rgba(255, 255, 255, 0.22),
        indent_guide: rgba(255, 255, 255, 0.07),
        tree_selected_bg: rgba(10, 132, 255, 0.18),
        tree_selected_border: rgb(10, 132, 255),
        syntax: SyntaxPalette::MAC_DARK,
    };
}

/// Saturation scale of the Soft syntax option, after zeron's muted tones.
const SOFT_SATURATION: f32 = 0.72;

impl SyntaxPalette {
    /// The opt-in Soft variant: every hue is desaturated, and variables,
    /// operators, and punctuation take the text color so fewer tones compete
    /// with the code. The upstream presets themselves stay untouched.
    pub fn softened(self, fg: Color) -> SyntaxPalette {
        let soft = |c| desaturate(c, SOFT_SATURATION);
        SyntaxPalette {
            keyword: soft(self.keyword),
            type_: soft(self.type_),
            function: soft(self.function),
            string: soft(self.string),
            number: soft(self.number),
            comment: soft(self.comment),
            operator: fg,
            constant: soft(self.constant),
            variable: fg,
            punctuation: fg,
        }
    }
}

/// Scales HSL saturation by `factor`, keeping hue, lightness, and alpha.
fn desaturate(c: Color, factor: f32) -> Color {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let l = (max + min) / 2.0;
    // In HSL every channel sits `(channel - l)` away from the lightness axis,
    // and that distance is proportional to saturation.
    let scale = |v: f32| l + (v - l) * factor;
    Color::from_rgba(scale(c.r), scale(c.g), scale(c.b), c.a)
}

/// In light themes a 1px line reads weaker than the same alpha on a dark
/// ground, so hairlines are scaled up there.
const HAIRLINE_LIGHT_SCALE: f32 = 1.35;

/// Overlay colors derived from `bg`, after zeron's ink/hairline/wash helpers.
/// Callers write the alpha for a dark theme; light themes flip the tint. Dark
/// or light is read from `bg` so custom themes need no extra flag.
impl Palette {
    /// This palette with the Soft syntax option applied when `soft` is set.
    pub fn with_soft_syntax(self, soft: bool) -> Palette {
        if soft {
            Palette {
                syntax: self.syntax.softened(self.fg),
                ..self
            }
        } else {
            self
        }
    }

    pub fn is_dark(&self) -> bool {
        relative_luminance(self.bg) < 0.18
    }

    /// The macOS themes with the system's accent color; other themes keep
    /// their own. Links stay readable whatever the accent is.
    pub fn with_system_accent(self, accent: Option<Color>) -> Palette {
        let (Some(accent), true) = (
            accent,
            self == Palette::MAC_LIGHT || self == Palette::MAC_DARK,
        ) else {
            return self;
        };
        let accent = legible(accent, &[self.bg, self.sidebar], 3.0);
        let accent_fg = if contrast_ratio(Color::WHITE, accent) >= 3.0 {
            Color::WHITE
        } else {
            Color::BLACK
        };
        let tint = |color: Color| Color {
            a: color.a,
            ..accent
        };
        Palette {
            accent,
            accent_fg,
            selection: tint(self.selection),
            tree_selected_bg: tint(self.tree_selected_bg),
            tree_selected_border: accent,
            ..self
        }
    }

    /// The palette under Accessibility → Increase contrast: secondary text
    /// reads like body text and every line is drawn firmly.
    pub fn with_increased_contrast(self, increase: bool) -> Palette {
        if !increase {
            return self;
        }
        let grounds = [self.bg, self.sidebar, self.code_bg];
        let line = self.ink(0.45);
        Palette {
            fg: legible(self.fg, &grounds, 10.0),
            muted: legible(self.muted, &grounds, 7.0),
            subtle: legible(self.subtle, &grounds, 4.5),
            accent: legible(self.accent, &grounds, 4.5),
            code_border: line,
            rule: line,
            indent_guide: self.ink(0.25),
            scroller_hover: self.ink(0.6),
            ..self
        }
    }

    /// The window chrome while another window has the keys: the selection
    /// loses its accent and the text steps back.
    pub fn inactive(self) -> Palette {
        Palette {
            tree_selected_bg: self.hover(),
            tree_selected_border: self.border_strong(),
            muted: mix(self.muted, self.sidebar, 0.25),
            subtle: mix(self.subtle, self.sidebar, 0.25),
            ..self
        }
    }

    /// Neutral tint: white over dark backgrounds, black over light ones.
    pub fn ink(&self, alpha: f32) -> Color {
        if self.is_dark() {
            Color::from_rgba(1.0, 1.0, 1.0, alpha)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, alpha)
        }
    }

    /// 1px border color.
    pub fn hairline(&self, alpha: f32) -> Color {
        if self.is_dark() {
            self.ink(alpha)
        } else {
            self.ink((alpha * HAIRLINE_LIGHT_SCALE).min(0.5))
        }
    }

    /// Fill close to the text tone, for hover, active, and selected states.
    pub fn wash(&self, alpha: f32) -> Color {
        if self.is_dark() {
            Color::from_rgba(0.92, 0.92, 0.92, alpha)
        } else {
            Color::from_rgba(0.10, 0.10, 0.10, alpha)
        }
    }

    /// Fill behind a hovered control or row.
    pub fn hover(&self) -> Color {
        self.wash(if self.is_dark() { 0.11 } else { 0.06 })
    }

    /// Fill behind a pressed control.
    pub fn active(&self) -> Color {
        self.wash(if self.is_dark() { 0.16 } else { 0.10 })
    }

    /// Opaque fill of floating layers (dialogs, cards, toasts, tooltips): a
    /// step lighter than the content. Light themes lift only slightly and
    /// rely on the hairline and shadow to separate the layer.
    pub fn popover(&self) -> Color {
        if self.is_dark() {
            mix(self.bg, Color::WHITE, 0.05)
        } else {
            mix(self.bg, Color::WHITE, 0.6)
        }
    }

    /// Tint behind a link under the pointer: the link color, faint.
    pub fn link_hover(&self) -> Color {
        Color {
            a: if self.is_dark() { 0.16 } else { 0.12 },
            ..self.accent
        }
    }

    /// The bar beside text that is new since it was last read.
    pub fn added(&self) -> Color {
        let green = if self.is_dark() {
            rgb(63, 185, 80)
        } else {
            rgb(26, 127, 55)
        };
        legible(green, &[self.bg, self.popover()], 3.0)
    }

    /// The mark where text was removed.
    pub fn removed(&self) -> Color {
        let red = if self.is_dark() {
            rgb(248, 81, 73)
        } else {
            rgb(207, 34, 46)
        };
        legible(red, &[self.bg, self.popover()], 3.0)
    }

    /// Fill behind new words in the document.
    pub fn added_tint(&self) -> Color {
        self.change_tint(self.added(), self.bg)
    }

    /// Fill behind removed words, on a floating card.
    pub fn removed_tint(&self) -> Color {
        self.change_tint(self.removed(), self.popover())
    }

    /// `color` as thin as the text over it needs.
    fn change_tint(&self, color: Color, ground: Color) -> Color {
        let readable = contrast_ratio(self.fg, ground).min(4.5) * 0.95;
        let mut a = if self.is_dark() { 0.24 } else { 0.16 };
        while a > 0.08 && contrast_ratio(self.fg, mix(ground, color, a)) < readable {
            a -= 0.01;
        }
        Color { a, ..color }
    }

    /// Fill of keycaps and static chips.
    pub fn chip(&self) -> Color {
        self.ink(0.06)
    }

    /// Opaque fill of a segmented control's selected option.
    pub fn thumb(&self) -> Color {
        if self.is_dark() {
            mix(self.bg, Color::WHITE, 0.16)
        } else {
            mix(self.bg, Color::WHITE, 0.9)
        }
    }

    /// Line around a segmented control. Nothing is filled inside it, so it is
    /// stronger than other control borders.
    pub fn segment_outline(&self) -> Color {
        self.ink(if self.is_dark() { 0.24 } else { 0.22 })
    }

    /// Fill of text inputs: a faint lift in dark themes, white in light ones.
    pub fn field(&self) -> Color {
        if self.is_dark() {
            self.ink(0.03)
        } else {
            Color::WHITE
        }
    }

    /// Border of chrome controls and framed surfaces.
    pub fn border(&self) -> Color {
        self.hairline(0.08)
    }

    /// Border that must stay visible, such as a focused or framed overlay.
    pub fn border_strong(&self) -> Color {
        self.hairline(0.14)
    }

    /// Solid opaque fill of floating menus (context menu, `/` menu, selection
    /// toolbar, Turn into, link editor), matching `popover`.
    pub fn floating_menu_bg(&self) -> Color {
        self.popover()
    }

    /// Primary text color inside opaque floating menus.
    pub fn floating_menu_fg(&self) -> Color {
        self.fg
    }

    /// Muted hint color inside opaque floating menus: nudged toward
    /// `floating_menu_fg` so hints meet >= 3.0 contrast on `popover`.
    pub fn floating_menu_muted(&self) -> Color {
        mix(self.muted, self.floating_menu_fg(), 0.36)
    }
}

/// Linear blend from `a` toward `b`; `t` = 0 keeps `a`. The result is opaque.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// `color`, moved toward black or white just far enough to reach the contrast
/// `floor` on every one of `grounds`. A color that already does is unchanged.
pub fn legible(color: Color, grounds: &[Color], floor: f32) -> Color {
    let worst = |c: Color| {
        grounds
            .iter()
            .map(|ground| contrast_ratio(c, *ground))
            .fold(f32::INFINITY, f32::min)
    };
    if worst(color) >= floor {
        return color;
    }
    let pole = if worst(Color::WHITE) >= worst(Color::BLACK) {
        Color::WHITE
    } else {
        Color::BLACK
    };
    (1..=20)
        .map(|step| mix(color, pole, step as f32 * 0.05))
        .find(|c| worst(*c) >= floor)
        .unwrap_or(pole)
}

/// WCAG 2 relative luminance of the color's RGB channels; alpha is ignored.
pub fn relative_luminance(c: Color) -> f32 {
    fn channel(v: f32) -> f32 {
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// WCAG 2 contrast ratio between two opaque colors, from 1.0 to 21.0.
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Reading column cap for the main document area at the default 16 px body
/// size: 52 em, a little wider than Notion's 720 px page.
pub const READING_MAX_PX: f32 = 832.0;

/// Heading line height. Fixed: the Line spacing setting changes body text only.
pub const HEADING_LINE_HEIGHT: f32 = 1.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    pub body_size: f32,
    /// Body line height, relative to the font size.
    pub line_height: f32,
    pub measure_ch: u32,
    pub h1_size: f32,
    pub h2_size: f32,
    pub h3_size: f32,
    pub h4_size: f32,
    pub h5_size: f32,
    pub h6_size: f32,
    pub code_size: f32,
}

impl Typography {
    /// Notion-like reading defaults: 16 px body at line height 1.5, headings
    /// at 1.875 / 1.5 / 1.25 / 1.15 em, inline code at 85 %.
    pub const DEFAULT: Typography = Typography {
        body_size: 16.0,
        line_height: 1.5,
        measure_ch: 74,
        h1_size: 30.0,
        h2_size: 24.0,
        h3_size: 20.0,
        h4_size: 18.4,
        h5_size: 16.0,
        h6_size: 15.0,
        code_size: 13.6,
    };

    /// All font sizes multiplied by `factor`. line_height and measure_ch
    /// (ratios, not point sizes) are left untouched.
    pub fn scaled(self, factor: f32) -> Typography {
        Typography {
            body_size: self.body_size * factor,
            h1_size: self.h1_size * factor,
            h2_size: self.h2_size * factor,
            h3_size: self.h3_size * factor,
            h4_size: self.h4_size * factor,
            h5_size: self.h5_size * factor,
            h6_size: self.h6_size * factor,
            code_size: self.code_size * factor,
            ..self
        }
    }

    /// The body line height multiplied by the user's Line spacing setting.
    pub fn with_line_spacing(self, spacing: LineSpacing) -> Typography {
        Typography {
            line_height: self.line_height * spacing.multiplier(),
            ..self
        }
    }

    pub fn heading_size(&self, level: u8) -> f32 {
        match level {
            1 => self.h1_size,
            2 => self.h2_size,
            3 => self.h3_size,
            4 => self.h4_size,
            5 => self.h5_size,
            _ => self.h6_size,
        }
    }

    /// Extra space above a heading, in the heading's own em (Notion: H1
    /// 1.08 em, H2 1.1 em, smaller headings 1 em).
    pub fn heading_space_above(&self, level: u8) -> f32 {
        let em = match level {
            1 => 1.08,
            2 => 1.1,
            _ => 1.0,
        };
        self.heading_size(level) * em
    }
}

/// The Line spacing setting: a multiplier on the theme's body line height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineSpacing {
    Compact,
    #[default]
    Default,
    Relaxed,
}

impl LineSpacing {
    pub const ALL: [LineSpacing; 3] = [
        LineSpacing::Compact,
        LineSpacing::Default,
        LineSpacing::Relaxed,
    ];

    pub fn multiplier(self) -> f32 {
        match self {
            LineSpacing::Compact => 0.9,
            LineSpacing::Default => 1.0,
            LineSpacing::Relaxed => 1.15,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LineSpacing::Compact => "Compact",
            LineSpacing::Default => "Default",
            LineSpacing::Relaxed => "Relaxed",
        }
    }

    /// One step toward Relaxed (`dir` > 0) or Compact, without wrapping.
    pub fn step(self, dir: i32) -> LineSpacing {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(1) as i32;
        Self::ALL[(i + dir.signum()).clamp(0, 2) as usize]
    }
}

/// The Reading width setting: the reading column's cap in ems of the body
/// size, so a font zoom keeps the characters per line. Default is
/// `READING_MAX_PX` at the default 16 px body size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingWidth {
    Narrow,
    #[default]
    Default,
    Wide,
    Full,
}

impl ReadingWidth {
    pub const ALL: [ReadingWidth; 4] = [
        ReadingWidth::Narrow,
        ReadingWidth::Default,
        ReadingWidth::Wide,
        ReadingWidth::Full,
    ];

    /// The column cap in ems; `None` fills the reader.
    pub fn ems(self) -> Option<f32> {
        match self {
            ReadingWidth::Narrow => Some(38.0),
            ReadingWidth::Default => Some(READING_MAX_PX / 16.0),
            ReadingWidth::Wide => Some(60.0),
            ReadingWidth::Full => None,
        }
    }

    /// The column cap in pixels at `body_size`.
    pub fn max_width(self, body_size: f32) -> f32 {
        self.ems().map_or(f32::INFINITY, |ems| ems * body_size)
    }

    pub fn label(self) -> &'static str {
        match self {
            ReadingWidth::Narrow => "Narrow",
            ReadingWidth::Default => "Default",
            ReadingWidth::Wide => "Wide",
            ReadingWidth::Full => "Full",
        }
    }

    /// One step toward Full (`dir` > 0) or Narrow, without wrapping.
    pub fn step(self, dir: i32) -> ReadingWidth {
        let i = Self::ALL.iter().position(|w| *w == self).unwrap_or(1) as i32;
        Self::ALL[(i + dir.signum()).clamp(0, 3) as usize]
    }
}

/// Corner radii shared by the app chrome and the renderer: one ladder of
/// 6 / 10 / 16 plus a glyph-sized step, a table step, and fully rounded ends.
/// Call sites name a step, so a visual pass retunes radii here in one place.
pub mod radius {
    /// Highlighted text: search hits and `==marks==`.
    pub const MARK: f32 = 3.0;
    /// Inline code, keycaps, and other glyph-sized chips.
    pub const XS: f32 = 4.0;
    /// Controls and list rows.
    pub const SM: f32 = 6.0;
    /// Code blocks, toasts, popovers, and floating islands.
    pub const MD: f32 = 10.0;
    /// Markdown table frames: a little softer than code blocks.
    pub const TABLE: f32 = 12.0;
    /// Dialogs, pickers, centered cards, and the shortcuts sheet.
    pub const LG: f32 = 16.0;
    /// Fully rounded ends for chips, capsule buttons, segmented controls, and
    /// scrollbar thumbs.
    pub const PILL: f32 = 999.0;
}

/// Drop shadows by elevation, plus the scrim drawn behind modal overlays.
pub mod shadow {
    use iced::{Color, Shadow, Vector};

    const fn drop(alpha: f32, y: f32, blur: f32) -> Shadow {
        Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, alpha),
            offset: Vector::new(0.0, y),
            blur_radius: blur,
        }
    }

    /// The raised option of a segmented control.
    pub const THUMB: Shadow = drop(0.10, 1.0, 2.0);
    /// Floating keyboard hints.
    pub const HINT: Shadow = drop(0.22, 5.0, 14.0);
    /// Centered cards such as an open error.
    pub const CARD: Shadow = drop(0.10, 6.0, 28.0);
    /// Framed overlays: command palette and pickers.
    pub const DIALOG: Shadow = drop(0.22, 10.0, 40.0);
    /// The shortcuts sheet, the highest surface.
    pub const SHEET: Shadow = drop(0.24, 12.0, 48.0);
    /// Context menus: a small surface right under the pointer.
    pub const MENU: Shadow = drop(0.26, 6.0, 20.0);
    /// Dims the document behind a modal overlay.
    pub const SCRIM: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.18);
    /// The inner shade at a side where a wide table has more to scroll to.
    pub const OVERFLOW_EDGE: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.12);
}

pub fn palette_for(preset: ThemePreset) -> Palette {
    match preset {
        ThemePreset::OneDark => Palette::ONE_DARK,
        ThemePreset::OneLight => Palette::ONE_LIGHT,
        ThemePreset::GitHubDark => Palette::GITHUB_DARK,
        ThemePreset::GitHubLight => Palette::GITHUB_LIGHT,
        ThemePreset::Solarized => Palette::SOLARIZED_DARK,
        ThemePreset::SolarizedLight => Palette::SOLARIZED_LIGHT,
        ThemePreset::GruvboxDark => Palette::GRUVBOX_DARK,
        ThemePreset::Nord => Palette::NORD,
        ThemePreset::Dracula => Palette::DRACULA,
        ThemePreset::TokyoNight => Palette::TOKYO_NIGHT,
        ThemePreset::MacLight => Palette::MAC_LIGHT,
        ThemePreset::MacDark => Palette::MAC_DARK,
    }
}

pub fn resolve_mode(mode: ThemeMode) -> ThemePreset {
    match mode {
        ThemeMode::Light => ThemePreset::OneLight,
        ThemeMode::Dark => ThemePreset::OneDark,
        ThemeMode::System => system_preset(crate::system_look::current().dark),
    }
}

/// The theme for a light or dark system when none was picked for it.
pub fn system_preset(dark: bool) -> ThemePreset {
    if dark {
        ThemePreset::OneDark
    } else {
        ThemePreset::OneLight
    }
}

pub fn resolve(mode: ThemeMode) -> Palette {
    palette_for(resolve_mode(mode))
}

/// Identifies the currently active theme: a built-in preset or a custom theme
/// loaded from the themes directory keyed by its slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeId {
    Preset(ThemePreset),
    Custom(String),
}

impl ThemeId {
    pub fn preset(self) -> Option<ThemePreset> {
        match self {
            ThemeId::Preset(p) => Some(p),
            _ => None,
        }
    }

    pub fn slug(&self) -> String {
        match self {
            ThemeId::Preset(p) => preset_slug(*p).to_string(),
            ThemeId::Custom(s) => s.clone(),
        }
    }
}

pub fn preset_slug(p: ThemePreset) -> &'static str {
    match p {
        ThemePreset::OneDark => "one-dark",
        ThemePreset::OneLight => "one-light",
        ThemePreset::GitHubDark => "github-dark",
        ThemePreset::GitHubLight => "github-light",
        ThemePreset::Solarized => "solarized-dark",
        ThemePreset::SolarizedLight => "solarized-light",
        ThemePreset::GruvboxDark => "gruvbox-dark",
        ThemePreset::Nord => "nord",
        ThemePreset::Dracula => "dracula",
        ThemePreset::TokyoNight => "tokyo-night",
        ThemePreset::MacLight => "macos-light",
        ThemePreset::MacDark => "macos-dark",
    }
}

pub fn preset_by_slug(slug: &str) -> Option<ThemePreset> {
    ThemePreset::ALL
        .iter()
        .copied()
        .find(|p| preset_slug(*p) == slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_direction_follows_background_luminance() {
        for preset in ThemePreset::ALL.iter().copied() {
            let pal = palette_for(preset);
            assert_eq!(pal.is_dark(), preset.is_dark(), "{preset:?}");
            let ink = pal.ink(0.1);
            let expected = if preset.is_dark() { 1.0 } else { 0.0 };
            assert_eq!((ink.r, ink.g, ink.b), (expected, expected, expected));
        }
    }

    #[test]
    fn hairlines_are_stronger_on_light_backgrounds() {
        let dark = palette_for(ThemePreset::OneDark);
        let light = palette_for(ThemePreset::OneLight);
        assert_eq!(dark.hairline(0.08).a, 0.08);
        assert!((light.hairline(0.08).a - 0.108).abs() < 1e-6);
        assert_eq!(light.hairline(0.9).a, 0.5);
    }

    #[test]
    fn hover_and_active_are_ordered() {
        for preset in ThemePreset::ALL.iter().copied() {
            let pal = palette_for(preset);
            assert!(pal.hover().a < pal.active().a, "{preset:?}");
            assert!(pal.border().a < pal.border_strong().a, "{preset:?}");
        }
    }

    #[test]
    fn floating_layers_rise_above_content() {
        for preset in ThemePreset::ALL.iter().copied() {
            let pal = palette_for(preset);
            let (pop, bg) = (
                relative_luminance(pal.popover()),
                relative_luminance(pal.bg),
            );
            // A pure-white light background has no room to rise.
            assert!(pop > bg || (bg >= 1.0 && pop >= bg), "{preset:?}");
        }
    }

    #[test]
    fn every_preset_meets_the_contrast_floors() {
        for preset in ThemePreset::ALL.iter().copied() {
            let pal = palette_for(preset);
            for (name, ground) in [
                ("bg", pal.bg),
                ("sidebar", pal.sidebar),
                ("code_bg", pal.code_bg),
                ("popover", pal.popover()),
            ] {
                let ratio = contrast_ratio(pal.fg, ground);
                assert!(ratio >= 4.5, "{preset:?} fg/{name} = {ratio:.2}");
            }
            for (name, ground) in [("bg", pal.bg), ("sidebar", pal.sidebar)] {
                let ratio = contrast_ratio(pal.muted, ground);
                assert!(ratio >= 3.0, "{preset:?} muted/{name} = {ratio:.2}");
            }
            let ratio = contrast_ratio(pal.accent_fg, pal.accent);
            assert!(ratio >= 3.0, "{preset:?} accent_fg/accent = {ratio:.2}");

            // Floating menu text & hints over solid popover background.
            let menu_bg = pal.floating_menu_bg();
            assert_eq!(menu_bg, pal.popover(), "{preset:?}");
            assert!((menu_bg.a - 1.0).abs() < 1e-6, "{preset:?}");
            let fg_ratio = contrast_ratio(pal.floating_menu_fg(), menu_bg);
            assert!(
                fg_ratio >= 4.5,
                "{preset:?} floating_menu fg/popover = {fg_ratio:.2}"
            );
            let hint_ratio = contrast_ratio(pal.floating_menu_muted(), menu_bg);
            assert!(
                hint_ratio >= 3.0,
                "{preset:?} floating_menu muted/popover = {hint_ratio:.2}"
            );
        }
    }

    #[test]
    fn change_marks_stand_out_and_text_over_them_stays_readable() {
        let presets = ThemePreset::ALL.iter().map(|p| palette_for(*p));
        let bundled = crate::theme_load::bundled().iter().map(|t| t.palette);
        for pal in presets.chain(bundled) {
            for color in [pal.added(), pal.removed()] {
                assert!(contrast_ratio(color, pal.bg) >= 3.0, "{pal:?}");
                assert!(contrast_ratio(color, pal.popover()) >= 3.0, "{pal:?}");
            }
            for (tint, ground) in [
                (pal.added_tint(), pal.bg),
                (pal.removed_tint(), pal.popover()),
            ] {
                let filled = mix(ground, tint, tint.a);
                let plain = contrast_ratio(pal.fg, ground);
                let over = contrast_ratio(pal.fg, filled);
                assert!(over >= plain.min(4.5) * 0.95, "{over} {plain} {pal:?}");
                let shift = (filled.r - ground.r).abs() + (filled.g - ground.g).abs();
                assert!(shift >= 0.05, "{tint:?} can't be seen: {pal:?}");
            }
        }
    }

    #[test]
    fn increased_contrast_lifts_every_preset() {
        for preset in ThemePreset::ALL {
            let pal = palette_for(preset);
            assert_eq!(pal.with_increased_contrast(false), pal);
            let strong = pal.with_increased_contrast(true);
            for ground in [pal.bg, pal.sidebar, pal.code_bg] {
                for (name, color, floor) in [
                    ("fg", strong.fg, 10.0),
                    ("muted", strong.muted, 7.0),
                    ("subtle", strong.subtle, 4.5),
                    ("accent", strong.accent, 4.5),
                ] {
                    let ratio = contrast_ratio(color, ground);
                    assert!(ratio >= floor, "{preset:?} {name} = {ratio:.2}");
                }
            }
            assert!(strong.rule.a > pal.rule.a || pal.rule.a == 1.0);
        }
    }

    #[test]
    fn only_the_macos_themes_take_the_system_accent() {
        let yellow = Color::from_rgb(1.0, 0.8, 0.0);
        for preset in ThemePreset::ALL {
            let pal = palette_for(preset);
            assert_eq!(pal.with_system_accent(None), pal);
            let tinted = pal.with_system_accent(Some(yellow));
            if !matches!(preset, ThemePreset::MacLight | ThemePreset::MacDark) {
                assert_eq!(tinted, pal, "{preset:?} keeps its own accent");
                continue;
            }
            assert_ne!(tinted.accent, pal.accent);
            // A bright accent is darkened until links read on white.
            assert!(contrast_ratio(tinted.accent, tinted.bg) >= 3.0);
            assert!(contrast_ratio(tinted.accent_fg, tinted.accent) >= 3.0);
            assert_eq!(tinted.selection.a, pal.selection.a);
        }
    }

    #[test]
    fn an_inactive_window_drops_the_accent_from_its_selection() {
        for preset in ThemePreset::ALL {
            let pal = palette_for(preset);
            let inactive = pal.inactive();
            let c = inactive.tree_selected_bg;
            assert_eq!((c.r, c.g), (c.g, c.b), "{preset:?}: a neutral fill");
            assert!(
                contrast_ratio(inactive.muted, pal.sidebar)
                    < contrast_ratio(pal.muted, pal.sidebar)
            );
            assert_eq!(inactive.fg, pal.fg);
        }
    }

    #[test]
    fn light_presets_avoid_maximum_contrast_text() {
        for preset in ThemePreset::ALL.iter().copied().filter(|p| !p.is_dark()) {
            let pal = palette_for(preset);
            let ratio = contrast_ratio(pal.fg, pal.bg);
            assert!(ratio <= 17.0, "{preset:?} fg/bg = {ratio:.2}");
        }
    }

    #[test]
    fn soft_syntax_desaturates_hues_and_keeps_presets_untouched() {
        for preset in ThemePreset::ALL.iter().copied() {
            let pal = palette_for(preset);
            let soft = pal.with_soft_syntax(true);
            assert_eq!(pal.with_soft_syntax(false), pal);
            assert_eq!(soft.syntax.variable, pal.fg);
            assert_eq!(soft.syntax.operator, pal.fg);
            assert_eq!(soft.syntax.punctuation, pal.fg);
            let spread = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            assert!(spread(soft.syntax.keyword) <= spread(pal.syntax.keyword));
            assert_eq!(soft.bg, pal.bg);
        }
        let grey = Color::from_rgb(0.4, 0.4, 0.4);
        assert_eq!(desaturate(grey, SOFT_SATURATION), grey);
    }

    #[test]
    fn contrast_ratio_matches_wcag_reference_values() {
        assert!((contrast_ratio(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-3);
        assert!((contrast_ratio(Color::WHITE, Color::WHITE) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn default_typography_follows_notion_reading_values() {
        let t = Typography::DEFAULT;
        assert_eq!(t.body_size, 16.0);
        assert_eq!(t.line_height, 1.5);
        assert_eq!(t.h1_size, 30.0);
        assert_eq!(t.h2_size, 24.0);
        assert_eq!(t.h3_size, 20.0);
        assert!((t.h4_size - 18.4).abs() < 1e-4);
        assert!((t.code_size - 13.6).abs() < 1e-4);
        assert_eq!(READING_MAX_PX, 832.0);
        assert_eq!(HEADING_LINE_HEIGHT, 1.3);
    }

    #[test]
    fn headings_get_notion_space_above_in_their_own_em() {
        let t = Typography::DEFAULT;
        assert!((t.heading_space_above(1) - 30.0 * 1.08).abs() < 1e-4);
        assert!((t.heading_space_above(2) - 24.0 * 1.1).abs() < 1e-4);
        assert!((t.heading_space_above(3) - 20.0).abs() < 1e-4);
        assert!((t.heading_space_above(4) - 18.4).abs() < 1e-4);
        // Font zoom scales the space with the heading.
        let big = t.scaled(2.0);
        assert!((big.heading_space_above(1) - 60.0 * 1.08).abs() < 1e-3);
    }

    #[test]
    fn reading_width_scales_with_the_body_size() {
        assert_eq!(ReadingWidth::default(), ReadingWidth::Default);
        assert_eq!(ReadingWidth::Default.max_width(16.0), READING_MAX_PX);
        assert_eq!(ReadingWidth::Default.max_width(20.0), 1040.0);
        assert_eq!(ReadingWidth::Narrow.max_width(16.0), 608.0);
        assert_eq!(ReadingWidth::Wide.max_width(16.0), 960.0);
        assert!(ReadingWidth::Full.max_width(16.0).is_infinite());
        assert_eq!(ReadingWidth::Default.step(1), ReadingWidth::Wide);
        assert_eq!(ReadingWidth::Full.step(1), ReadingWidth::Full);
        assert_eq!(ReadingWidth::Default.step(-1), ReadingWidth::Narrow);
        assert_eq!(ReadingWidth::Narrow.step(-1), ReadingWidth::Narrow);
    }

    #[test]
    fn line_spacing_multiplies_the_theme_line_height() {
        assert_eq!(LineSpacing::default(), LineSpacing::Default);
        assert_eq!(LineSpacing::Compact.multiplier(), 0.9);
        assert_eq!(LineSpacing::Default.multiplier(), 1.0);
        assert_eq!(LineSpacing::Relaxed.multiplier(), 1.15);
        let t = Typography::DEFAULT;
        assert!((t.with_line_spacing(LineSpacing::Compact).line_height - 1.35).abs() < 1e-5);
        assert_eq!(t.with_line_spacing(LineSpacing::Default).line_height, 1.5);
        assert!((t.with_line_spacing(LineSpacing::Relaxed).line_height - 1.725).abs() < 1e-5);
        // A custom theme's own line height is the base the setting multiplies.
        let custom = Typography {
            line_height: 1.8,
            ..Typography::DEFAULT
        };
        assert!((custom.with_line_spacing(LineSpacing::Relaxed).line_height - 2.07).abs() < 1e-5);
        // Sizes are untouched.
        assert_eq!(t.with_line_spacing(LineSpacing::Relaxed).body_size, 16.0);
        // ← / → walk the three steps without wrapping.
        assert_eq!(LineSpacing::Default.step(1), LineSpacing::Relaxed);
        assert_eq!(LineSpacing::Relaxed.step(1), LineSpacing::Relaxed);
        assert_eq!(LineSpacing::Default.step(-1), LineSpacing::Compact);
        assert_eq!(LineSpacing::Compact.step(-1), LineSpacing::Compact);
    }
}
