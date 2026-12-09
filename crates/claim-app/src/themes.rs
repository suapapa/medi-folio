use claim_core::config::{AppConfig, AppTheme};
use gpui_kit::component::theme::{Theme, ThemeRegistry};
use gpui_kit::{App, Window, WindowAppearance};

const CLAIM_THEMES_JSON: &str = include_str!("./claim-themes.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreviewPalette {
    pub bg: u32,
    pub sidebar: u32,
    pub title_bar: u32,
    pub card: u32,
    pub fg: u32,
    pub muted_fg: u32,
    pub primary: u32,
    pub accent: u32,
    pub border: u32,
}

pub fn preview_palette(theme: AppTheme, is_dark: bool) -> ThemePreviewPalette {
    match (theme, is_dark) {
        (AppTheme::ClinicalTeal, false) => ThemePreviewPalette {
            bg: 0xf3f7f8,
            sidebar: 0xeaf2f1,
            title_bar: 0xeaf2f1,
            card: 0xffffff,
            fg: 0x0f172a,
            muted_fg: 0x475569,
            primary: 0x0f766e,
            accent: 0xdff2ef,
            border: 0xcbe4e0,
        },
        (AppTheme::Monochrome, false) => ThemePreviewPalette {
            bg: 0xffffff,
            sidebar: 0xfafafa,
            title_bar: 0xf8f8f8,
            card: 0xfafafa,
            fg: 0x0a0a0a,
            muted_fg: 0x737373,
            primary: 0x171717,
            accent: 0xf5f5f5,
            border: 0xe5e5e5,
        },
        (AppTheme::WarmPaper, false) => ThemePreviewPalette {
            bg: 0xfbf7ef,
            sidebar: 0xf2eadc,
            title_bar: 0xf5efe2,
            card: 0xfdfaf3,
            fg: 0x2b2118,
            muted_fg: 0x7c6a58,
            primary: 0x8c5223,
            accent: 0xeadfcd,
            border: 0xdfd3be,
        },
        (AppTheme::BotanicalGreen, false) => ThemePreviewPalette {
            bg: 0xf5f8f5,
            sidebar: 0xe9f0ea,
            title_bar: 0xedf3ee,
            card: 0xf9fbf9,
            fg: 0x1b2a20,
            muted_fg: 0x5d7264,
            primary: 0x2d6a4f,
            accent: 0xe0ebe2,
            border: 0xcfddd2,
        },
        (AppTheme::NordicBlue, false) => ThemePreviewPalette {
            bg: 0xf6f8fc,
            sidebar: 0xeaf0f8,
            title_bar: 0xeef3fa,
            card: 0xfafbfe,
            fg: 0x162032,
            muted_fg: 0x5b6b84,
            primary: 0x2b5b9e,
            accent: 0xe1e9f5,
            border: 0xcfd9ea,
        },
        (AppTheme::ClinicalTeal, true) => ThemePreviewPalette {
            bg: 0x070f17,
            sidebar: 0x09141f,
            title_bar: 0x0a1622,
            card: 0x0f2030,
            fg: 0xf0f7f9,
            muted_fg: 0x94aeb8,
            primary: 0x14b8a6,
            accent: 0x12293b,
            border: 0x1b364a,
        },
        (AppTheme::Monochrome, true) => ThemePreviewPalette {
            bg: 0x0a0a0a,
            sidebar: 0x0a0a0a,
            title_bar: 0x171717,
            card: 0x171717,
            fg: 0xfafafa,
            muted_fg: 0xa3a3a3,
            primary: 0xfafafa,
            accent: 0x262626,
            border: 0x262626,
        },
        (AppTheme::WarmPaper, true) => ThemePreviewPalette {
            bg: 0x181310,
            sidebar: 0x120e0c,
            title_bar: 0x15100e,
            card: 0x201915,
            fg: 0xefe5da,
            muted_fg: 0xa59382,
            primary: 0xdf9b52,
            accent: 0x2c231d,
            border: 0x332821,
        },
        (AppTheme::BotanicalGreen, true) => ThemePreviewPalette {
            bg: 0x101915,
            sidebar: 0x0b120f,
            title_bar: 0x0d1512,
            card: 0x14201a,
            fg: 0xe2efe8,
            muted_fg: 0x88a395,
            primary: 0x52b788,
            accent: 0x1c2d25,
            border: 0x22362d,
        },
        (AppTheme::NordicBlue, true) => ThemePreviewPalette {
            bg: 0x0f1523,
            sidebar: 0x0b101b,
            title_bar: 0x0d121f,
            card: 0x141c2e,
            fg: 0xe6ecf8,
            muted_fg: 0x8a9bb8,
            primary: 0x5b9aff,
            accent: 0x1e2942,
            border: 0x23304a,
        },
    }
}

pub fn register_claim_themes(cx: &mut App) {
    if let Err(err) = ThemeRegistry::global_mut(cx).load_themes_from_str(CLAIM_THEMES_JSON) {
        tracing::error!(?err, "failed to load claim-themes.json into ThemeRegistry");
    }
}

pub fn is_system_dark(window: Option<&mut Window>, cx: &App) -> bool {
    let appearance = match window {
        Some(win) => win.appearance(),
        None => cx.window_appearance(),
    };
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

pub fn apply_app_theme(config: &AppConfig, window: Option<&mut Window>, cx: &mut App) {
    if !ThemeRegistry::global(cx)
        .themes()
        .contains_key(AppTheme::ClinicalTeal.light_registry_name())
    {
        register_claim_themes(cx);
    }

    let is_dark = config.resolved_is_dark(is_system_dark(window, cx));

    let (light_cfg, dark_cfg, active_cfg) = {
        let registry = ThemeRegistry::global(cx);
        let light_cfg = registry
            .themes()
            .get(config.color_theme.light_registry_name())
            .cloned()
            .unwrap_or_else(|| registry.default_light_theme().clone());
        let dark_cfg = registry
            .themes()
            .get(config.color_theme.dark_registry_name())
            .cloned()
            .unwrap_or_else(|| registry.default_dark_theme().clone());
        let active_cfg = if is_dark {
            dark_cfg.clone()
        } else {
            light_cfg.clone()
        };
        (light_cfg, dark_cfg, active_cfg)
    };

    Theme::update(cx, |theme| {
        theme.light_theme = light_cfg;
        theme.dark_theme = dark_cfg;
        theme.apply_config(&active_cfg);
    });
}

#[cfg(test)]
mod tests {
    use super::CLAIM_THEMES_JSON;
    use claim_core::config::AppTheme;
    use gpui_kit::component::theme::{Theme, ThemeSet};
    use std::rc::Rc;

    #[test]
    fn custom_claim_themes_parse_and_apply_cleanly() {
        let theme_set: ThemeSet =
            serde_json::from_str(CLAIM_THEMES_JSON).expect("claim-themes.json must parse");

        for variant in AppTheme::ALL {
            if variant == AppTheme::Monochrome {
                continue;
            }
            for (registry_name, expect_dark) in [
                (variant.light_registry_name(), false),
                (variant.dark_registry_name(), true),
            ] {
                let cfg = theme_set
                    .themes
                    .iter()
                    .find(|t| t.name.as_ref() == registry_name)
                    .unwrap_or_else(|| panic!("missing theme entry for {registry_name}"));

                assert_eq!(cfg.mode.is_dark(), expect_dark);
                let mut theme = Theme::default();
                theme.apply_config(&Rc::new(cfg.clone()));
                assert_eq!(theme.is_dark(), expect_dark);
            }
        }
    }
}
