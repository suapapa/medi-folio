use crate::state::{
    AppState, ClaimEditorState, ConfirmDeleteState, JobFilter, LightboxItem, LightboxState,
};
use crate::views::ui::{
    eid, empty_state, format_relative_time, kcd_diagnosis_row, muted_label, page_header, section,
    status_tag,
};
use claim_core::imaging::{ensure_preview_image, thumbnail_path};
use claim_domain::models::{ClaimSummaryMeta, Job, JobStatus, is_supported_image_path};
use claim_domain::normalize::mask_patient_name;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};

pub fn pick_and_submit_documents(state_entity: &Entity<AppState>, cx: &mut App) {
    let ent = state_entity.clone();
    let engine = state_entity.read(cx).engine.clone();
    cx.spawn(async move |cx| {
        let picked = rfd::AsyncFileDialog::new()
            .set_title("병원·약국 서류 사진 선택")
            .add_filter(
                "이미지 파일",
                &[
                    "jpg", "jpeg", "png", "webp", "heic", "heif", "bmp", "tif", "tiff",
                ],
            )
            .pick_files()
            .await;

        let Some(handles) = picked else {
            return;
        };
        let paths: Vec<PathBuf> = handles
            .into_iter()
            .map(|h| h.path().to_path_buf())
            .filter(|p| is_supported_image_path(p))
            .collect();
        if paths.is_empty() {
            cx.update(|cx| {
                ent.update(cx, |st, cx| {
                    st.show_toast("선택한 파일 중 지원되는 이미지가 없습니다.", true);
                    cx.notify();
                });
            });
            return;
        }

        let count = paths.len();
        let res = cx
            .background_executor()
            .spawn(async move { engine.submit_files(paths) })
            .await;

        cx.update(|cx| {
            ent.update(cx, |st, cx| {
                match res {
                    Ok(job) => st.show_toast(
                        format!("{count}장의 서류를 접수했습니다 (#{}).", job.id),
                        false,
                    ),
                    Err(err) => st.show_toast(format!("서류 접수 실패: {err}"), true),
                }
                cx.notify();
            });
        });
    })
    .detach();
}

