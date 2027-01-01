//! Theme presets and the colours of the current one. Every colour of the interface comes from here.

use egui::Color32;
use std::cell::Cell;

/// The colours of a theme. The same names are used everywhere: `c().accent`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub line_soft: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub p1: Color32,
    pub p3: Color32,
    pub p4: Color32,
    pub ok: Color32,
    pub orange: Color32,
    pub violet: Color32,
    pub track: Color32,
}

pub struct Theme {
    pub id: &'static str,
    /// English name; show it with `tr(theme.label)`.
    pub label: &'static str,
    pub palette: Palette,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub static THEMES: [Theme; 13] = [
    Theme {
        id: "dark",
        label: "Dark",
        palette: Palette {
            dark: true,
            bg: rgb(0x15171c),
            panel: rgb(0x191b21),
            surface: rgb(0x1d2027),
            raised: rgb(0x252932),
            hover: rgb(0x2a2e38),
            line: rgb(0x2f3440),
            line_soft: rgb(0x262a33),
            text: rgb(0xe6e3da),
            muted: rgb(0x8c8f99),
            faint: rgb(0x5d616c),
            accent: rgb(0xe9b949),
            accent_ink: rgb(0x1a1505),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x22262e),
        },
    },
    Theme {
        id: "light",
        label: "Light",
        palette: Palette {
            dark: false,
            bg: rgb(0xf4f5f7),
            panel: rgb(0xeceef2),
            surface: rgb(0xffffff),
            raised: rgb(0xf7f8fa),
            hover: rgb(0xeef0f4),
            line: rgb(0xdcdfe5),
            line_soft: rgb(0xe8eaee),
            text: rgb(0x1a1c22),
            muted: rgb(0x5f6470),
            faint: rgb(0x9a9fab),
            accent: rgb(0xb7860b),
            accent_ink: rgb(0xffffff),
            p1: rgb(0xd9452f),
            p3: rgb(0x2f6fd6),
            p4: rgb(0x8a8f9a),
            ok: rgb(0x1e8e6e),
            orange: rgb(0xc8661c),
            violet: rgb(0x7a5ad8),
            track: rgb(0xe6e8ec),
        },
    },
    Theme {
        id: "midnight",
        label: "Midnight",
        palette: Palette {
            dark: true,
            bg: rgb(0x0f151c),
            panel: rgb(0x121a22),
            surface: rgb(0x16202a),
            raised: rgb(0x1d2935),
            hover: rgb(0x22303d),
            line: rgb(0x283747),
            line_soft: rgb(0x1f2c39),
            text: rgb(0xdfe7ee),
            muted: rgb(0x8295a6),
            faint: rgb(0x56687a),
            accent: rgb(0x56c2f2),
            accent_ink: rgb(0x04151d),
            p1: rgb(0xff6b5a),
            p3: rgb(0x8b9bff),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x1a2530),
        },
    },
    Theme {
        id: "arctic",
        label: "Arctic",
        palette: Palette {
            dark: true,
            bg: rgb(0x232831),
            panel: rgb(0x272c36),
            surface: rgb(0x2c323d),
            raised: rgb(0x353c49),
            hover: rgb(0x3b4352),
            line: rgb(0x444d5e),
            line_soft: rgb(0x383f4d),
            text: rgb(0xe3e8f0),
            muted: rgb(0x9aa5b8),
            faint: rgb(0x6b768a),
            accent: rgb(0x88c0d0),
            accent_ink: rgb(0x0e1a1f),
            p1: rgb(0xff6b5a),
            p3: rgb(0x81a1f1),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x313744),
        },
    },
    Theme {
        id: "forest",
        label: "Forest",
        palette: Palette {
            dark: true,
            bg: rgb(0x121713),
            panel: rgb(0x151b16),
            surface: rgb(0x19211b),
            raised: rgb(0x212b23),
            hover: rgb(0x263128),
            line: rgb(0x2d3a30),
            line_soft: rgb(0x232e26),
            text: rgb(0xe1e6dc),
            muted: rgb(0x8a988b),
            faint: rgb(0x5b695d),
            accent: rgb(0xb5d96a),
            accent_ink: rgb(0x141c05),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x1d261f),
        },
    },
    Theme {
        id: "mocha",
        label: "Mocha",
        palette: Palette {
            dark: true,
            bg: rgb(0x1a1613),
            panel: rgb(0x1e1916),
            surface: rgb(0x231d19),
            raised: rgb(0x2c2520),
            hover: rgb(0x322a24),
            line: rgb(0x3b322b),
            line_soft: rgb(0x2e2621),
            text: rgb(0xebe3d8),
            muted: rgb(0x9a8e82),
            faint: rgb(0x6a5f55),
            accent: rgb(0xdcae72),
            accent_ink: rgb(0x1f1405),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf08a4b),
            violet: rgb(0xb49cff),
            track: rgb(0x28211c),
        },
    },
    Theme {
        id: "plum",
        label: "Plum",
        palette: Palette {
            dark: true,
            bg: rgb(0x17141c),
            panel: rgb(0x1b1721),
            surface: rgb(0x201b27),
            raised: rgb(0x292332),
            hover: rgb(0x2f2839),
            line: rgb(0x382f43),
            line_soft: rgb(0x2b2434),
            text: rgb(0xe8e2ee),
            muted: rgb(0x938a9f),
            faint: rgb(0x63596f),
            accent: rgb(0xf07ab8),
            accent_ink: rgb(0x20051a),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x251f2d),
        },
    },
    Theme {
        id: "terminal",
        label: "Terminal",
        palette: Palette {
            dark: true,
            bg: rgb(0x0a0d0a),
            panel: rgb(0x0c100c),
            surface: rgb(0x101510),
            raised: rgb(0x172017),
            hover: rgb(0x1c271c),
            line: rgb(0x253525),
            line_soft: rgb(0x1a261a),
            text: rgb(0xc9e8c4),
            muted: rgb(0x7da078),
            faint: rgb(0x4f6b4b),
            accent: rgb(0x4be36a),
            accent_ink: rgb(0x031306),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x131b13),
        },
    },
    Theme {
        id: "contrast",
        label: "High contrast",
        palette: Palette {
            dark: true,
            bg: rgb(0x000000),
            panel: rgb(0x000000),
            surface: rgb(0x0a0a0a),
            raised: rgb(0x161616),
            hover: rgb(0x222222),
            line: rgb(0x5a5a5a),
            line_soft: rgb(0x3a3a3a),
            text: rgb(0xffffff),
            muted: rgb(0xc8c8c8),
            faint: rgb(0x9a9a9a),
            accent: rgb(0xffd400),
            accent_ink: rgb(0x000000),
            p1: rgb(0xff6b5a),
            p3: rgb(0x6ea8fe),
            p4: rgb(0x7a7f8c),
            ok: rgb(0x7fd1b9),
            orange: rgb(0xf0a35e),
            violet: rgb(0xb49cff),
            track: rgb(0x1c1c1c),
        },
    },
    Theme {
        id: "sky",
        label: "Sky",
        palette: Palette {
            dark: false,
            bg: rgb(0xf1f5f9),
            panel: rgb(0xe6edf3),
            surface: rgb(0xffffff),
            raised: rgb(0xf5f8fb),
            hover: rgb(0xe9f0f6),
            line: rgb(0xd3dde7),
            line_soft: rgb(0xe2e9f0),
            text: rgb(0x15202b),
            muted: rgb(0x556575),
            faint: rgb(0x93a1b0),
            accent: rgb(0x0a74a8),
            accent_ink: rgb(0xffffff),
            p1: rgb(0xd9452f),
            p3: rgb(0x4a55d6),
            p4: rgb(0x8a8f9a),
            ok: rgb(0x1e8e6e),
            orange: rgb(0xc8661c),
            violet: rgb(0x7a5ad8),
            track: rgb(0xe1e8ef),
        },
    },
    Theme {
        id: "mint",
        label: "Mint",
        palette: Palette {
            dark: false,
            bg: rgb(0xf3f6f1),
            panel: rgb(0xe9eee6),
            surface: rgb(0xffffff),
            raised: rgb(0xf6f9f4),
            hover: rgb(0xebf1e8),
            line: rgb(0xd6dfd1),
            line_soft: rgb(0xe4eae0),
            text: rgb(0x18211a),
            muted: rgb(0x5a6a5c),
            faint: rgb(0x96a397),
            accent: rgb(0x4d7a12),
            accent_ink: rgb(0xffffff),
            p1: rgb(0xd9452f),
            p3: rgb(0x2f6fd6),
            p4: rgb(0x8a8f9a),
            ok: rgb(0x1e8e6e),
            orange: rgb(0xc8661c),
            violet: rgb(0x7a5ad8),
            track: rgb(0xe2e9de),
        },
    },
    Theme {
        id: "sepia",
        label: "Sepia",
        palette: Palette {
            dark: false,
            bg: rgb(0xf7f3ee),
            panel: rgb(0xefe9e1),
            surface: rgb(0xfffdfa),
            raised: rgb(0xfaf6f1),
            hover: rgb(0xf1eae2),
            line: rgb(0xe0d6ca),
            line_soft: rgb(0xeae2d8),
            text: rgb(0x241d17),
            muted: rgb(0x6d6156),
            faint: rgb(0xa69a8e),
            accent: rgb(0x9c5c14),
            accent_ink: rgb(0xffffff),
            p1: rgb(0xd9452f),
            p3: rgb(0x2f6fd6),
            p4: rgb(0x8a8f9a),
            ok: rgb(0x1e8e6e),
            orange: rgb(0xcf5a1c),
            violet: rgb(0x7a5ad8),
            track: rgb(0xebe3d9),
        },
    },
    Theme {
        id: "blossom",
        label: "Blossom",
        palette: Palette {
            dark: false,
            bg: rgb(0xf6f3f8),
            panel: rgb(0xeee9f2),
            surface: rgb(0xffffff),
            raised: rgb(0xf9f6fb),
            hover: rgb(0xf0eaf4),
            line: rgb(0xddd5e4),
            line_soft: rgb(0xe9e3ee),
            text: rgb(0x201a26),
            muted: rgb(0x675d72),
            faint: rgb(0xa198ab),
            accent: rgb(0xb8327a),
            accent_ink: rgb(0xffffff),
            p1: rgb(0xd9452f),
            p3: rgb(0x2f6fd6),
            p4: rgb(0x8a8f9a),
            ok: rgb(0x1e8e6e),
            orange: rgb(0xc8661c),
            violet: rgb(0x7a5ad8),
            track: rgb(0xe8e1ed),
        },
    },
];

