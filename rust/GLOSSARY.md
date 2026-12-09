# Domain Glossary (insurance-claim_web -> insurance-claim Rust)

| Original Python / JS Symbol | Meaning | Rust Type / Function |
| --- | --- | --- |
| `backend/kcd.py::KCD_CODES` | KCD/ICD-10 Korean disease name dictionary | `claim_domain::kcd::KCD_CODES` |
| `backend/kcd.py::CATEGORY_FALLBACK` | 3-char KCD category fallback dictionary | `claim_domain::kcd::CATEGORY_FALLBACK` |
| `backend/kcd.py::resolve_disease_code` | Resolve KCD code to Korean description | `claim_domain::kcd::resolve_disease_code` |
| `backend/kcd.py::format_diagnosis` | Annotate bare KCD codes with Korean descriptions | `claim_domain::kcd::format_diagnosis` |
| `frontend/app.js::appendDiagnosis` | Parse `CODE(desc)` tokens into UI chips | `claim_domain::kcd::parse_diagnosis_chips` |
| `backend/vision.py::extract_json` | Strip `<think>`/fences and parse JSON | `claim_domain::json_extract::extract_json` |
| `backend/prompts.py::CLASSIFY_PROMPT` | Vision classification prompt | `claim_domain::prompts::CLASSIFY_PROMPT` |
| `backend/prompts.py::EXTRACT_PROMPT` | Vision claim extraction prompt | `claim_domain::prompts::EXTRACT_PROMPT` |
| `backend/pipeline.py::_slug` | Safe directory slug normalization | `claim_domain::normalize::slug` |
| `backend/pipeline.py::_norm_date` | Normalize `YYYY[-./년]M[-./월]D` date | `claim_domain::normalize::norm_date` |
| `backend/pipeline.py::_sanitize` | Normalize extracted claim fields | `claim_domain::normalize::sanitize_extraction` |
| `backend/pipeline.py::write_summary` | Render & persist `summary.yaml` | `claim_domain::yaml_summary::render_summary_yaml` |
| `backend/pipeline.py::create_thumbnail` | 320px aspect-preserving JPEG thumbnail | `claim_core::imaging::create_thumbnail` |
| `backend/pipeline.py::convert_to_jpeg` | EXIF-oriented white-flattened JPEG export | `claim_core::imaging::convert_to_jpeg` |
| `backend/pipeline.py::materialize_claim` | Create `claims/<dir>` with relative symlinks | `claim_core::storage::VaultStorage::materialize_claim` |
| `backend/main.py::download_claim_archive` | Dereferencing JPEG+YAML ZIP export | `claim_core::storage::VaultStorage::export_claim_zip` |
| `backend/vision.py::ask_vision` | Multimodal LLM call | `claim_core::acp_vision::ask_vision_acp` / `claim_core::openai_vision::ask_vision_openai` |
| `frontend/` Web UI | Native GPUI workspace | `claim_app::views::main_window::MainWindowView` |