pub fn render_claims(
    state_entity: &Entity<AppState>,
    search_input: &Entity<InputState>,
    cx: &mut App,
) -> impl IntoElement {
    let s = state_entity.read(cx);
    let theme = cx.theme().clone();
    let total_jobs = s.jobs.len();
    let filter_ix = match s.job_filter {
        JobFilter::All => 0,
        JobFilter::Active => 1,
        JobFilter::Done => 2,
        JobFilter::Failed => 3,
    };
    let query_lower = s.search_query.trim().to_lowercase();
    let filtered_jobs: Vec<Job> = s
        .jobs
        .iter()
        .filter(|job| s.job_filter.matches(job))
        .filter(|job| job_matches_query(job, &query_lower))
        .cloned()
        .collect();
    let mask_names = s.config.privacy_mask_patient_names;
    let active_data_dir = s.active_data_dir.clone();
    let expanded_logs = s.expanded_logs.clone();
    let job_logs = s.job_logs.clone();
    let ai_label = format!(
        "{} · {}",
        s.config.ai_transport.korean_label(),
        match s.config.ai_transport {
            claim_core::config::AiTransportMode::AcpStdio => {
                s.config
                    .acp
                    .selected_model
                    .as_deref()
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| s.config.acp.preset.korean_label())
                    .to_string()
            }
            claim_core::config::AiTransportMode::OpenAiHttp => {
                s.config.openai.vision_model.clone()
            }
        }
    );

    v_flex()
        .id("claims-page")
        .gap_4()
        .w_full()
        .min_w_0()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .justify_between()
                .items_start()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(page_header(
                            "청구 처리 내역",
                            Some(
                                format!(
                                    "로컬 전용 저장소 · {} · {total_jobs}개 작업",
                                    ai_label
                                )
                                .into(),
                            ),
                            &theme,
                        )),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_shrink_0()
                        .items_center()
                        .child({
                            let ent = state_entity.clone();
                            Button::new("claims-refresh")
                                .icon(IconName::RefreshCw)
                                .label("새로고침")
                                .small()
                                .outline()
                                .on_click(move |_, _, cx| {
                                    ent.update(cx, |st, cx| {
                                        st.refresh_jobs();
                                        st.show_toast("작업 목록을 새로고침했습니다.", false);
                                        cx.notify();
                                    });
                                })
                        })
                        .child({
                            let ent = state_entity.clone();
                            Button::new("claims-add-docs")
                                .icon(IconName::Plus)
                                .label("서류 추가 (⌘O)")
                                .small()
                                .primary()
                                .on_click(move |_, _, cx| {
                                    pick_and_submit_documents(&ent, cx);
                                })
                        }),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .flex_wrap()
                .items_center()
                .child({
                    let ent = state_entity.clone();
                    TabBar::new("claims-filter-bar")
                        .segmented()
                        .flex_shrink_0()
                        .selected_index(filter_ix)
                        .on_click(move |ix, _, cx| {
                            ent.update(cx, |st, cx| {
                                st.job_filter = match *ix {
                                    1 => JobFilter::Active,
                                    2 => JobFilter::Done,
                                    3 => JobFilter::Failed,
                                    _ => JobFilter::All,
                                };
                                cx.notify();
                            });
                        })
                        .child(Tab::new().label("전체"))
                        .child(Tab::new().label("진행중"))
                        .child(Tab::new().label("완료"))
                        .child(Tab::new().label("오류"))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .child(Input::new(search_input).small()),
                )
                .child({
                    let ent = state_entity.clone();
                    let s_inp = search_input.clone();
                    Button::new("claims-search-apply")
                        .icon(IconName::Search)
                        .label("검색")
                        .small()
                        .outline()
                        .on_click(move |_, _, cx| {
                            let q = s_inp.read(cx).value().to_string();
                            ent.update(cx, |st, cx| {
                                st.search_query = q;
                                cx.notify();
                            });
                        })
                }),
        )
        .when(total_jobs > 0, |el| {
            let ent = state_entity.clone();
            el.child(
                div()
                    .id("claims-drop-banner")
                    .w_full()
                    .px_4()
                    .py_3()
                    .rounded(px(8.))
                    .border_1()
                    .border_dashed()
                    .border_color(theme.border)
                    .bg(theme.secondary.opacity(0.45))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        pick_and_submit_documents(&ent, cx);
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .child(IconName::FileText)
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child("병원·약국 서류 사진을 창 어디에나 끌어다 놓거나 클릭하여 접수하세요"),
                                    ),
                            )
                            .child(
                                muted_label(
                                    "진단서 · 소견서 · 처방전 · 영수증 (JPG · PNG · HEIC · WebP)",
                                    &theme,
                                ),
                            ),
                    ),
            )
        })
        .child(if total_jobs == 0 {
            let ent = state_entity.clone();
            section(eid("claims-empty-box", "main"), "서류 접수 시작")
                .child(
                    v_flex()
                        .id("claims-empty-inner")
                        .py_6()
                        .gap_4()
                        .items_center()
                        .child(empty_state(
                            "접수된 병원·약국 서류가 없습니다",
                            Some(
                                "서류 사진을 창에 끌어다 놓거나 아래 버튼을 눌러 진단서, 처방전, 진료비 영수증을 선택하세요. 모든 원본과 요약 파일은 로컬 폴더에만 저장됩니다."
                                    .into(),
                            ),
                        ))
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .justify_center()
                                .children(
                                    ["진단서", "소견서", "처방전", "진료비 영수증", "세부내역서"]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(ix, pill)| {
                                            div()
                                                .id(eid("doc-pill", ix))
                                                .child(Tag::secondary().small().child(pill))
                                        }),
                                ),
                        )
                        .child(
                            Button::new("empty-add-docs")
                                .icon(IconName::Plus)
                                .label("첫 번째 서류 접수하기")
                                .primary()
                                .on_click(move |_, _, cx| {
                                    pick_and_submit_documents(&ent, cx);
                                }),
                        ),
                )
                .into_any_element()
        } else if filtered_jobs.is_empty() {
            section(eid("claims-filter-empty", "box"), "검색 결과")
                .child(empty_state(
                    "조건에 맞는 청구 작업이 없습니다",
                    Some("필터 또는 검색어를 변경해 보세요.".into()),
                ))
                .into_any_element()
        } else {
            v_flex()
                .id("jobs-list")
                .gap_4()
                .w_full()
                .min_w_0()
                .children(filtered_jobs.into_iter().map(|job| {
                    render_job_card(
                        state_entity,
                        &job,
                        &active_data_dir,
                        mask_names,
                        expanded_logs.contains(&job.id),
                        job_logs.get(&job.id).map_or(&[][..], Vec::as_slice),
                        &theme,
                    )
                }))
                .into_any_element()
        })
}

