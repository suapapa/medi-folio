use crate::state::AppState;
use crate::views::ui::{eid, muted_label, page_header, section};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::*;

pub fn render_about(state_entity: &Entity<AppState>, cx: &mut App) -> impl IntoElement {
    let theme = cx.theme().clone();
    let vault_dir = state_entity.read(cx).active_data_dir.display().to_string();

    v_flex()
        .id("about-page")
        .gap_4()
        .w_full()
        .min_w_0()
        .child(page_header(
            "앱 정보 · 단축키",
            Some("MediFolio 데스크탑 앱 버전, 키보드 단축키 및 로컬 아키텍처 안내입니다.".into()),
            &theme,
        ))
        .child(
            section(eid("about-hero-sec", "box"), "애플리케이션 정보").child(
                h_flex()
                    .gap_4()
                    .items_center()
                    .child(
                        img("images/app-icon.svg")
                            .id("about-app-icon")
                            .object_fit(ObjectFit::Contain)
                            .w(px(56.))
                            .h(px(56.))
                            .flex_shrink_0(),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::BOLD)
                                            .child("MediFolio"),
                                    )
                                    .child(Tag::primary().small().child(format!(
                                        "v{}",
                                        env!("MEDI_FOLIO_GIT_VERSION")
                                    )))
                                    .child(Tag::secondary().outline().small().child("MIT License")),
                            )
                            .child(muted_label(
                                "병원·약국 서류를 로컬에서 분류하고 summary.yaml과 제출용 ZIP을 생성하는 GPUI 네이티브 앱",
                                &theme,
                            ))
                            .child(muted_label(format!("활성 볼트 경로: {vault_dir}"), &theme)),
                    ),
            ),
        )
        .child(
            section(eid("about-shortcuts-sec", "box"), "키보드 단축키").child(
                v_flex()
                    .gap_2p5()
                    .child(shortcut_row("서류 사진 추가", &["⌘", "O"], &theme))
                    .child(shortcut_row("작업 목록 새로고침", &["⌘", "R"], &theme))
                    .child(shortcut_row("라이트박스 이전 / 다음 사진", &["←", "→"], &theme))
                    .child(shortcut_row("열린 모달 / 라이트박스 닫기", &["Esc"], &theme))
                    .child(shortcut_row("앱 종료", &["⌘", "Q"], &theme)),
            ),
        )
        .child(
            section(eid("about-specs-sec", "box"), "지원 포맷 및 로컬 보안 사양").child(
                v_flex()
                    .gap_2()
                    .child(spec_row(
                        "지원 이미지",
                        "JPG, JPEG, PNG, WebP, HEIC/HEIF (macOS sips), BMP, TIFF",
                        &theme,
                    ))
                    .child(spec_row(
                        "AI 비전 백엔드",
                        "ACP v1 Stdio (읽기 전용 샌드박스) · OpenAI 호환 Vision HTTP",
                        &theme,
                    ))
                    .child(spec_row(
                        "개인정보 보호",
                        "HTTP 서버 없음 · 0o700/0o600 로컬 저장 · macOS Keychain API 키 보관",
                        &theme,
                    )),
            ),
        )
}

fn shortcut_row(
    label: &'static str,
    keys: &[&'static str],
    theme: &Theme,
) -> impl IntoElement + use<> {
    h_flex()
        .id(eid("shortcut-row", label))
        .w_full()
        .justify_between()
        .items_center()
        .py_1()
        .border_b_1()
        .border_color(theme.border.opacity(0.6))
        .child(div().text_sm().child(label))
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .children(keys.iter().copied().map(|k| Kbd::label(k).outline())),
        )
}

fn spec_row(label: &'static str, value: &'static str, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .id(eid("spec-row", label))
        .w_full()
        .justify_between()
        .items_center()
        .gap_4()
        .py_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(div().text_xs().child(value))
}
