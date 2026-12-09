use crate::state::{AcpTestStatus, AppState, OpenAiTestStatus};
use crate::views::ui::{
    ChoiceItem, choice_item, choice_select, eid, muted_label, new_choice_select, page_header,
    section, sync_choice_select,
};
use claim_core::config::{AcpPreset, AiTransportMode};
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::select::{SearchableVec, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct AiSettingsInputs {
    pub acp_command: Entity<InputState>,
    pub acp_args: Entity<InputState>,
    pub acp_env: Entity<TextareaState>,
    pub acp_timeout: Entity<InputState>,
    pub acp_model_custom: Entity<InputState>,
    pub acp_model_select: Entity<SelectState<SearchableVec<ChoiceItem>>>,

    pub openai_base_url: Entity<InputState>,
    pub openai_model: Entity<InputState>,
    pub openai_api_key: Entity<InputState>,
    pub openai_max_tokens: Entity<InputState>,
    pub openai_effort: Entity<SelectState<SearchableVec<ChoiceItem>>>,
    pub max_images_per_call: Entity<InputState>,
}

impl AiSettingsInputs {
    pub fn new(state_entity: &Entity<AppState>, window: &mut Window, cx: &mut App) -> Self {
        let (cfg, key_val) = {
            let st = state_entity.read(cx);
            let k = st
                .engine
                .credentials()
                .get_openai_api_key()
                .unwrap_or_default();
            (st.config.clone(), k)
        };

        let acp_command = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("npx");
            s.set_value(cfg.acp.command.clone(), window, cx);
            s
        });
        let acp_args = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .placeholder("-y @zed-industries/claude-code-acp@latest");
            s.set_value(cfg.acp.args_display(), window, cx);
            s
        });
        let acp_env = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx).placeholder("KEY=VALUE (줄 단위)");
            s.set_value(cfg.acp.env_display(), window, cx);
            s
        });
        let acp_timeout = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("180");
            s.set_value(cfg.acp.timeout_secs.to_string(), window, cx);
            s
        });
        let acp_model_custom = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("에이전트 기본값 (비워두면 기본)");
            s.set_value(
                cfg.acp.selected_model.clone().unwrap_or_default(),
                window,
                cx,
            );
            s
        });
        let acp_model_select = new_choice_select(
            vec![choice_item("", "에이전트 기본값 사용")],
            cfg.acp.selected_model.as_deref().unwrap_or(""),
            true,
            window,
            cx,
        );

        let openai_base_url = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("http://127.0.0.1:11434/v1");
            s.set_value(cfg.openai.base_url.clone(), window, cx);
            s
        });
        let openai_model = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("qwen2.5vl");
            s.set_value(cfg.openai.vision_model.clone(), window, cx);
            s
        });
        let openai_api_key = cx.new(|cx| {
            let mut s = InputState::new(window, cx)
                .masked(true)
                .placeholder("로컬(localhost/127.0.0.1)은 키 없이 동작 · Keychain에 안전 저장");
            s.set_value(key_val, window, cx);
            s
        });
        let openai_max_tokens = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("16384");
            s.set_value(cfg.openai.max_tokens.to_string(), window, cx);
            s
        });
        let effort_items = vec![
            choice_item("low", "low (권장 - JSON 잘림 방지)"),
            choice_item("medium", "medium"),
            choice_item("high", "high"),
        ];
        let openai_effort = new_choice_select(
            effort_items,
            &cfg.openai.reasoning_effort,
            false,
            window,
            cx,
        );
        let max_images_per_call = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("10");
            s.set_value(cfg.max_images_per_call.to_string(), window, cx);
            s
        });

        Self {
            acp_command,
            acp_args,
            acp_env,
            acp_timeout,
            acp_model_custom,
            acp_model_select,
            openai_base_url,
            openai_model,
            openai_api_key,
            openai_max_tokens,
            openai_effort,
            max_images_per_call,
        }
    }

    pub fn sync_acp_models(
        &self,
        state_entity: &Entity<AppState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (selected, acp_test) = {
            let st = state_entity.read(cx);
            (
                st.config.acp.selected_model.clone().unwrap_or_default(),
                st.acp_test_status.clone(),
            )
        };
        if let AcpTestStatus::Connected(info) = acp_test {
            let mut items = vec![choice_item("", "에이전트 기본값 사용")];
            for m in &info.available_models {
                let label = if m.name == m.model_id {
                    m.model_id.clone()
                } else {
                    format!("{} ({})", m.name, m.model_id)
                };
                items.push(choice_item(m.model_id.clone(), label));
            }
            if !selected.is_empty() && !items.iter().any(|i| i.id == selected) {
                items.push(choice_item(
                    selected.clone(),
                    format!("{selected} (지정됨)"),
                ));
            }
            sync_choice_select(&self.acp_model_select, Some(items), &selected, window, cx);
        }
    }

    pub fn apply_to_config(&self, st: &mut AppState, cx: &mut App) -> Result<(), String> {
        st.config.acp.command = self.acp_command.read(cx).value().trim().to_string();
        let args_line = self.acp_args.read(cx).value().to_string();
        st.config.acp.set_args_from_line(&args_line)?;
        let env_text = self.acp_env.read(cx).value().to_string();
        st.config.acp.set_env_from_lines(&env_text);
        if let Ok(t) = self.acp_timeout.read(cx).value().trim().parse::<u64>() {
            st.config.acp.timeout_secs = t.clamp(30, 600);
        }

        let custom_model = self.acp_model_custom.read(cx).value().trim().to_string();
        if let AcpTestStatus::Connected(info) = &st.acp_test_status
            && !info.available_models.is_empty()
        {
            let sel = self
                .acp_model_select
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_default();
            st.config.acp.selected_model = (!sel.trim().is_empty()).then_some(sel);
        } else {
            st.config.acp.selected_model = (!custom_model.is_empty()).then_some(custom_model);
        }

        st.config.openai.base_url = self
            .openai_base_url
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        st.config.openai.vision_model = self.openai_model.read(cx).value().trim().to_string();
        if let Ok(tok) = self
            .openai_max_tokens
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
        {
            st.config.openai.max_tokens = tok.clamp(1024, 131072);
        }
        if let Some(eff) = self.openai_effort.read(cx).selected_value() {
            st.config.openai.reasoning_effort = eff.clone();
        }
        if let Ok(n) = self
            .max_images_per_call
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
        {
            st.config.max_images_per_call = n.clamp(1, 30);
        }

        let key = self.openai_api_key.read(cx).value().to_string();
        st.engine
            .credentials()
            .set_openai_api_key(&key)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn render_ai_settings(
    state_entity: &Entity<AppState>,
    inputs: &AiSettingsInputs,
    cx: &mut App,
) -> impl IntoElement {
    let s = state_entity.read(cx);
    let theme = cx.theme().clone();
    let mode = s.config.ai_transport;
    let preset = s.config.acp.preset;
    let enable_thinking = s.config.openai.enable_thinking;
    let is_local_openai = s.config.openai.is_local_endpoint();
    let acp_test = s.acp_test_status.clone();
    let openai_test = s.openai_test_status.clone();
    let selected_acp_model = s.config.acp.selected_model.clone();

    v_flex()
        .id("ai-settings-page")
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
                    "AI 비전 연결 설정",
                    Some(
                        "novelist-app 스타일의 ACP(Stdio) 로컬 에이전트 또는 OpenAI 호환 비전 API를 선택합니다."
                            .into(),
                    ),
                    &theme,
                ))
                .child({
                    let ent = state_entity.clone();
                    let inp_cmd = inputs.acp_command.clone();
                    let inp_args = inputs.acp_args.clone();
                    let inp_env = inputs.acp_env.clone();
                    let inp_to = inputs.acp_timeout.clone();
                    let inp_mc = inputs.acp_model_custom.clone();
                    let inp_ms = inputs.acp_model_select.clone();
                    let inp_url = inputs.openai_base_url.clone();
                    let inp_mod = inputs.openai_model.clone();
                    let inp_key = inputs.openai_api_key.clone();
                    let inp_tok = inputs.openai_max_tokens.clone();
                    let inp_eff = inputs.openai_effort.clone();
                    let inp_max = inputs.max_images_per_call.clone();
                    Button::new("ai-save-btn")
                        .icon(IconName::Check)
                        .label("설정 저장")
                        .small()
                        .primary()
                        .on_click(move |_, window, cx| {
                            let tmp_inputs = AiSettingsInputs {
                                acp_command: inp_cmd.clone(),
                                acp_args: inp_args.clone(),
                                acp_env: inp_env.clone(),
                                acp_timeout: inp_to.clone(),
                                acp_model_custom: inp_mc.clone(),
                                acp_model_select: inp_ms.clone(),
                                openai_base_url: inp_url.clone(),
                                openai_model: inp_mod.clone(),
                                openai_api_key: inp_key.clone(),
                                openai_max_tokens: inp_tok.clone(),
                                openai_effort: inp_eff.clone(),
                                max_images_per_call: inp_max.clone(),
                            };
                            ent.update(cx, |st, cx| {
                                match tmp_inputs.apply_to_config(st, cx) {
                                    Ok(()) => {
                                        st.save_config(cx, Some(window));
                                        st.show_toast("AI 설정을 저장했습니다.", false);
                                    }
                                    Err(err) => {
                                        st.show_toast(format!("설정 저장 실패: {err}"), true);
                                    }
                                }
                                cx.notify();
                            });
                        })
                }),
        )
        .child(
            section(eid("ai-transport-sec", "mode"), "연결 방식 (AI Transport)").child(
                h_flex().gap_2().flex_wrap().children(
                    [AiTransportMode::AcpStdio, AiTransportMode::OpenAiHttp]
                        .into_iter()
                        .map(|m| {
                            let ent = state_entity.clone();
                            let active = mode == m;
                            let btn = Button::new(eid("ai-mode", format!("{m:?}")))
                                .small()
                                .label(m.korean_label());
                            let btn = if active { btn.primary() } else { btn.outline() };
                            btn.on_click(move |_, window, cx| {
                                ent.update(cx, |st, cx| {
                                    st.config.ai_transport = m;
                                    st.save_config(cx, Some(window));
                                    cx.notify();
                                });
                            })
                        }),
                ),
            ),
        )
        .when(mode == AiTransportMode::AcpStdio, |el| {
            el.child(
                section(eid("ai-acp-sec", "box"), "ACP (Agent Client Protocol · Stdio)").child(
                    v_flex()
                        .gap_3()
                        .child(
                            Alert::info(
                                "acp-privacy-sandbox",
                                "프라이버시 보호: ACP 에이전트는 읽기 전용(write_text_file 비활성) 및 현재 작업 폴더 범위로만 실행됩니다.",
                            ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("에이전트 프리셋", &theme))
                                .child(
                                    h_flex().gap_2().flex_wrap().children(
                                        AcpPreset::ALL.into_iter().map(|p| {
                                            let ent = state_entity.clone();
                                            let cmd_inp = inputs.acp_command.clone();
                                            let args_inp = inputs.acp_args.clone();
                                            let model_inp = inputs.acp_model_custom.clone();
                                            let active = preset == p;
                                            let btn = Button::new(eid("acp-preset", format!("{p:?}")))
                                                .small()
                                                .label(p.korean_label());
                                            let btn = if active { btn.primary() } else { btn.outline() };
                                            btn.on_click(move |_, window, cx| {
                                                ent.update(cx, |st, cx| {
                                                    st.config.acp.apply_preset(p);
                                                    let cmd = st.config.acp.command.clone();
                                                    let args = st.config.acp.args_display();
                                                    let sel = st
                                                        .config
                                                        .acp
                                                        .selected_model
                                                        .clone()
                                                        .unwrap_or_default();
                                                    cmd_inp.update(cx, |inp, cx| {
                                                        inp.set_value(cmd, window, cx)
                                                    });
                                                    args_inp.update(cx, |inp, cx| {
                                                        inp.set_value(args, window, cx)
                                                    });
                                                    model_inp.update(cx, |inp, cx| {
                                                        inp.set_value(sel, window, cx)
                                                    });
                                                    st.acp_test_status = AcpTestStatus::Idle;
                                                    st.save_config(cx, Some(window));
                                                    cx.notify();
                                                });
                                            })
                                        }),
                                    ),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .w(px(180.))
                                        .gap_1()
                                        .child(muted_label("실행 명령어 (Command)", &theme))
                                        .child(Input::new(&inputs.acp_command)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("인자 (Arguments)", &theme))
                                        .child(Input::new(&inputs.acp_args)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(110.))
                                        .gap_1()
                                        .child(muted_label("타임아웃(초)", &theme))
                                        .child(Input::new(&inputs.acp_timeout)),
                                ),
                        )
                        .child(muted_label(
                            "PATH에 있는 명령은 이름만 적어도 됩니다. 환경변수에 PATH를 적으면 그 경로에서 찾습니다.",
                            &theme,
                        ))
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("환경변수 (KEY=VALUE, 줄 단위)", &theme))
                                .child(Textarea::new(&inputs.acp_env).h(px(76.))),
                        )
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("지정 모델 ID (선택 · 비워두면 에이전트 기본값)", &theme))
                                        .child(Input::new(&inputs.acp_model_custom)),
                                )
                                .child({
                                    let ent = state_entity.clone();
                                    let inp_cmd = inputs.acp_command.clone();
                                    let inp_args = inputs.acp_args.clone();
                                    let inp_env = inputs.acp_env.clone();
                                    let inp_to = inputs.acp_timeout.clone();
                                    let inp_mc = inputs.acp_model_custom.clone();
                                    let inp_ms = inputs.acp_model_select.clone();
                                    let inp_url = inputs.openai_base_url.clone();
                                    let inp_mod = inputs.openai_model.clone();
                                    let inp_key = inputs.openai_api_key.clone();
                                    let inp_tok = inputs.openai_max_tokens.clone();
                                    let inp_eff = inputs.openai_effort.clone();
                                    let inp_max = inputs.max_images_per_call.clone();
                                    Button::new("acp-handshake-btn")
                                        .icon(IconName::Bot)
                                        .label("ACP 핸드셰이크 테스트 & 모델 조회")
                                        .secondary()
                                        .on_click(move |_, window, cx| {
                                            let tmp_inputs = AiSettingsInputs {
                                                acp_command: inp_cmd.clone(),
                                                acp_args: inp_args.clone(),
                                                acp_env: inp_env.clone(),
                                                acp_timeout: inp_to.clone(),
                                                acp_model_custom: inp_mc.clone(),
                                                acp_model_select: inp_ms.clone(),
                                                openai_base_url: inp_url.clone(),
                                                openai_model: inp_mod.clone(),
                                                openai_api_key: inp_key.clone(),
                                                openai_max_tokens: inp_tok.clone(),
                                                openai_effort: inp_eff.clone(),
                                                max_images_per_call: inp_max.clone(),
                                            };
                                            ent.update(cx, |st, cx| {
                                                if let Err(err) = tmp_inputs.apply_to_config(st, cx) {
                                                    st.acp_test_status = AcpTestStatus::Failed(err);
                                                    cx.notify();
                                                    return;
                                                }
                                                st.save_config(cx, Some(window));
                                                st.acp_test_status = AcpTestStatus::Testing;
                                                st.engine
                                                    .clone()
                                                    .test_acp_connection(st.config.acp.clone());
                                                cx.notify();
                                            });
                                        })
                                }),
                        )
                        .child(match acp_test {
                            AcpTestStatus::Idle => {
                                if let Some(m) = selected_acp_model.as_deref().filter(|s| !s.is_empty()) {
                                    muted_label(format!("현재 지정된 ACP 모델: {m}"), &theme)
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }
                            }
                            AcpTestStatus::Testing => h_flex()
                                .gap_2()
                                .items_center()
                                .child(Spinner::new().small())
                                .child(muted_label(
                                    "ACP 에이전트 프로세스를 실행해 initialize 및 모델 목록을 조회 중...",
                                    &theme,
                                ))
                                .into_any_element(),
                            AcpTestStatus::Connected(info) => {
                                let img_badge = if info.supports_image {
                                    "이미지 블록 지원"
                                } else {
                                    "스테이징 경로 전달"
                                };
                                v_flex()
                                    .id("acp-connected-panel")
                                    .gap_2()
                                    .child(Alert::success(
                                        "acp-test-ok",
                                        format!(
                                            "연결 성공: {} v{} (Protocol {}, {})",
                                            info.agent_name,
                                            info.agent_version,
                                            info.protocol_version,
                                            img_badge
                                        ),
                                    ))
                                    .when(!info.available_models.is_empty(), |box_el| {
                                        box_el.child(
                                            h_flex()
                                                .gap_3()
                                                .items_center()
                                                .child(muted_label("조회된 모델 선택:", &theme))
                                                .child(
                                                    div()
                                                        .w(px(320.))
                                                        .child(choice_select(&inputs.acp_model_select)),
                                                )
                                                .child(Tag::primary().outline().small().child(
                                                    format!("{}개 모델", info.available_models.len()),
                                                )),
                                        )
                                    })
                                    .into_any_element()
                            }
                            AcpTestStatus::Failed(err) => {
                                Alert::error("acp-test-fail", err).into_any_element()
                            }
                        }),
                ),
            )
        })
        .when(mode == AiTransportMode::OpenAiHttp, |el| {
            el.child(
                section(eid("ai-openai-sec", "box"), "OpenAI 호환 Vision API").child(
                    v_flex()
                        .gap_3()
                        .child(
                            h_flex().gap_2().flex_wrap().children(
                                [
                                    ("Ollama (로컬 :11434)", "http://127.0.0.1:11434/v1", "qwen2.5vl"),
                                    ("LM Studio (로컬 :1234)", "http://127.0.0.1:1234/v1", "qwen2.5-vl-7b"),
                                    ("LiteLLM / vLLM (:4000)", "http://127.0.0.1:4000/v1", "DeepSeek/deepseek-v4-flash-vision-exp"),
                                ]
                                .into_iter()
                                .enumerate()
                                .map(|(ix, (label, url, model))| {
                                    let ent = state_entity.clone();
                                    let u_inp = inputs.openai_base_url.clone();
                                    let m_inp = inputs.openai_model.clone();
                                    Button::new(eid("openai-preset", ix))
                                        .small()
                                        .outline()
                                        .label(label)
                                        .on_click(move |_, window, cx| {
                                            u_inp.update(cx, |i, cx| i.set_value(url, window, cx));
                                            m_inp.update(cx, |i, cx| i.set_value(model, window, cx));
                                            ent.update(cx, |st, cx| {
                                                st.config.openai.base_url = url.to_string();
                                                st.config.openai.vision_model = model.to_string();
                                                st.openai_test_status = OpenAiTestStatus::Idle;
                                                st.save_config(cx, Some(window));
                                                cx.notify();
                                            });
                                        })
                                }),
                            ),
                        )
                        .when(is_local_openai, |box_el| {
                            box_el.child(Alert::info(
                                "openai-local-note",
                                "로컬 엔드포인트(localhost / 127.0.0.1)는 API 키 없이 동작하며, 입력한 키는 macOS Keychain에만 암호화 저장됩니다.",
                            ))
                        })
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("Base URL", &theme))
                                        .child(Input::new(&inputs.openai_base_url)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .gap_1()
                                        .child(muted_label("Vision Model", &theme))
                                        .child(Input::new(&inputs.openai_model)),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(muted_label("API Key (macOS Keychain 저장)", &theme))
                                .child(Input::new(&inputs.openai_api_key).mask_toggle()),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .items_end()
                                .flex_wrap()
                                .child(
                                    v_flex()
                                        .w(px(140.))
                                        .gap_1()
                                        .child(muted_label("Max Tokens", &theme))
                                        .child(Input::new(&inputs.openai_max_tokens)),
                                )
                                .child(
                                    v_flex()
                                        .w(px(220.))
                                        .gap_1()
                                        .child(muted_label("Reasoning Effort", &theme))
                                        .child(choice_select(&inputs.openai_effort)),
                                )
                                .child(
                                    h_flex().gap_2().items_center().pb_1().child({
                                        let ent = state_entity.clone();
                                        Switch::new("openai-thinking-switch")
                                            .checked(enable_thinking)
                                            .label("Thinking 모드 유지")
                                            .on_click(move |checked, window, cx| {
                                                ent.update(cx, |st, cx| {
                                                    st.config.openai.enable_thinking = *checked;
                                                    st.save_config(cx, Some(window));
                                                    cx.notify();
                                                });
                                            })
                                    }),
                                )
                                .child({
                                    let ent = state_entity.clone();
                                    let u_inp = inputs.openai_base_url.clone();
                                    let m_inp = inputs.openai_model.clone();
                                    let k_inp = inputs.openai_api_key.clone();
                                    Button::new("openai-test-btn")
                                        .icon(IconName::Cpu)
                                        .label("연결 테스트")
                                        .secondary()
                                        .on_click(move |_, _, cx| {
                                            let url = u_inp.read(cx).value().trim().to_string();
                                            let model = m_inp.read(cx).value().trim().to_string();
                                            let key = k_inp.read(cx).value().to_string();
                                            ent.update(cx, |st, cx| {
                                                st.config.openai.base_url = url;
                                                st.config.openai.vision_model = model;
                                                st.openai_test_status = OpenAiTestStatus::Testing;
                                                st.engine.clone().test_openai_connection(
                                                    st.config.openai.clone(),
                                                    (!key.trim().is_empty()).then_some(key),
                                                );
                                                cx.notify();
                                            });
                                        })
                                }),
                        )
                        .child(match openai_test {
                            OpenAiTestStatus::Idle => div().into_any_element(),
                            OpenAiTestStatus::Testing => h_flex()
                                .gap_2()
                                .items_center()
                                .child(Spinner::new().small())
                                .child(muted_label("/models 엔드포인트 확인 중...", &theme))
                                .into_any_element(),
                            OpenAiTestStatus::Connected(info) => Alert::success(
                                "openai-test-ok",
                                format!(
                                    "연결 성공 ({}) · 사용 가능한 모델 {}개{}",
                                    info.base_url,
                                    info.available_models.len(),
                                    if info.available_models.is_empty() {
                                        String::new()
                                    } else {
                                        let preview: Vec<&str> = info
                                            .available_models
                                            .iter()
                                            .take(4)
                                            .map(String::as_str)
                                            .collect();
                                        format!(": {}", preview.join(", "))
                                    }
                                ),
                            )
                            .into_any_element(),
                            OpenAiTestStatus::Failed(err) => {
                                Alert::error("openai-test-fail", err).into_any_element()
                            }
                        }),
                ),
            )
        })
        .child(
            section(eid("ai-pipeline-sec", "opts"), "파이프라인 공통 옵션").child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        v_flex()
                            .w(px(180.))
                            .gap_1()
                            .child(muted_label("호출당 최대 이미지 수", &theme))
                            .child(Input::new(&inputs.max_images_per_call)),
                    )
                    .child(muted_label(
                        "이미지가 많을 경우 지정한 수 단위로 분할해 분류 후 통합합니다 (기본 10장).",
                        &theme,
                    )),
            ),
        )
}