fn job_matches_query(job: &Job, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    if job.id.to_lowercase().contains(query_lower) {
        return true;
    }
    if job
        .files
        .iter()
        .any(|f| f.original.to_lowercase().contains(query_lower))
    {
        return true;
    }
    job.claims.iter().any(|c| {
        c.patient.to_lowercase().contains(query_lower)
            || c.diagnosis
                .as_deref()
                .is_some_and(|d| d.to_lowercase().contains(query_lower))
            || c.dir.to_lowercase().contains(query_lower)
    })
}

fn render_job_card(
    state_entity: &Entity<AppState>,
    job: &Job,
    data_dir: &Path,
    mask_names: bool,
    log_open: bool,
    logs: &[String],
    theme: &Theme,
) -> impl IntoElement + use<> {
    let job_id = job.id.clone();
    let job_dir = data_dir.join("uploads").join(&job.id);
    let thumb_cache = job_dir.join(".thumbnails");
    let active = job.status.is_active();

    let gallery_items: Vec<LightboxItem> = job
        .files
        .iter()
        .map(|f| {
            let orig = job_dir.join(&f.saved);
            let preview = ensure_preview_image(&orig).unwrap_or_else(|_| orig.clone());
            LightboxItem {
                preview_path: preview,
                original_path: orig,
                title: if f.original.is_empty() {
                    f.saved.clone()
                } else {
                    f.original.clone()
                },
            }
        })
        .collect();

    GroupBox::new()
        .id(eid("job-card", &job.id))
        .outline()
        .w_full()
        .min_w_0()
        .child(
            v_flex()
                .id(eid("job-body", &job.id))
                .gap_3()
                .w_full()
                .min_w_0()
                // Header row
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .flex_wrap()
                                .child(status_tag(job.status))
                                .child(
                                    Tag::secondary()
                                        .outline()
                                        .small()
                                        .child(format!("#{}", job.id)),
                                )
                                .child(muted_label(format!("서류 {}장", job.files.len()), theme))
                                .child(muted_label(format_relative_time(&job.created_at), theme)),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .flex_shrink_0()
                                .when(!logs.is_empty(), |el| {
                                    let ent = state_entity.clone();
                                    let jid = job_id.clone();
                                    el.child(
                                        Button::new(eid("job-log-btn", &job.id))
                                            .small()
                                            .ghost()
                                            .label(if log_open {
                                                "AI 로그 숨김"
                                            } else {
                                                "AI 로그"
                                            })
                                            .on_click(move |_, _, cx| {
                                                ent.update(cx, |st, cx| {
                                                    if !st.expanded_logs.remove(&jid) {
                                                        st.expanded_logs.insert(jid.clone());
                                                    }
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                })
                                .when(job.status == JobStatus::Failed, |el| {
                                    let ent = state_entity.clone();
                                    let jid = job_id.clone();
                                    el.child(
                                        Button::new(eid("job-retry-btn", &job.id))
                                            .icon(IconName::RefreshCw)
                                            .label("재시도")
                                            .small()
                                            .outline()
                                            .on_click(move |_, _, cx| {
                                                ent.update(cx, |st, cx| {
                                                    if let Err(err) =
                                                        st.engine.clone().retry_job(jid.clone())
                                                    {
                                                        st.show_toast(
                                                            format!("재시도 실패: {err}"),
                                                            true,
                                                        );
                                                    }
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                })
                                .child({
                                    let ent = state_entity.clone();
                                    let jid = job_id;
                                    let file_count = job.files.len();
                                    let claim_count = job.claims.len();
                                    Button::new(eid("job-del-btn", &job.id))
                                        .icon(IconName::Delete)
                                        .label("삭제")
                                        .small()
                                        .danger()
                                        .outline()
                                        .on_click(move |_, _, cx| {
                                            ent.update(cx, |st, cx| {
                                                st.confirm_delete = Some(ConfirmDeleteState {
                                                    job_id: jid.clone(),
                                                    file_count,
                                                    claim_count,
                                                });
                                                cx.notify();
                                            });
                                        })
                                }),
                        ),
                )
                // Progress / Completion row
                .when(active || job.status == JobStatus::Done, |el| {
                    let msg = if job.status == JobStatus::Done {
                        format!("완료 · 청구 {}건 정리됨", job.claims.len())
                    } else if job.progress.is_empty() {
                        job.status.korean_label().to_string()
                    } else {
                        job.progress.clone()
                    };
                    el.child(
                        v_flex()
                            .id(eid("job-prog", &job.id))
                            .gap_2()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded(px(6.))
                            .bg(theme.secondary.opacity(0.45))
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .when(active, |row| row.child(Spinner::new().small()))
                                    .when(job.status == JobStatus::Done, |row| {
                                        row.child(IconName::CircleCheck)
                                    })
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(msg.clone()),
                                    ),
                            )
                            .when(active, |box_el| {
                                box_el.child(
                                    Progress::new(eid("job-prog-bar", &job.id))
                                        .xsmall()
                                        .loading(true)
                                        .w_full()
                                        .accessibility_label(msg),
                                )
                            }),
                    )
                })
                // Live AI / ACP activity log
                .when(log_open && !logs.is_empty(), |el| {
                    let text = logs
                        .iter()
                        .rev()
                        .take(15)
                        .cloned()
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n");
                    el.child(
                        div()
                            .id(eid("job-logs-box", &job.id))
                            .p_2p5()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(text),
                    )
                })
                // Error box
                .when_some(job.error.as_ref(), |el, err_msg| {
                    el.child(Alert::error(eid("job-err", &job.id), err_msg.clone()))
                })
                // Uploaded source document thumbnail strip
                .when(!job.files.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .gap_1p5()
                            .child(muted_label("업로드된 원본 서류", theme))
                            .child(
                                h_flex()
                                    .id(eid("job-thumbs", &job.id))
                                    .gap_2()
                                    .flex_wrap()
                                    .children(job.files.iter().enumerate().map(|(ix, file)| {
                                        let orig_path = job_dir.join(&file.saved);
                                        let thumb = thumbnail_path(&orig_path, Some(&thumb_cache));
                                        let display_path = if thumb.is_file() {
                                            thumb
                                        } else {
                                            ensure_preview_image(&orig_path)
                                                .unwrap_or_else(|_| orig_path.clone())
                                        };
                                        let items = gallery_items.clone();
                                        let ent = state_entity.clone();
                                        div()
                                            .id(eid("orig-thumb", format!("{}-{ix}", job.id)))
                                            .w(px(64.))
                                            .h(px(64.))
                                            .rounded(px(6.))
                                            .overflow_hidden()
                                            .border_1()
                                            .border_color(theme.border)
                                            .bg(theme.secondary)
                                            .cursor_pointer()
                                            .on_click(move |_, _, cx| {
                                                ent.update(cx, |st, cx| {
                                                    st.lightbox = Some(LightboxState {
                                                        items: items.clone(),
                                                        index: ix,
                                                    });
                                                    cx.notify();
                                                });
                                            })
                                            .child(
                                                img(display_path)
                                                    .size_full()
                                                    .object_fit(ObjectFit::Cover),
                                            )
                                    })),
                            ),
                    )
                })
                // Classified claim cards
                .when(!job.claims.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .gap_2()
                            .w_full()
                            .min_w_0()
                            .child(
                                h_flex().justify_between().items_center().child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.muted_foreground)
                                        .child(format!(
                                            "자동 분류된 청구 건 ({}건)",
                                            job.claims.len()
                                        )),
                                ),
                            )
                            .children(job.claims.iter().enumerate().map(|(cix, claim)| {
                                render_claim_card(
                                    state_entity,
                                    &job.id,
                                    cix,
                                    claim,
                                    data_dir,
                                    mask_names,
                                    theme,
                                )
                            })),
                    )
                }),
        )
}

