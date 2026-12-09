use crate::state::AppState;
use crate::views::ui::{eid, muted_label};
use claim_domain::kcd::format_diagnosis;
use claim_domain::yaml_summary::{format_claim_clipboard_text, serialize_summary_yaml};
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct ClaimEditorInputs {
    pub patient: Entity<InputState>,
    pub claim_type: Entity<InputState>,
    pub hospitalization: Entity<InputState>,
    pub treatment_period: Entity<InputState>,
    pub diagnosis: Entity<InputState>,
    pub incident_desc: Entity<InputState>,
    pub incident_place: Entity<InputState>,
    pub incident_datetime: Entity<InputState>,
    pub last_sync_gen: u64,
}

impl ClaimEditorInputs {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            patient: cx.new(|cx| InputState::new(window, cx).placeholder("환자명")),
            claim_type: cx.new(|cx| InputState::new(window, cx).placeholder("질병 또는 상해")),
            hospitalization: cx.new(|cx| InputState::new(window, cx).placeholder("통원 또는 입원")),
            treatment_period: cx
                .new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD~YYYY-MM-DD")),
            diagnosis: cx.new(|cx| InputState::new(window, cx).placeholder("진단명 또는 KCD 코드")),
            incident_desc: cx
                .new(|cx| InputState::new(window, cx).placeholder("사고 경위 (상해일 때)")),
            incident_place: cx
                .new(|cx| InputState::new(window, cx).placeholder("사고 장소 (상해일 때)")),
            incident_datetime: cx
                .new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD HH:MM")),
            last_sync_gen: 0,
        }
    }

    pub fn sync_from_state(
        &mut self,
        state_entity: &Entity<AppState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (sync_gen, editor_opt) = {
            let st = state_entity.read(cx);
            (st.editor_sync_gen, st.claim_editor.clone())
        };
        if self.last_sync_gen == sync_gen {
            return;
        }
        self.last_sync_gen = sync_gen;
        let Some(editor) = editor_opt else {
            return;
        };
        let sm = &editor.summary;
        let set_opt =
            |ent: &Entity<InputState>, val: Option<&str>, window: &mut Window, cx: &mut App| {
                let text = val.unwrap_or("").to_string();
                ent.update(cx, |inp, cx| inp.set_value(text, window, cx));
            };
        set_opt(&self.patient, sm.patient.as_deref(), window, cx);
        set_opt(&self.claim_type, sm.claim_type.as_deref(), window, cx);
        set_opt(
            &self.hospitalization,
            sm.hospitalization.as_deref(),
            window,
            cx,
        );
        set_opt(
            &self.treatment_period,
            sm.treatment_period.as_deref(),
            window,
            cx,
        );
        set_opt(&self.diagnosis, sm.diagnosis.as_deref(), window, cx);
        set_opt(&self.incident_desc, sm.incident_desc.as_deref(), window, cx);
        set_opt(
            &self.incident_place,
            sm.incident_place.as_deref(),
            window,
            cx,
        );
        set_opt(
            &self.incident_datetime,
            sm.incident_datetime.as_deref(),
            window,
            cx,
        );
    }
}

pub fn render_overlays(
    state_entity: &Entity<AppState>,
    editor_inputs: &ClaimEditorInputs,
    cx: &mut App,
) -> Option<AnyElement> {
    let s = state_entity.read(cx);
    if let Some(lb) = &s.lightbox {
        return Some(render_lightbox_modal(state_entity, lb.clone(), cx).into_any_element());
    }
    if let Some(ed) = &s.claim_editor {
        return Some(
            render_claim_editor_modal(state_entity, ed.clone(), editor_inputs, cx)
                .into_any_element(),
        );
    }
    if let Some(del) = &s.confirm_delete {
        return Some(render_confirm_delete_modal(state_entity, del.clone(), cx).into_any_element());
    }
    None
}

