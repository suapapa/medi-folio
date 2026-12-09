use crate::state::AppState;
use crate::themes::{is_system_dark, preview_palette};
use crate::views::ui::{eid, kcd_diagnosis_row, muted_label, page_header, section};
use claim_core::config::{AppTheme, ThemePreference};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub fn render_appearance(
    state_entity: &Entity<AppState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let system_dark = is_system_dark(Some(window), cx);
    let (pref, selected_theme, resolved_is_dark) = {
        let s = state_entity.read(cx);
        (
            s.config.theme,
            s.config.color_theme,
            s.config.resolved_is_dark(system_dark),
        )
    };

    let mode_hint = match pref {
        ThemePreference::System => format!(
            "macOS 시스템 설정에 따라 자동으로 전환됩니다 (현재 시스템: {}).",
            if system_dark {
                "어두운 모드"
            } else {
                "밝은 모드"
            }
        ),
        ThemePreference::Light => "선택한 모든 테마가 밝은 모드로 표시됩니다.".to_string(),
        ThemePreference::Dark => "선택한 모든 테마가 어두운 모드로 표시됩니다.".to_string(),
    };
    let brightness_label = if resolved_is_dark {
        "어두운 모드"
    } else {
        "밝은 모드"
    };

    v_flex()
        .id("appearance-page")
        .gap_4()
        .w_full()
        .min_w_0()
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_start()
                .gap_3()
                .child(page_header(
                    "화면 테마",
                    Some(
                        "밝기 모드(밝은 모드 · 어두운 모드 · 시스템 자동)와 색상 테마를 선택하세요. 모든 테마는 선택한 밝기 모드에 맞춰 표시됩니다."
                            .into(),
                    ),
                    &theme,
                ))
                .child(
                    Tag::primary().outline().child(format!(
                        "현재: {} · {}",
                        selected_theme.korean_label(),
                        brightness_label
                    )),
                ),
        )
        .child(
            section(eid("appearance-mode-sec", "box"), "밝기 모드").child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex().gap_2().flex_wrap().children(
                            [
                                (ThemePreference::Light, IconName::Sun),
                                (ThemePreference::Dark, IconName::Moon),
                                (ThemePreference::System, IconName::Palette),
                            ]
                            .into_iter()
                            .map(|(mode_pref, icon)| {
                                let ent = state_entity.clone();
                                let active = pref == mode_pref;
                                let btn = Button::new(eid("theme-mode", format!("{mode_pref:?}")))
                                    .icon(icon)
                                    .small()
                                    .label(mode_pref.korean_label());
                                let btn = if active { btn.primary() } else { btn.outline() };
                                btn.on_click(move |_, window, cx| {
                                    ent.update(cx, |st, cx| {
                                        st.set_theme_mode(mode_pref, Some(window), cx);
                                        cx.notify();
                                    });
                                })
                            }),
                        ),
                    )
                    .child(muted_label(mode_hint, &theme)),
            ),
        )
        .child(render_live_preview_card(&theme))
        .child(
            v_flex()
                .id("theme-gallery")
                .w_full()
                .gap_3()
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(
                            Icon::new(if resolved_is_dark {
                                IconName::Moon
                            } else {
                                IconName::Sun
                            })
                            .small()
                            .text_color(theme.muted_foreground),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child(format!(
                                    "테마 ({}종 · {} 미리보기)",
                                    AppTheme::ALL.len(),
                                    brightness_label
                                )),
                        ),
                )
                .children(AppTheme::ALL.chunks(2).enumerate().map(|(row_ix, chunk)| {
                    h_flex()
                        .id(eid("theme-row", row_ix))
                        .w_full()
                        .gap_3()
                        .items_stretch()
                        .children(chunk.iter().copied().map(|t| {
                            render_theme_preview_card(
                                state_entity,
                                t,
                                resolved_is_dark,
                                t == selected_theme,
                                &theme,
                            )
                        }))
                        .when(chunk.len() == 1, |row| row.child(div().flex_1().min_w_0()))
                })),
        )
}

fn render_live_preview_card(theme: &Theme) -> impl IntoElement {
    section(
        eid("theme-live-preview", "box"),
        "현재 테마 실시간 미리보기",
    )
    .child(
        h_flex()
            .w_full()
            .gap_3()
            .items_stretch()
            .p_3()
            .rounded(px(8.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary.opacity(0.45))
            .child(
                div()
                    .w(px(4.))
                    .rounded(px(2.))
                    .bg(theme.primary)
                    .flex_shrink_0(),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .child("홍길동"),
                                    )
                                    .child(Tag::info().small().child("질병"))
                                    .child(Tag::secondary().outline().small().child("통원")),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Button::new("preview-outline-btn")
                                            .small()
                                            .outline()
                                            .label("상세·편집"),
                                    )
                                    .child(
                                        Button::new("preview-primary-btn")
                                            .small()
                                            .primary()
                                            .label("ZIP 내보내기"),
                                    ),
                            ),
                    )
                    .child(kcd_diagnosis_row(
                        "theme-preview",
                        Some("H368(기타 망막장애), H400(녹내장의증)"),
                        theme,
                    )),
            ),
    )
}

