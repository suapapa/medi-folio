use crate::state::{ActiveTab, AppState};
use crate::views::about::render_about;
use crate::views::ai_settings::{AiSettingsInputs, render_ai_settings};
use crate::views::appearance::render_appearance;
use crate::views::claims::{pick_and_submit_documents, render_claims};
use crate::views::overlays::{ClaimEditorInputs, render_overlays};
use crate::views::ui::muted_label;
use crate::views::vault_settings::render_vault_settings;
use claim_domain::models::is_supported_image_path;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::sidebar::{Sidebar, SidebarCollapsible, SidebarGroup, SidebarMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, IconName, InteractiveElementExt as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

actions!(
    medi_folio,
    [
        Quit,
        AddDocuments,
        RefreshJobs,
        LightboxPrev,
        LightboxNext,
        CloseOverlay
    ]
);

const SIDEBAR_WIDTH: Pixels = px(236.);
#[cfg(target_os = "macos")]
const SIDEBAR_TITLEBAR_HEIGHT: Pixels = px(42.);
#[cfg(not(target_os = "macos"))]
const SIDEBAR_TITLEBAR_HEIGHT: Pixels = px(12.);

pub struct MainWindowView {
    pub state: Entity<AppState>,
    claims_search: Entity<InputState>,
    ai_inputs: AiSettingsInputs,
    editor_inputs: ClaimEditorInputs,
    active_drag_strip: Option<&'static str>,
}

impl MainWindowView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let claims_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("환자명, 진단명, 작업 ID 검색..."));
        let ai_inputs = AiSettingsInputs::new(&state, window, cx);
        let editor_inputs = ClaimEditorInputs::new(window, cx);

        cx.observe_in(&state, window, |this, state, window, cx| {
            this.ai_inputs.sync_acp_models(&state, window, cx);
            this.editor_inputs.sync_from_state(&state, window, cx);
            cx.notify();
        })
        .detach();

        cx.observe_window_appearance(window, |this, window, cx| {
            let cfg = this.state.read(cx).config.clone();
            if cfg.theme == claim_core::config::ThemePreference::System {
                crate::themes::apply_app_theme(&cfg, Some(window), cx);
                cx.notify();
            }
        })
        .detach();

        Self {
            state,
            claims_search,
            ai_inputs,
            editor_inputs,
            active_drag_strip: None,
        }
    }

    fn nav_item(
        &self,
        tab: ActiveTab,
        label: SharedString,
        icon: IconName,
        active: ActiveTab,
    ) -> SidebarMenuItem {
        let selected = active == tab;
        let ent = self.state.clone();
        SidebarMenuItem::new(label)
            .icon(icon)
            .active(selected)
            .on_click(move |_, _, cx| {
                ent.update(cx, |st, cx| {
                    st.active_tab = tab;
                    if matches!(tab, ActiveTab::Claims | ActiveTab::VaultSettings) {
                        st.refresh_jobs();
                    }
                    cx.notify();
                });
            })
    }

    fn render_titlebar_drag_strip(
        &self,
        id: &'static str,
        height: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .w_full()
            .h(height)
            .flex_shrink_0()
            .window_control_area(WindowControlArea::Drag)
            .on_double_click(|_, window, _| {
                #[cfg(target_os = "macos")]
                window.titlebar_double_click();
                #[cfg(not(target_os = "macos"))]
                window.zoom_window();
            })
            .on_mouse_down_out(cx.listener(move |this, _, _, _| {
                if this.active_drag_strip == Some(id) {
                    this.active_drag_strip = None;
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, _| {
                    this.active_drag_strip = (!window.default_prevented()).then_some(id);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, _| {
                    if this.active_drag_strip == Some(id) {
                        this.active_drag_strip = None;
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &MouseMoveEvent, window, cx| {
                    if this.active_drag_strip != Some(id) {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.active_drag_strip = None;
                        return;
                    }
                    this.active_drag_strip = None;
                    gpui_kit::base::TextSelection::end(window, cx);
                    cx.stop_active_drag(window);
                    window.start_window_move();
                }),
            )
    }
}

impl Render for MainWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let is_fullscreen = window.is_fullscreen();

        let (active_tab, active_count, total_claims, ai_summary, toast) = {
            let s = self.state.read(cx);
            let active_count = s.jobs.iter().filter(|j| j.status.is_active()).count();
            let ai_summary = match s.config.ai_transport {
                claim_core::config::AiTransportMode::AcpStdio => {
                    let model_label = s
                        .config
                        .acp
                        .selected_model
                        .as_deref()
                        .filter(|m| !m.is_empty())
                        .unwrap_or_else(|| s.config.acp.preset.korean_label());
                    format!("ACP: {model_label}")
                }
                claim_core::config::AiTransportMode::OpenAiHttp => {
                    format!("HTTP: {}", s.config.openai.vision_model)
                }
            };
            (
                s.active_tab,
                active_count,
                s.vault_stats.claims_count,
                ai_summary,
                s.toast.clone(),
            )
        };

        let overlay = render_overlays(&self.state, &self.editor_inputs, cx);

        div()
            .id("main-window-root")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &AddDocuments, _, cx| {
                pick_and_submit_documents(&this.state, cx);
            }))
            .on_action(cx.listener(|this, _: &RefreshJobs, _, cx| {
                this.state.update(cx, |st, cx| {
                    st.refresh_jobs();
                    st.show_toast("작업 목록을 새로고침했습니다.", false);
                    cx.notify();
                });
            }))
            .on_action(cx.listener(|this, _: &LightboxPrev, _, cx| {
                this.state.update(cx, |st, cx| {
                    if let Some(lb) = &mut st.lightbox {
                        lb.step(-1);
                        cx.notify();
                    }
                });
            }))
            .on_action(cx.listener(|this, _: &LightboxNext, _, cx| {
                this.state.update(cx, |st, cx| {
                    if let Some(lb) = &mut st.lightbox {
                        lb.step(1);
                        cx.notify();
                    }
                });
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, _, cx| {
                this.state.update(cx, |st, cx| {
                    if st.lightbox.is_some() {
                        st.lightbox = None;
                    } else if st.claim_editor.is_some() {
                        st.claim_editor = None;
                    } else if st.confirm_delete.is_some() {
                        st.confirm_delete = None;
                    }
                    cx.notify();
                });
            }))
            .drag_over::<ExternalPaths>(|style, _, _, cx| {
                style
                    .border_2()
                    .border_dashed()
                    .border_color(cx.theme().primary)
                    .bg(cx.theme().primary.opacity(0.08))
            })
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let image_paths: Vec<PathBuf> = paths
                    .paths()
                    .iter()
                    .filter(|p| p.is_file() && is_supported_image_path(p))
                    .cloned()
                    .collect();
                this.state.update(cx, |st, cx| {
                    if image_paths.is_empty() {
                        st.show_toast(
                            "드롭한 파일 중 지원되는 이미지(JPG, PNG, HEIC 등)가 없습니다.",
                            true,
                        );
                    } else {
                        let count = image_paths.len();
                        match st.engine.clone().submit_files(image_paths) {
                            Ok(job) => st.show_toast(
                                format!("{count}장의 서류를 접수했습니다 (#{}).", job.id),
                                false,
                            ),
                            Err(err) => st.show_toast(format!("서류 접수 실패: {err}"), true),
                        }
                    }
                    cx.notify();
                });
            }))
            .child(
                h_flex()
                    .size_full()
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .h_full()
                            .flex_none()
                            .overflow_hidden()
                            .bg(theme.sidebar)
                            .border_r_1()
                            .border_color(theme.border)
                            .when(!is_fullscreen, |el| {
                                el.child(self.render_titlebar_drag_strip(
                                    "sidebar-titlebar-drag",
                                    SIDEBAR_TITLEBAR_HEIGHT,
                                    cx,
                                ))
                            })
                            .child(
                                h_flex()
                                    .px_4()
                                    .py_2()
                                    .gap_2p5()
                                    .items_center()
                                    .child(
                                        img("images/app-icon.svg")
                                            .id("sidebar-app-icon")
                                            .object_fit(ObjectFit::Contain)
                                            .w(px(28.))
                                            .h(px(28.))
                                            .flex_shrink_0(),
                                    )
                                    .child(
                                        v_flex()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .child("MediFolio"),
                                            )
                                            .child(muted_label("로컬 보험 청구 정리", &theme)),
                                    ),
                            )
                            .child(
                                Sidebar::new("main-sidebar")
                                    .w(SIDEBAR_WIDTH)
                                    .collapsible(SidebarCollapsible::None)
                                    .flex_1()
                                    .min_h_0()
                                    .border_0()
                                    .child(SidebarGroup::new("워크스페이스").children([
                                        self.nav_item(
                                            ActiveTab::Claims,
                                            "청구 서류함".into(),
                                            IconName::LayoutDashboard,
                                            active_tab,
                                        ),
                                    ]))
                                    .child(SidebarGroup::new("설정 및 보안").children([
                                        self.nav_item(
                                            ActiveTab::AiSettings,
                                            "AI 연결 (ACP / HTTP)".into(),
                                            IconName::Bot,
                                            active_tab,
                                        ),
                                        self.nav_item(
                                            ActiveTab::VaultSettings,
                                            "로컬 저장소 · 보안".into(),
                                            IconName::HardDrive,
                                            active_tab,
                                        ),
                                        self.nav_item(
                                            ActiveTab::Appearance,
                                            "화면 테마".into(),
                                            IconName::Palette,
                                            active_tab,
                                        ),
                                    ]))
                                    .child(SidebarGroup::new("앱").children([
                                        self.nav_item(
                                            ActiveTab::About,
                                            "앱 정보 · 단축키".into(),
                                            IconName::Info,
                                            active_tab,
                                        ),
                                    ]))
                                    .footer(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .p_3()
                                            .rounded_md()
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(
                                                v_flex()
                                                    .gap_1()
                                                    .w_full()
                                                    .min_w_0()
                                                    .child(
                                                        h_flex()
                                                            .gap_2()
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .w(px(8.))
                                                                    .h(px(8.))
                                                                    .flex_shrink_0()
                                                                    .rounded_full()
                                                                    .bg(if active_count > 0 {
                                                                        theme.primary
                                                                    } else {
                                                                        theme.success
                                                                    }),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    )
                                                                    .child(if active_count > 0 {
                                                                        format!(
                                                                            "AI 분석중 ({active_count}건)"
                                                                        )
                                                                    } else {
                                                                        "로컬 대기중".to_string()
                                                                    }),
                                                            ),
                                                    )
                                                    .child(
                                                        muted_label(ai_summary, &theme)
                                                            .w_full()
                                                            .min_w_0(),
                                                    )
                                                    .child(
                                                        muted_label(
                                                            format!("청구 {total_claims}건 · 로컬 전용"),
                                                            &theme,
                                                        )
                                                        .w_full()
                                                        .min_w_0(),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .bg(theme.background)
                            .when_some(toast, |col, (msg, is_err)| {
                                let ent = self.state.clone();
                                let alert = if is_err {
                                    Alert::error("app-toast", msg)
                                } else {
                                    Alert::success("app-toast", msg)
                                };
                                col.child(
                                    h_flex()
                                        .px_6()
                                        .pt_3()
                                        .gap_2()
                                        .items_center()
                                        .child(div().flex_1().min_w_0().child(alert))
                                        .child(
                                            Button::new("toast-dismiss")
                                                .icon(IconName::Close)
                                                .small()
                                                .ghost()
                                                .on_click(move |_, _, cx| {
                                                    ent.update(cx, |st, cx| {
                                                        st.toast = None;
                                                        cx.notify();
                                                    });
                                                }),
                                        ),
                                )
                            })
                            .child(
                                v_flex()
                                    .id("main-scroll-area")
                                    .flex_1()
                                    .w_full()
                                    .min_w_0()
                                    .min_h_0()
                                    .overflow_y_scrollbar()
                                    .px_6()
                                    .pt_6()
                                    .pb_6()
                                    .child(match active_tab {
                                        ActiveTab::Claims => {
                                            render_claims(&self.state, &self.claims_search, cx)
                                                .into_any_element()
                                        }
                                        ActiveTab::AiSettings => render_ai_settings(
                                            &self.state,
                                            &self.ai_inputs,
                                            cx,
                                        )
                                        .into_any_element(),
                                        ActiveTab::VaultSettings => {
                                            render_vault_settings(&self.state, cx)
                                                .into_any_element()
                                        }
                                        ActiveTab::Appearance => {
                                            render_appearance(&self.state, window, cx)
                                                .into_any_element()
                                        }
                                        ActiveTab::About => {
                                            render_about(&self.state, cx).into_any_element()
                                        }
                                    }),
                            ),
                    ),
            )
            .when_some(overlay, |root, modal| root.child(modal))
    }
}
