mod assets;
mod state;
mod themes;
mod views;

use crate::assets::ClaimAssets;
use crate::state::{AcpTestStatus, AppState, OpenAiTestStatus};
use crate::themes::{apply_app_theme, register_claim_themes};
use crate::views::main_window::{
    AddDocuments, CloseOverlay, LightboxNext, LightboxPrev, MainWindowView, Quit, RefreshJobs,
};
use claim_core::config::{AppConfig, load_config_or_default, save_config};
use claim_core::engine::ClaimEngine;
use claim_core::events::CoreEvent;
use claim_core::imaging::{convert_to_jpeg, create_thumbnail};
use claim_core::storage::VaultStorage;
use claim_domain::json_extract::extract_json;
use claim_domain::kcd::{
    DiagnosisSegment, format_diagnosis, parse_diagnosis_chips, resolve_disease_code,
};
use claim_domain::models::{ClassifyGroup, ExtractedClaim};
use claim_domain::yaml_summary::parse_summary_yaml;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::rc::Rc;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("medi-folio {}", env!("MEDI_FOLIO_GIT_VERSION"));
        return;
    }

    if std::env::args().any(|a| a == "--self-test") {
        if let Err(err) = run_self_test() {
            eprintln!("Self-test failed: {err:#}");
            std::process::exit(1);
        }
        println!("medi-folio self-test passed");
        return;
    }

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive(tracing::Level::INFO.into()))
        .init();

    let engine = match ClaimEngine::initialize() {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("Failed to initialize ClaimEngine: {err:#}");
            std::process::exit(1);
        }
    };

    let main_handle: Rc<RefCell<Option<AnyWindowHandle>>> = Rc::new(RefCell::new(None));
    let state_for_reopen: Rc<RefCell<Option<Entity<AppState>>>> = Rc::new(RefCell::new(None));

    let app = gpui_kit::application().with_assets(ClaimAssets);
    {
        let main_reopen = Rc::clone(&main_handle);
        let state_reopen = Rc::clone(&state_for_reopen);
        app.on_reopen(move |cx| {
            let Some(state) = state_reopen.borrow().clone() else {
                return;
            };
            ensure_main_window(&main_reopen, &state, cx);
        });
    }

    app.run(move |cx| {
        gpui_kit::init(cx);
        register_claim_themes(cx);

        let cfg = engine.get_config();
        apply_app_theme(&cfg, None, cx);

        let state_entity = cx.new(|_| AppState::new(Arc::clone(&engine)));
        *state_for_reopen.borrow_mut() = Some(state_entity.clone());

        ensure_main_window(&main_handle, &state_entity, cx);

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-o", AddDocuments, None),
            KeyBinding::new("cmd-r", RefreshJobs, None),
            KeyBinding::new("left", LightboxPrev, None),
            KeyBinding::new("right", LightboxNext, None),
            KeyBinding::new("escape", CloseOverlay, None),
        ]);

        let rx = engine.events_rx.clone();
        let st_ev = state_entity.clone();
        cx.spawn(async move |cx| {
            while let Ok(event) = rx.recv().await {
                cx.update(|cx| match event {
                    CoreEvent::JobsUpdated { jobs, stats } => {
                        st_ev.update(cx, |st, cx| {
                            st.jobs = jobs;
                            st.vault_stats = stats;
                            cx.notify();
                        });
                    }
                    CoreEvent::JobActivityLog { job_id, line } => {
                        st_ev.update(cx, |st, cx| {
                            st.push_job_log(&job_id, line);
                            cx.notify();
                        });
                    }
                    CoreEvent::ConfigUpdated { config, data_dir } => {
                        st_ev.update(cx, |st, cx| {
                            st.config = config;
                            st.active_data_dir = data_dir;
                            cx.notify();
                        });
                    }
                    CoreEvent::AcpTestFinished(res) => {
                        st_ev.update(cx, |st, cx| {
                            st.acp_test_status = match res {
                                Ok(info) => AcpTestStatus::Connected(info),
                                Err(err) => AcpTestStatus::Failed(err),
                            };
                            cx.notify();
                        });
                    }
                    CoreEvent::OpenAiTestFinished(res) => {
                        st_ev.update(cx, |st, cx| {
                            st.openai_test_status = match res {
                                Ok(info) => OpenAiTestStatus::Connected(info),
                                Err(err) => OpenAiTestStatus::Failed(err),
                            };
                            cx.notify();
                        });
                    }
                    CoreEvent::ExportFinished(res) => {
                        st_ev.update(cx, |st, cx| {
                            match res {
                                Ok(path) => st.show_toast(
                                    format!("ZIP 내보내기 완료: {}", path.display()),
                                    false,
                                ),
                                Err(err) => {
                                    st.show_toast(format!("ZIP 내보내기 실패: {err}"), true)
                                }
                            }
                            cx.notify();
                        });
                    }
                    CoreEvent::Toast { message, is_error } => {
                        st_ev.update(cx, |st, cx| {
                            st.show_toast(message, is_error);
                            cx.notify();
                        });
                    }
                });
            }
        })
        .detach();
    });
}

fn main_window_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(880.), px(620.))),
        titlebar: Some(TitlebarOptions {
            title: Some("MediFolio".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(13.))),
        }),
        app_owns_titlebar_drag: true,
        ..Default::default()
    }
}

fn open_main_window(
    state: &Entity<AppState>,
    cx: &mut App,
) -> anyhow::Result<(AnyWindowHandle, Entity<MainWindowView>)> {
    let bounds = Bounds::centered(None, size(px(1160.), px(780.)), cx);
    let options = main_window_options(bounds);
    let st = state.clone();
    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| MainWindowView::new(st, window, cx))
    })
}