thread_local! {
    static CURRENT: Cell<Palette> = const { Cell::new(THEMES[0].palette) };
}

/// The colours of the current theme.
pub fn c() -> Palette {
    CURRENT.with(Cell::get)
}

/// Reads a stored theme id. An unknown value falls back to the default dark theme.
pub fn find(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

/// The preset after this one in the list, wrapping around.
pub fn next(id: &str) -> &'static Theme {
    let i = THEMES.iter().position(|t| t.id == find(id).id).unwrap_or(0);
    &THEMES[(i + 1) % THEMES.len()]
}

/// `color` over `base`: `mix(c().accent, 0.14, c().surface)` is 14 % accent.
pub fn mix(color: Color32, share: f32, base: Color32) -> Color32 {
    base.lerp_to_gamma(color, share)
}

/// The colour with this opacity.
pub fn fade(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity)
}

impl Palette {
    /// Behind a dialog.
    pub fn scrim(&self) -> Color32 {
        if self.dark {
            Color32::from_rgba_unmultiplied(8, 9, 12, 158)
        } else {
            Color32::from_rgba_unmultiplied(30, 32, 40, 71)
        }
    }
    pub fn shadow(&self) -> egui::Shadow {
        let a = if self.dark { 70 } else { 22 };
        egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(a) }
    }
    pub fn shadow_pop(&self) -> egui::Shadow {
        let a = if self.dark { 130 } else { 50 };
        egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(a) }
    }
}

