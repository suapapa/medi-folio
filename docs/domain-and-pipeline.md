# Domain Logic, Imaging & Export Pipeline

## `claim-domain` Modules (`crates/claim-domain/src/`)

- **`kcd.rs`**:
  - `KCD_CODES` and `CATEGORY_FALLBACK` (verified 1:1 against `../insurance-claim_web/backend/kcd.py`).
  - `resolve_disease_code(code)` normalizes dots/case and falls back from full code -> 3-char `KCD_CODES` -> 3-char `CATEGORY_FALLBACK`.
  - `format_diagnosis(text)` annotates bare codes (`"H368, H400"` -> `"H368(기타 망막장애), H400(녹내장의증)"`) while preserving already-annotated Korean diagnoses (`"요추 염좌 (S33.5)"`). Uses a post-match char check (`is_blocked_following_char`) instead of Python regex lookahead.
  - `parse_diagnosis_chips(text)` splits `CODE(desc)` tokens into `DiagnosisSegment::{Text, KcdChip}` for UI rendering.
- **`json_extract.rs`**:
  - `extract_json(text)` strips `<think>...</think>` blocks, extracts ```` ```json ... ``` ```` fences or outermost `{...}` / `[...]`, and parses with `serde_json`.
- **`normalize.rs`**:
  - `slug(text, max_len)` sanitizes folder names (UTF-8 char-safe truncation, `"알수없음"` fallback).
  - `norm_date(value, fallback)` normalizes `YYYY-MM-DD`, `YYYY/M/D`, `YYYY.M.D`, and `YYYY년 M월 D일`.
  - `normalize_classify_chunk(result, chunk_len, offset)` handles relative `1..=chunk_len` offsets returned by LLMs when `offset > 0`; `finalize_classify_groups` deduplicates image indices and groups omitted photos into `low_confidence: true`.
  - `sanitize_extraction` swaps inverted `treatment_start`/`treatment_end`, applies `format_diagnosis`, and clears `incident_*` fields unless `claim_type == "상해"`.
  - `mask_patient_name(name)` masks display names char-safely (`"홍길동"` -> `"홍*동"`).
- **`prompts.rs` & `yaml_summary.rs`**:
  - Exact Korean `CLASSIFY_PROMPT` and `EXTRACT_PROMPT_TEMPLATE`.
  - `SummaryYaml` serializes/parses `환자`, `청구사유`, `입원구분`, `치료기간`, `진단명(사고 상세내용)`, `사고경위`, `사고장소`, `사고일시`, and `_meta` (`job_id`, `generated_at`, `images`, `warnings`) via `serde_yaml_ng`.
  - `format_claim_clipboard_text` formats human-readable Korean text for pasting into insurance portals.

## Imaging & ZIP Export (`crates/claim-core/src/`)

- **Supported Formats** (`models::IMAGE_EXTS`): `jpg`, `jpeg`, `png`, `webp`, `heic`, `heif`, `bmp`, `tif`, `tiff`.
- **HEIC & EXIF Decoding** (`imaging.rs`):
  - On macOS, `.heic`/`.heif` are decoded via `/usr/bin/sips -s format jpeg` into a guarded temporary file (`TempFileGuard`).
  - Other formats use `image::ImageReader` + `ImageDecoder::orientation()` + `DynamicImage::apply_orientation`.
- **Alpha Flattening & Scaling**: `flatten_to_rgb` composites RGBA images over solid white `(255, 255, 255)` before JPEG encoding.
  - Thumbnails: `320x320` Lanczos3, JPEG quality `78` -> `.thumbnails/<filename>.jpg`.
  - AI Vision input: `1568` max side Lanczos3, JPEG quality `85`.
  - Lightbox preview (`ensure_preview_image`): returns original path for JPG/PNG/WebP/BMP, or caches JPEG under `.previews/` for HEIC/TIFF.
- **ZIP Export** (`VaultStorage::export_claim_zip`): Resolves relative symlinks to regular files, keeps JPEGs as-is, converts non-JPEG images to `.jpg` (quality `92`), bundles `summary.yaml` under `<claim_dir>/`, and writes atomically via temp file + rename.