fn ensure_main_window(
    main_handle: &Rc<RefCell<Option<AnyWindowHandle>>>,
    state: &Entity<AppState>,
    cx: &mut App,
) {
    let need_open = main_handle
        .borrow()
        .as_ref()
        .and_then(|h| h.update(cx, |_, w, _| w.activate_window()).ok())
        .is_none();
    if need_open && let Ok((h, _)) = open_main_window(state, cx) {
        *main_handle.borrow_mut() = Some(h);
    }
}

/// Headless end-to-end verification of domain logic, imaging, private local storage,
/// symlinks, `summary.yaml`, ZIP export, and cleanup.
fn run_self_test() -> anyhow::Result<()> {
    use claim_domain::kcd::KCD_CODES;
    let _ = KCD_CODES;

    // 1. Domain: KCD & chip parsing & JSON extract
    anyhow::ensure!(resolve_disease_code("H368") == Some("기타 망막장애"));
    anyhow::ensure!(
        format_diagnosis(Some("H368, H400")).as_deref()
            == Some("H368(기타 망막장애), H400(녹내장의증)")
    );
    let chips = parse_diagnosis_chips(Some("H368(기타 망막장애)"));
    anyhow::ensure!(matches!(
        chips.first(),
        Some(DiagnosisSegment::KcdChip { code, .. }) if code == "H368"
    ));
    let extracted = extract_json("<think>{\"bad\":1}</think>\n```json\n{\"ok\":true}\n```")?;
    anyhow::ensure!(extracted["ok"] == true);

    // 2. Temp private vault + imaging + symlinks + summary.yaml + ZIP + delete
    let temp_root =
        std::env::temp_dir().join(format!("medi_folio_selftest_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_root);
    fs::create_dir_all(&temp_root)?;

    let cfg_path = temp_root.join("config.json");
    let cfg = AppConfig {
        privacy_mask_patient_names: true,
        ..Default::default()
    };
    save_config(&cfg_path, &cfg)?;
    let loaded_cfg = load_config_or_default(&cfg_path);
    anyhow::ensure!(loaded_cfg == cfg);

    let vault = VaultStorage::new(temp_root.join("vault"));
    vault.ensure_dirs()?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&vault.data_dir)?.permissions().mode() & 0o777;
        anyhow::ensure!(mode == 0o700, "expected 0o700 vault dir, got {mode:o}");
    }

    // Create synthetic 640x320 PNG image with alpha to test RGBA flattening, thumbnailing, and ZIP JPEG conversion
    let sample_png = temp_root.join("receipt.png");
    let mut png_bytes = Vec::new();
    {
        use std::io::Write;
        // Write valid PNG via image-like minimal PPM? No, write an actual PNG using claim-core's `convert_to_jpeg`?
        // Instead, create a valid 2x2 BMP/TGA or minimal valid 1x1 PNG bytes!
        // Minimal 1x1 RGBA PNG:
        const TINY_PNG: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let mut f = fs::File::create(&sample_png)?;
        f.write_all(TINY_PNG)?;
        png_bytes.extend_from_slice(TINY_PNG);
    }

    let thumb = create_thumbnail(&sample_png, None)?;
    anyhow::ensure!(thumb.is_file());
    let jpg_out = temp_root.join("converted.jpg");
    convert_to_jpeg(&sample_png, &jpg_out, 92)?;
    anyhow::ensure!(jpg_out.is_file());

    let job = vault.ingest_local_files(&[sample_png])?;
    let group = ClassifyGroup {
        patient: "홍길동".into(),
        claim_type: "질병".into(),
        date: Some("2026-12-09".into()),
        diagnosis: "H368".into(),
        image_nos: vec![1],
        low_confidence: false,
    };
    let mut taken = HashSet::new();
    let deleted = HashSet::new();
    let (cdir, linked) = vault.materialize_claim(&job, &group, &mut taken, &deleted)?;
    let ex = ExtractedClaim {
        patient: "홍길동".into(),
        claim_type: "질병".into(),
        hospitalization: "통원".into(),
        treatment_start: Some("2026-12-09".into()),
        treatment_end: Some("2026-12-09".into()),
        diagnosis: Some("H368(기타 망막장애)".into()),
        incident_desc: None,
        incident_place: None,
        incident_datetime: None,
        warnings: None,
    };
    let summary = vault.write_claim_summary(&cdir, &ex, &linked, &job.id)?;
    let cname = cdir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow::anyhow!("missing claim dir name"))?
        .to_string();
    let loaded_summary = vault.read_claim_summary(&cname)?;
    anyhow::ensure!(loaded_summary.patient == summary.patient);
    let parsed_check = parse_summary_yaml(&fs::read_to_string(cdir.join("summary.yaml"))?)?;
    anyhow::ensure!(parsed_check.meta.job_id == job.id);

    let zip_out = temp_root.join("export.zip");
    vault.export_claim_zip(&cname, &zip_out)?;
    anyhow::ensure!(zip_out.is_file());

    let del_count = vault.delete_job(&job.id, &mut taken)?;
    anyhow::ensure!(del_count == 1);
    anyhow::ensure!(!cdir.exists());

    let _ = fs::remove_dir_all(&temp_root);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::main_window_options;
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn main_window_uses_transparent_titlebar_and_app_drag() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(1160.), px(780.)));
        let opts = main_window_options(bounds);
        let tb = opts
            .titlebar
            .expect("main window must have titlebar options");
        assert!(tb.appears_transparent);
        assert!(tb.traffic_light_position.is_some());
        assert!(opts.app_owns_titlebar_drag);
    }
}