/// Makes `id` the theme of the window.
pub fn apply(ctx: &egui::Context, id: &str) {
    let p = find(id).palette;
    CURRENT.with(|x| x.set(p));
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = p.dark;
        v.override_text_color = Some(p.text);
        v.panel_fill = p.bg;
        v.window_fill = p.surface;
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.raised;
        v.hyperlink_color = p.p3;
        v.warn_fg_color = p.orange;
        v.error_fg_color = p.p1;
        v.window_stroke = egui::Stroke::new(1.0, p.line);
        v.selection.bg_fill = mix(p.accent, 0.35, p.surface);
        v.selection.stroke = egui::Stroke::new(1.0, p.text);
        v.text_cursor.stroke = egui::Stroke::new(1.5, p.text);
        for (w, fill) in [(&mut v.widgets.noninteractive, p.surface), (&mut v.widgets.inactive, p.line), (&mut v.widgets.hovered, p.faint), (&mut v.widgets.active, p.muted), (&mut v.widgets.open, p.raised)] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = egui::Stroke::new(1.0, p.line);
            w.fg_stroke = egui::Stroke::new(1.0, p.text);
            w.expansion = 0.0;
        }
        let s = &mut style.spacing;
        s.item_spacing = egui::vec2(8.0, 8.0);
        s.button_padding = egui::vec2(10.0, 6.0);
        s.interact_size = egui::vec2(0.0, 0.0);
        s.scroll.floating = true;
        s.scroll.bar_width = 8.0;
        s.scroll.floating_width = 5.0;
        s.scroll.floating_allocated_width = 0.0;
        // The handle uses the quiet colours of `inactive` and `hovered` above.
        s.scroll.foreground_color = false;
        s.scroll.dormant_background_opacity = 0.0;
        s.scroll.active_background_opacity = 0.0;
        s.scroll.interact_background_opacity = 0.0;
        s.scroll.dormant_handle_opacity = 0.0;
        s.scroll.active_handle_opacity = 0.7;
        s.scroll.interact_handle_opacity = 1.0;
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.35;
        style.interaction.show_tooltips_only_when_still = false;
        style.animation_time = 0.14;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_are_found_and_go_round() {
        assert_eq!(find("plum").label, "Plum");
        assert_eq!(find("no-such").id, "dark");
        let mut id = "dark";
        for _ in 0..THEMES.len() {
            id = next(id).id;
        }
        assert_eq!(id, "dark");
    }
}