fn render_claim_card(
    state_entity: &Entity<AppState>,
    job_id: &str,
    claim_ix: usize,
    claim: &ClaimSummaryMeta,
    data_dir: &Path,
    mask_names: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let claim_dir = data_dir.join("claims").join(&claim.dir);
    let is_injury = claim.claim_type == "상해";
    let accent_color = if is_injury {
        theme.warning
    } else {
        theme.primary
    };
    let patient_display = if mask_names {
        mask_patient_name(&claim.patient)
    } else if claim.patient.trim().is_empty() {
        "알수없음".to_string()
    } else {
        claim.patient.clone()
    };

    let gallery_items: Vec<LightboxItem> = claim
        .images
        .iter()
        .map(|name| {
            let file_path = claim_dir.join(name);
            let resolved = std::fs::canonicalize(&file_path).unwrap_or_else(|_| file_path.clone());
            let preview = ensure_preview_image(&resolved).unwrap_or_else(|_| resolved.clone());
            LightboxItem {
                preview_path: preview,
                original_path: resolved,
                title: format!("{} / {}", claim.dir, name),
            }
        })
        .collect();

    let has_warnings = claim.warnings.as_ref().is_some_and(|w| !w.is_empty());

    GroupBox::new()
        .id(eid("claim-card", format!("{job_id}-{claim_ix}")))
        .fill()
        .w_full()
        .min_w_0()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_3()
                .items_stretch()
                .child(
                    div()
                        .w(px(4.))
                        .rounded(px(2.))
                        .bg(accent_color)
                        .flex_shrink_0(),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.))
                                                .bg(accent_color.opacity(0.15))
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(accent_color)
                                                .child(format!("#{}", claim_ix + 1)),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_weight(FontWeight::BOLD)
                                                .child(patient_display),
                                        )
                                        .child(if is_injury {
                                            Tag::warning().small().child("상해")
                                        } else {
                                            Tag::info().small().child("질병")
                                        })
                                        .child(Tag::secondary().outline().small().child(
                                            if claim.hospitalization.is_empty() {
                                                "통원".to_string()
                                            } else {
                                                claim.hospitalization.clone()
                                            },
                                        ))
                                        .when(has_warnings, |el| {
                                            el.child(
                                                Tag::warning().outline().small().child("수동 확인"),
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .flex_shrink_0()
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .items_center()
                                                .child(IconName::Calendar)
                                                .child(muted_label(claim.display_period(), theme)),
                                        )
                                        .child({
                                            let ent = state_entity.clone();
                                            let jid = job_id.to_string();
                                            let cdir_name = claim.dir.clone();
                                            Button::new(eid(
                                                "claim-edit",
                                                format!("{job_id}-{claim_ix}"),
                                            ))
                                            .icon(IconName::FileText)
                                            .label("상세·편집")
                                            .small()
                                            .outline()
                                            .on_click(
                                                move |_, _, cx| {
                                                    ent.update(cx, |st, cx| {
                                                        match st
                                                            .engine
                                                            .read_claim_summary(&cdir_name)
                                                        {
                                                            Ok(summary) => {
                                                                st.claim_editor =
                                                                    Some(ClaimEditorState {
                                                                        job_id: jid.clone(),
                                                                        claim_dir: cdir_name
                                                                            .clone(),
                                                                        summary,
                                                                    });
                                                                st.editor_sync_gen = st
                                                                    .editor_sync_gen
                                                                    .wrapping_add(1);
                                                            }
                                                            Err(err) => {
                                                                st.show_toast(
                                                                format!(
                                                                    "summary.yaml 읽기 실패: {err}"
                                                                ),
                                                                true,
                                                            );
                                                            }
                                                        }
                                                        cx.notify();
                                                    });
                                                },
                                            )
                                        })
                                        .child({
                                            let ent = state_entity.clone();
                                            let cdir_name = claim.dir.clone();
                                            Button::new(eid(
                                                "claim-zip",
                                                format!("{job_id}-{claim_ix}"),
                                            ))
                                            .icon(IconName::Copy)
                                            .label("ZIP 내보내기")
                                            .small()
                                            .primary()
                                            .on_click(
                                                move |_, _, cx| {
                                                    let engine = ent.read(cx).engine.clone();
                                                    let dir_name = cdir_name.clone();
                                                    let default_zip = format!("{cdir_name}.zip");
                                                    cx.spawn(async move |_cx| {
                                                        let picked = rfd::AsyncFileDialog::new()
                                                            .set_title("청구 자료 ZIP 저장")
                                                            .set_file_name(&default_zip)
                                                            .add_filter("ZIP 아카이브", &["zip"])
                                                            .save_file()
                                                            .await;
                                                        if let Some(handle) = picked {
                                                            engine.export_claim_zip(
                                                                dir_name,
                                                                handle.path().to_path_buf(),
                                                            );
                                                        }
                                                    })
                                                    .detach();
                                                },
                                            )
                                        })
                                        .child({
                                            let dir_open = claim_dir.clone();
                                            Button::new(eid(
                                                "claim-open-dir",
                                                format!("{job_id}-{claim_ix}"),
                                            ))
                                            .icon(IconName::FolderOpen)
                                            .label("폴더")
                                            .small()
                                            .ghost()
                                            .on_click(
                                                move |_, _, _| {
                                                    let _ = open::that(&dir_open);
                                                },
                                            )
                                        }),
                                ),
                        )
                        .child(kcd_diagnosis_row(
                            &format!("{job_id}-{claim_ix}"),
                            claim.diagnosis.as_deref(),
                            theme,
                        ))
                        .when(!claim.images.is_empty(), |el| {
                            el.child(
                                h_flex()
                                    .id(eid("claim-thumbs", format!("{job_id}-{claim_ix}")))
                                    .gap_2()
                                    .flex_wrap()
                                    .children(claim.images.iter().enumerate().map(
                                        |(iix, img_name)| {
                                            let link_path = claim_dir.join(img_name);
                                            let resolved = std::fs::canonicalize(&link_path)
                                                .unwrap_or_else(|_| link_path.clone());
                                            let thumb = thumbnail_path(&resolved, None);
                                            let display = if thumb.is_file() {
                                                thumb
                                            } else {
                                                ensure_preview_image(&resolved)
                                                    .unwrap_or_else(|_| resolved.clone())
                                            };
                                            let items = gallery_items.clone();
                                            let ent = state_entity.clone();
                                            div()
                                                .id(eid(
                                                    "claim-thumb",
                                                    format!("{job_id}-{claim_ix}-{iix}"),
                                                ))
                                                .relative()
                                                .w(px(56.))
                                                .h(px(56.))
                                                .rounded(px(6.))
                                                .overflow_hidden()
                                                .border_1()
                                                .border_color(theme.border)
                                                .bg(theme.background)
                                                .cursor_pointer()
                                                .on_click(move |_, _, cx| {
                                                    ent.update(cx, |st, cx| {
                                                        st.lightbox = Some(LightboxState {
                                                            items: items.clone(),
                                                            index: iix,
                                                        });
                                                        cx.notify();
                                                    });
                                                })
                                                .child(
                                                    img(display)
                                                        .size_full()
                                                        .object_fit(ObjectFit::Cover),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .bottom(px(2.))
                                                        .right(px(2.))
                                                        .px_1()
                                                        .rounded(px(3.))
                                                        .bg(theme.background.opacity(0.85))
                                                        .text_xs()
                                                        .font_weight(FontWeight::BOLD)
                                                        .child(format!("{}", iix + 1)),
                                                )
                                        },
                                    )),
                            )
                        }),
                ),
        )
}