fn render_lightbox_modal(
    state_entity: &Entity<AppState>,
    lb: crate::state::LightboxState,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let total = lb.items.len();
    let idx = lb.index;
    let current = lb.current().cloned();

    div()
        .id("lightbox-backdrop")
        .absolute()
        .inset_0()
        .bg(theme.background.opacity(0.92))
        .p_6()
        .flex()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .id("lightbox-card")
                .size_full()
                .rounded(px(12.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .overflow_hidden()
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(IconName::FileText)
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(
                                    current.as_ref().map_or_else(
                                        || "서류 사진".to_string(),
                                        |c| c.title.clone(),
                                    ),
                                ))
                                .child(Tag::secondary().small().child(format!(
                                    "{} / {}",
                                    idx + 1,
                                    total.max(1)
                                ))),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .when_some(current.as_ref(), |row, item| {
                                    let open_path = item.original_path.clone();
                                    row.child(
                                        Button::new("lb-open-orig")
                                            .icon(IconName::ExternalLink)
                                            .label("원본 열기")
                                            .small()
                                            .outline()
                                            .on_click(move |_, _, _| {
                                                let _ = open::that(&open_path);
                                            }),
                                    )
                                })
                                .child({
                                    let ent = state_entity.clone();
                                    Button::new("lb-close")
                                        .icon(IconName::Close)
                                        .label("닫기 (Esc)")
                                        .small()
                                        .ghost()
                                        .on_click(move |_, _, cx| {
                                            ent.update(cx, |st, cx| {
                                                st.lightbox = None;
                                                cx.notify();
                                            });
                                        })
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .gap_3()
                        .items_center()
                        .child({
                            let ent = state_entity.clone();
                            Button::new("lb-prev")
                                .icon(IconName::ChevronLeft)
                                .outline()
                                .disabled(total <= 1)
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        if let Some(lb) = &mut st.lightbox {
                                            lb.step(-1);
                                        }
                                        cx.notify();
                                    });
                                })
                        })
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.))
                                .bg(theme.secondary.opacity(0.35))
                                .when_some(current, |box_el, item| {
                                    box_el.child(
                                        img(item.preview_path)
                                            .size_full()
                                            .object_fit(ObjectFit::Contain),
                                    )
                                }),
                        )
                        .child({
                            let ent = state_entity.clone();
                            Button::new("lb-next")
                                .icon(IconName::ChevronRight)
                                .outline()
                                .disabled(total <= 1)
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        if let Some(lb) = &mut st.lightbox {
                                            lb.step(1);
                                        }
                                        cx.notify();
                                    });
                                })
                        }),
                ),
        )
}

