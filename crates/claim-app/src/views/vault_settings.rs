use crate::state::AppState;
use crate::views::ui::{eid, muted_label, page_header, section, surface};
use claim_core::imaging::format_bytes;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub fn render_vault_settings(state_entity: &Entity<AppState>, cx: &mut App) -> impl IntoElement {
    let s = state_entity.read(cx);
    let theme = cx.theme().clone();
    let data_dir = s.active_data_dir.clone();
    let data_dir_str = data_dir.display().to_string();
    let is_custom_dir = s.config.data_dir_override.is_some();
    let stats = s.vault_stats.clone();
    let mask_names = s.config.privacy_mask_patient_names;

    v_flex()
        .id("vault-settings-page")
        .gap_4()
        .w_full()
        .min_w_0()
        .child(page_header(
            "로컬 저장소 · 개인정보 보호",
            Some(
                "모든 원본 사진, 썸네일, summary.yaml 및 설정은 이 Mac 내부 폴더에만 저장되며 외부 웹 서버를 열지 않습니다."
                    .into(),
            ),
            &theme,
        ))
        .child(Alert::info(
            "local-only-privacy-alert",
            "로컬 전용 아키텍처: HTTP 수신 포트가 없으며, 모든 개인정보 폴더는 Unix 0o700, 메타데이터/요약 파일은 0o600 권한으로 저장됩니다. API 키는 macOS Keychain에만 보관됩니다.",
        ))
        .child(
            h_flex()
                .gap_3()
                .w_full()
                .child(
                    surface(eid("vault-stat", "jobs"))
                        .flex_1()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("보관 중인 작업", &theme))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .child(format!("{}건", stats.jobs_count)),
                                ),
                        ),
                )
                .child(
                    surface(eid("vault-stat", "claims"))
                        .flex_1()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("정리된 청구 폴더", &theme))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .child(format!("{}건", stats.claims_count)),
                                ),
                        ),
                )
                .child(
                    surface(eid("vault-stat", "bytes"))
                        .flex_1()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("로컬 디스크 사용량", &theme))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .child(format_bytes(stats.total_bytes)),
                                ),
                        ),
                ),
        )
        .child(
            section(eid("vault-path-sec", "box"), "로컬 데이터 보관 경로 (Vault)").child(
                v_flex()
                    .gap_3()
                    .child(
                        div()
                            .p_3()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.secondary.opacity(0.45))
                            .text_xs()
                            .child(data_dir_str),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child({
                                let open_dir = data_dir;
                                Button::new("vault-open-finder")
                                    .icon(IconName::FolderOpen)
                                    .label("Finder에서 열기")
                                    .small()
                                    .outline()
                                    .on_click(move |_, _, _| {
                                        let _ = open::that(&open_dir);
                                    })
                            })
                            .child({
                                let ent = state_entity.clone();
                                Button::new("vault-change-dir")
                                    .icon(IconName::HardDrive)
                                    .label("저장 폴더 변경...")
                                    .small()
                                    .secondary()
                                    .on_click(move |_, _, cx| {
                                        let ent2 = ent.clone();
                                        cx.spawn(async move |cx| {
                                            let picked = rfd::AsyncFileDialog::new()
                                                .set_title("개인정보 로컬 저장 폴더 선택")
                                                .pick_folder()
                                                .await;
                                            let Some(handle) = picked else {
                                                return;
                                            };
                                            let next_dir = handle.path().to_path_buf();
                                            cx.update(|cx| {
                                                ent2.update(cx, |st, cx| {
                                                    st.config.data_dir_override = Some(next_dir);
                                                    st.save_config(cx, None);
                                                    st.refresh_jobs();
                                                    st.show_toast(
                                                        "로컬 저장 폴더를 변경했습니다.",
                                                        false,
                                                    );
                                                    cx.notify();
                                                });
                                            });
                                        })
                                        .detach();
                                    })
                            })
                            .when(is_custom_dir, |el| {
                                let ent = state_entity.clone();
                                el.child(
                                    Button::new("vault-reset-dir")
                                        .label("기본 경로로 복원")
                                        .small()
                                        .ghost()
                                        .on_click(move |_, window, cx| {
                                            ent.update(cx, |st, cx| {
                                                st.config.data_dir_override = None;
                                                st.save_config(cx, Some(window));
                                                st.refresh_jobs();
                                                st.show_toast(
                                                    "기본 로컬 저장 경로로 복원했습니다.",
                                                    false,
                                                );
                                                cx.notify();
                                            });
                                        }),
                                )
                            }),
                    ),
            ),
        )
        .child(
            section(eid("vault-privacy-sec", "box"), "화면 프라이버시").child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("화면 환자명 마스킹"),
                            )
                            .child(muted_label(
                                "청구 목록 카드에서 환자 성명을 홍*동 형태로 가립니다 (summary.yaml 원본은 유지).",
                                &theme,
                            )),
                    )
                    .child({
                        let ent = state_entity.clone();
                        Switch::new("privacy-mask-switch")
                            .checked(mask_names)
                            .on_click(move |checked, window, cx| {
                                ent.update(cx, |st, cx| {
                                    st.config.privacy_mask_patient_names = *checked;
                                    st.save_config(cx, Some(window));
                                    cx.notify();
                                });
                            })
                    }),
            ),
        )
}
