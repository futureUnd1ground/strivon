use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    Night,
    Day,
    TokyoNight,
    Catppuccin,
    Nord,
    Gruvbox,
    RosePine,
    SolarizedDark,
    SolarizedLight,
    Monochrome,
}

#[derive(Clone, Copy, Serialize)]
pub struct Palette {
    pub background: &'static str,
    pub foreground: &'static str,
    pub muted: &'static str,
    pub accent: &'static str,
    pub selection: &'static str,
    pub border: &'static str,
}

impl Theme {
    pub const ALL: [Self; 10] = [
        Self::Night,
        Self::Day,
        Self::TokyoNight,
        Self::Catppuccin,
        Self::Nord,
        Self::Gruvbox,
        Self::RosePine,
        Self::SolarizedDark,
        Self::SolarizedLight,
        Self::Monochrome,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Night => "Strivon Night",
            Self::Day => "Limestone",
            Self::TokyoNight => "Tokyo Night",
            Self::Catppuccin => "Catppuccin Mocha",
            Self::Nord => "Nord",
            Self::Gruvbox => "Gruvbox Dark",
            Self::RosePine => "Rosé Pine",
            Self::SolarizedDark => "Solarized Dark",
            Self::SolarizedLight => "Solarized Light",
            Self::Monochrome => "Monochrome",
        }
    }

    pub fn palette(self) -> Palette {
        let [background, foreground, muted, accent, selection, border] = match self {
            Self::Night => [
                "#181923", "#b9bbcc", "#878b9d", "#8fa9db", "#23242f", "#a3acc7",
            ],
            Self::Day => [
                "#f7f5ef", "#37404c", "#657080", "#315783", "#e4e6ed", "#8791a6",
            ],
            Self::TokyoNight => [
                "#1a1b26", "#c0caf5", "#8994bc", "#7aa2f7", "#292e42", "#565f89",
            ],
            Self::Catppuccin => [
                "#1e1e2e", "#cdd6f4", "#a6adc8", "#cba6f7", "#313244", "#6c7086",
            ],
            Self::Nord => [
                "#2e3440", "#eceff4", "#aab5c7", "#88c0d0", "#3b4252", "#668197",
            ],
            Self::Gruvbox => [
                "#282828", "#ebdbb2", "#bdae93", "#fabd2f", "#3c3836", "#928374",
            ],
            Self::RosePine => [
                "#191724", "#e0def4", "#908caa", "#ebbcba", "#26233a", "#797590",
            ],
            Self::SolarizedDark => [
                "#002b36", "#a0b1b2", "#91aaa9", "#6eb4e5", "#073642", "#586e75",
            ],
            Self::SolarizedLight => [
                "#fdf6e3", "#385765", "#536d75", "#185e92", "#eee8d5", "#839496",
            ],
            Self::Monochrome => [
                "#151515", "#ebebeb", "#aaaaaa", "#ffffff", "#302f30", "#888888",
            ],
        };
        Palette {
            background,
            foreground,
            muted,
            accent,
            selection,
            border,
        }
    }
}

impl Palette {
    pub fn fzf(self) -> String {
        format!(
            "fg:{fg},bg:{bg},fg+:{accent},bg+:{sel},border:{border},prompt:{muted},hl:{accent},hl+:{accent},pointer:{accent}",
            fg = self.foreground,
            bg = self.background,
            accent = self.accent,
            sel = self.selection,
            border = self.border,
            muted = self.muted,
        )
    }

    pub fn foot(self) -> String {
        format!(
            "[colors]\nbackground={}\nforeground={}\nselection-background={}\nselection-foreground={}\n",
            &self.background[1..],
            &self.foreground[1..],
            &self.selection[1..],
            &self.foreground[1..]
        )
    }
}