fn render_theme_preview_card(
    state_entity: &Entity<AppState>,
    theme_choice: AppTheme,
    is_dark: bool,
    is_active: bool,
    ui_theme: &Theme,
) -> impl IntoElement + use<> {
    let pal = preview_palette(theme_choice, is_dark);
    let slug = theme_choice.slug();
    let swatches = [pal.bg, pal.sidebar, pal.primary, pal.fg];
    let ent = state_entity.clone();

    v_flex()
        .id(eid("theme-card", slug))
        .flex_1()
        .min_w_0()
        .rounded(px(8.))
        .overflow_hidden()
        .cursor_pointer()
        .border_1()
        .border_color(if is_active {
            ui_theme.primary
        } else {
            ui_theme.border
        })
        .bg(if is_active {
            ui_theme.accent
        } else {
            ui_theme.popover
        })
        .hover(|s| s.bg(ui_theme.accent).border_color(ui_theme.primary))
        .on_click(move |_, window, cx| {
            ent.update(cx, |st, cx| {
                st.select_theme(theme_choice, Some(window), cx);
                cx.notify();
            });
        })
        .child(
            // Miniature MediFolio app window preview
            v_flex()
                .id(eid("theme-preview-win", slug))
                .w_full()
                .h(px(56.))
                .bg(rgb(pal.bg))
                .border_b_1()
                .border_color(rgb(pal.border))
                .child(
                    // Mini titlebar
                    h_flex()
                        .w_full()
                        .h(px(12.))
                        .px(px(8.))
                        .items_center()
                        .justify_between()
                        .bg(rgb(pal.title_bar))
                        .border_b_1()
                        .border_color(rgb(pal.border))
                        .child(
                            h_flex()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .w(px(4.))
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(rgb(pal.muted_fg)),
                                )
                                .child(
                                    div()
                                        .w(px(4.))
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(rgb(pal.muted_fg)),
                                )
                                .child(
                                    div()
                                        .w(px(4.))
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(rgb(pal.muted_fg)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(20.))
                                .h(px(5.))
                                .rounded_full()
                                .bg(rgb(pal.primary)),
                        ),
                )
                .child(
                    // Mini sidebar + claim card body
                    h_flex()
                        .flex_1()
                        .w_full()
                        .child(
                            v_flex()
                                .w(px(44.))
                                .h_full()
                                .p(px(5.))
                                .gap(px(3.))
                                .bg(rgb(pal.sidebar))
                                .border_r_1()
                                .border_color(rgb(pal.border))
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(5.))
                                        .rounded(px(2.))
                                        .bg(rgb(pal.primary)),
                                )
                                .child(
                                    div()
                                        .w(px(28.))
                                        .h(px(4.))
                                        .rounded(px(2.))
                                        .bg(rgb(pal.muted_fg)),
                                )
                                .child(
                                    div()
                                        .w(px(24.))
                                        .h(px(4.))
                                        .rounded(px(2.))
                                        .bg(rgb(pal.muted_fg)),
                                ),
                        )
                        .child(
                            div().flex_1().h_full().p(px(6.)).child(
                                h_flex()
                                    .size_full()
                                    .gap(px(5.))
                                    .p(px(4.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(pal.border))
                                    .bg(rgb(pal.card))
                                    .child(
                                        div()
                                            .w(px(3.))
                                            .h_full()
                                            .rounded(px(1.))
                                            .bg(rgb(pal.primary)),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .justify_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .w(px(64.))
                                                    .h(px(5.))
                                                    .rounded(px(2.))
                                                    .bg(rgb(pal.fg)),
                                            )
                                            .child(
                                                h_flex()
                                                    .gap(px(4.))
                                                    .child(
                                                        div()
                                                            .w(px(36.))
                                                            .h(px(4.))
                                                            .rounded(px(2.))
                                                            .bg(rgb(pal.accent)),
                                                    )
                                                    .child(
                                                        div()
                                                            .w(px(48.))
                                                            .h(px(4.))
                                                            .rounded(px(2.))
                                                            .bg(rgb(pal.muted_fg)),
                                                    ),
                                            ),
                                    ),
                            ),
                        ),
                ),
        )
        .child(
            // Card footer: title, subtitle, color swatches, active badge
            h_flex()
                .px_3()
                .py_2()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    v_flex()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ui_theme.foreground)
                                .child(theme_choice.korean_label()),
                        )
                        .child(muted_label(theme_choice.subtitle(is_dark), ui_theme)),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(3.))
                                .children(swatches.into_iter().enumerate().map(|(ix, hex)| {
                                    div()
                                        .id(eid("swatch", format!("{slug}-{ix}")))
                                        .w(px(10.))
                                        .h(px(10.))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(ui_theme.border)
                                        .bg(rgb(hex))
                                })),
                        )
                        .when(is_active, |row| {
                            row.child(Tag::primary().small().child("적용됨"))
                        }),
                ),
        )
}