fn render_claim_editor_modal(
    state_entity: &Entity<AppState>,
    ed: crate::state::ClaimEditorState,
    inputs: &ClaimEditorInputs,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let warnings = ed.summary.meta.warnings.clone().unwrap_or_default();
    let yaml_preview = serialize_summary_yaml(&ed.summary).unwrap_or_default();

    div()
        .id("claim-editor-backdrop")
        .absolute()
        .inset_0()
        .bg(theme.background.opacity(0.82))
        .p_6()
        .flex()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .id("claim-editor-card")
                .w(px(720.))
                .max_h(px(760.))
                .rounded(px(12.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .overflow_hidden()
                .child(
                    h_flex()
                        .px_5()
                        .py_3()
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .child("청구 항목 상세 및 summary.yaml 편집"),
                                )
                                .child(muted_label(ed.claim_dir.clone(), &theme)),
                        )
                        .child({
                            let ent = state_entity.clone();
                            Button::new("ed-close-x")
                                .icon(IconName::Close)
                                .small()
                                .ghost()
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        st.claim_editor = None;
                                        cx.notify();
                                    });
                                })
                        }),
                )
                .child(
                    v_flex()
                        .id("claim-editor-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .p_5()
                        .gap_3()
                        .when(!warnings.is_empty(), |el| {
                            el.child(Alert::warning(
                                "ed-warnings",
                                format!("수동 확인 필요: {}", warnings.join(" / ")),
                            ))
                        })
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("환자", &theme))
                                        .child(Input::new(&inputs.patient)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(140.))
                                        .gap_1()
                                        .child(muted_label("청구사유 (상해/질병)", &theme))
                                        .child(Input::new(&inputs.claim_type)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(140.))
                                        .gap_1()
                                        .child(muted_label("입원구분 (입원/통원)", &theme))
                                        .child(Input::new(&inputs.hospitalization)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .w(px(230.))
                                        .gap_1()
                                        .child(muted_label("치료기간", &theme))
                                        .child(Input::new(&inputs.treatment_period)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("진단명(사고 상세내용)", &theme))
                                        .child(Input::new(&inputs.diagnosis)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("사고경위 (상해 시)", &theme))
                                        .child(Input::new(&inputs.incident_desc)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(180.))
                                        .gap_1()
                                        .child(muted_label("사고장소", &theme))
                                        .child(Input::new(&inputs.incident_place)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(170.))
                                        .gap_1()
                                        .child(muted_label("사고일시", &theme))
                                        .child(Input::new(&inputs.incident_datetime)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("summary.yaml 미리보기", &theme))
                                .child(
                                    div()
                                        .id(eid("ed-yaml", &ed.claim_dir))
                                        .p_3()
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(theme.border)
                                        .bg(theme.secondary.opacity(0.4))
                                        .text_xs()
                                        .child(yaml_preview),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .px_5()
                        .py_3()
                        .justify_between()
                        .items_center()
                        .border_t_1()
                        .border_color(theme.border)
                        .child({
                            let ent = state_entity.clone();
                            let summary_copy = ed.summary;
                            Button::new("ed-copy-text")
                                .icon(IconName::Copy)
                                .label("청구 내용 복사")
                                .small()
                                .outline()
                                .on_click(move |_, _, cx| {
                                    let text = format_claim_clipboard_text(&summary_copy);
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                    ent.update(cx, |st, cx| {
                                        st.show_toast("청구 내용을 클립보드에 복사했습니다.", false);
                                        cx.notify();
                                    });
                                })
                        })
                        .child(
                            h_flex()
                                .gap_2()
                                .child({
                                    let ent = state_entity.clone();
                                    Button::new("ed-cancel")
                                        .label("닫기")
                                        .small()
                                        .ghost()
                                        .on_click(move |_, _, cx| {
                                            ent.update(cx, |st, cx| {
                                                st.claim_editor = None;
                                                cx.notify();
                                            });
                                        })
                                })
                                .child({
                                    let ent = state_entity.clone();
                                    let p_inp = inputs.patient.clone();
                                    let ct_inp = inputs.claim_type.clone();
                                    let h_inp = inputs.hospitalization.clone();
                                    let tp_inp = inputs.treatment_period.clone();
                                    let d_inp = inputs.diagnosis.clone();
                                    let id_inp = inputs.incident_desc.clone();
                                    let ip_inp = inputs.incident_place.clone();
                                    let idt_inp = inputs.incident_datetime.clone();
                                    Button::new("ed-save")
                                        .icon(IconName::Check)
                                        .label("변경사항 저장")
                                        .small()
                                        .primary()
                                        .on_click(move |_, _, cx| {
                                            let opt_str = |e: &Entity<InputState>, cx: &App| {
                                                let v = e.read(cx).value().trim().to_string();
                                                (!v.is_empty()).then_some(v)
                                            };
                                            let patient = opt_str(&p_inp, cx);
                                            let claim_type = opt_str(&ct_inp, cx);
                                            let hospitalization = opt_str(&h_inp, cx);
                                            let treatment_period = opt_str(&tp_inp, cx);
                                            let raw_diag = opt_str(&d_inp, cx);
                                            let diagnosis = format_diagnosis(raw_diag.as_deref());
                                            let incident_desc = opt_str(&id_inp, cx);
                                            let incident_place = opt_str(&ip_inp, cx);
                                            let incident_datetime = opt_str(&idt_inp, cx);

                                            ent.update(cx, |st, cx| {
                                                let Some(mut ed_state) = st.claim_editor.take() else {
                                                    return;
                                                };
                                                ed_state.summary.patient = patient;
                                                ed_state.summary.claim_type = claim_type;
                                                ed_state.summary.hospitalization = hospitalization;
                                                ed_state.summary.treatment_period = treatment_period;
                                                ed_state.summary.diagnosis = diagnosis;
                                                ed_state.summary.incident_desc = incident_desc;
                                                ed_state.summary.incident_place = incident_place;
                                                ed_state.summary.incident_datetime = incident_datetime;
                                                ed_state.summary.meta.warnings = None;

                                                match st.engine.update_claim_summary(
                                                    ed_state.job_id,
                                                    ed_state.claim_dir,
                                                    ed_state.summary,
                                                ) {
                                                    Ok(()) => {
                                                        st.show_toast(
                                                            "청구 요약(summary.yaml)을 저장했습니다.",
                                                            false,
                                                        );
                                                    }
                                                    Err(err) => {
                                                        st.show_toast(
                                                            format!("저장 실패: {err}"),
                                                            true,
                                                        );
                                                    }
                                                }
                                                cx.notify();
                                            });
                                        })
                                }),
                        ),
                ),
        )
}

fn render_confirm_delete_modal(
    state_entity: &Entity<AppState>,
    del: crate::state::ConfirmDeleteState,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    div()
        .id("confirm-del-backdrop")
        .absolute()
        .inset_0()
        .bg(theme.background.opacity(0.82))
        .p_6()
        .flex()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .id("confirm-del-card")
                .w(px(440.))
                .p_5()
                .gap_4()
                .rounded(px(12.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(IconName::TriangleAlert)
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .child(format!("작업 #{} 영구 삭제", del.job_id)),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "업로드 원본 서류 {}장과 생성된 청구 폴더 {}건(summary.yaml 포함)이 로컬 디스크에서 영구 삭제됩니다.",
                            del.file_count, del.claim_count
                        )),
                )
                .child(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child({
                            let ent = state_entity.clone();
                            Button::new("del-cancel")
                                .label("취소")
                                .small()
                                .outline()
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        st.confirm_delete = None;
                                        cx.notify();
                                    });
                                })
                        })
                        .child({
                            let ent = state_entity.clone();
                            let jid = del.job_id;
                            Button::new("del-confirm")
                                .icon(IconName::Delete)
                                .label("영구 삭제")
                                .small()
                                .danger()
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        st.confirm_delete = None;
                                        st.engine.clone().delete_job(jid.clone());
                                        cx.notify();
                                    });
                                })
                        }),
                ),
        )
}
