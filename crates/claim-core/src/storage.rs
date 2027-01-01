//! Local vault storage: job ingestion, relative symlinks, `summary.yaml`, deletion, and ZIP export.

use crate::config::{ensure_private_dir, write_atomic_private};
use crate::error::CoreError;
use crate::imaging::{create_thumbnail, read_or_convert_jpeg_bytes};
use chrono::Local;
use claim_domain::kcd::format_diagnosis;
use claim_domain::models::{
    ClassifyGroup, ExtractedClaim, Job, JobStatus, UploadedFile, is_jpeg_path,
    is_supported_image_path,
};
use claim_domain::normalize::{base_claim_dir_name, norm_date, sanitize_filename_stem};
use claim_domain::yaml_summary::{
    SummaryYaml, build_summary_yaml, parse_summary_yaml, serialize_summary_yaml,
};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultStats {
    pub jobs_count: usize,
    pub claims_count: usize,
    pub total_bytes: u64,
}

/// Manages `data/uploads/` and `data/claims/` exclusively on the local filesystem.
#[derive(Debug, Clone)]
pub struct VaultStorage {
    pub data_dir: PathBuf,
}

impl VaultStorage {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn uploads_dir(&self) -> PathBuf {
        self.data_dir.join("uploads")
    }

    pub fn claims_dir(&self) -> PathBuf {
        self.data_dir.join("claims")
    }

    pub fn job_dir(&self, job_id: &str) -> PathBuf {
        self.uploads_dir().join(job_id)
    }

    pub fn claim_dir(&self, dir_name: &str) -> Result<PathBuf, CoreError> {
        if dir_name.is_empty()
            || dir_name.contains('/')
            || dir_name.contains('\\')
            || dir_name == "."
            || dir_name == ".."
        {
            return Err(CoreError::Storage(format!(
                "잘못된 청구 디렉터리 이름입니다: {dir_name}"
            )));
        }
        Ok(self.claims_dir().join(dir_name))
    }

    pub fn ensure_dirs(&self) -> Result<(), CoreError> {
        ensure_private_dir(&self.data_dir)?;
        ensure_private_dir(&self.uploads_dir())?;
        ensure_private_dir(&self.claims_dir())?;
        Ok(())
    }

    pub fn save_job(&self, job: &Job) -> Result<(), CoreError> {
        let jdir = self.job_dir(&job.id);
        ensure_private_dir(&jdir)?;
        let json = serde_json::to_string_pretty(job)
            .map_err(|e| CoreError::Storage(format!("job.json 직렬화 실패: {e}")))?;
        write_atomic_private(&jdir.join("job.json"), json.as_bytes())
    }

    pub fn load_job(&self, job_id: &str, deleted_jobs: &HashSet<String>) -> Option<Job> {
        if deleted_jobs.contains(job_id) {
            return None;
        }
        let job_json = self.job_dir(job_id).join("job.json");
        let raw = fs::read_to_string(&job_json).ok()?;
        let mut job: Job = serde_json::from_str(&raw).ok()?;
        if job.id.is_empty() {
            job.id = job_id.to_string();
        }
        self.enrich_job_claims(&mut job);
        Some(job)
    }

    /// Mark any in-flight jobs left on disk from a previous run as failed.
    /// Must only be called once during startup before any new jobs are submitted.
    pub fn recover_interrupted_jobs(&self) -> usize {
        let mut recovered = 0usize;
        let uploads = self.uploads_dir();
        if let Ok(entries) = fs::read_dir(&uploads) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let job_json = path.join("job.json");
                let Ok(raw) = fs::read_to_string(&job_json) else {
                    continue;
                };
                let Ok(mut job) = serde_json::from_str::<Job>(&raw) else {
                    continue;
                };
                if job.id.is_empty() {
                    job.id = name.to_string();
                }
                if job.status.is_active() {
                    job.status = JobStatus::Failed;
                    job.error = Some(
                        "앱 재시작으로 중단되었습니다. 재시도하거나 다시 접수해 주세요.".into(),
                    );
                    if self.save_job(&job).is_ok() {
                        recovered += 1;
                    }
                }
            }
        }
        recovered
    }

    pub fn list_jobs(&self, deleted_jobs: &HashSet<String>) -> Vec<Job> {
        let mut out = Vec::new();
        let uploads = self.uploads_dir();
        if let Ok(entries) = fs::read_dir(&uploads) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir()
                    && let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && let Some(job) = self.load_job(name, deleted_jobs)
                {
                    out.push(job);
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    fn enrich_job_claims(&self, job: &mut Job) {
        for c in &mut job.claims {
            if let Some(diag) = c.diagnosis.as_deref() {
                c.diagnosis = format_diagnosis(Some(diag));
            }
            let summary_opt = if !c.dir.is_empty() {
                let sp = self.claims_dir().join(&c.dir).join("summary.yaml");
                fs::read_to_string(sp)
                    .ok()
                    .and_then(|txt| parse_summary_yaml(&txt).ok())
            } else {
                None
            };
            let mut start = norm_date(c.treatment_start.as_deref(), c.date.as_deref());
            let mut end = norm_date(c.treatment_end.as_deref(), None);
            if (start.is_none() || end.is_none())
                && let Some(summary) = summary_opt.as_ref()
            {
                let (s_start, s_end) = summary.treatment_dates();
                start = start.or(s_start);
                end = end.or(s_end);
            }
            c.treatment_start = start;
            c.treatment_end = end;
            if c.warnings.is_none()
                && let Some(summary) = summary_opt.as_ref()
            {
                c.warnings = summary.meta.warnings.clone();
            }
            if c.images.is_empty() && !c.dir.is_empty() {
                let cdir = self.claims_dir().join(&c.dir);
                if let Ok(entries) = fs::read_dir(&cdir) {
                    let mut imgs: Vec<String> = entries
                        .flatten()
                        .filter_map(|e| {
                            let p = e.path();
                            is_supported_image_path(&p)
                                .then(|| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
                                .flatten()
                        })
                        .collect();
                    imgs.sort();
                    c.images = imgs;
                }
            }
        }
    }

    /// Copy local image files into `uploads/<job_id>/`, build 320px thumbnails, and save `job.json`.
    pub fn ingest_local_files(&self, source_paths: &[PathBuf]) -> Result<Job, CoreError> {
        self.ensure_dirs()?;
        let valid_paths: Vec<&PathBuf> = source_paths
            .iter()
            .filter(|p| p.is_file() && is_supported_image_path(p))
            .collect();
        if valid_paths.is_empty() {
            return Err(CoreError::Storage(
                "지원되는 이미지 파일(JPG, PNG, HEIC, WebP 등)이 없습니다.".into(),
            ));
        }

        let job_id: String = uuid::Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect();
        let jdir = self.job_dir(&job_id);
        ensure_private_dir(&jdir)?;
        let thumb_cache = jdir.join(".thumbnails");
        ensure_private_dir(&thumb_cache)?;

        let time_prefix = Local::now().format("%H%M%S").to_string();
        let mut files = Vec::new();
        for (idx, src) in valid_paths.iter().enumerate() {
            let ext = src
                .extension()
                .and_then(|e| e.to_str())
                .map_or_default(|s| format!(".{}", s.to_ascii_lowercase()));
            let raw_stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
            let safe_stem = sanitize_filename_stem(raw_stem, 40);
            let saved = format!("{time_prefix}_{idx:02}_{safe_stem}{ext}");
            let original = src
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&saved)
                .to_string();

            let dest = jdir.join(&saved);
            fs::copy(src, &dest)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&dest, fs::Permissions::from_mode(0o600))?;
            }
            if let Err(err) = create_thumbnail(&dest, Some(&thumb_cache)) {
                tracing::warn!("thumbnail generation skipped for {}: {err}", dest.display());
            }
            files.push(UploadedFile { saved, original });
        }

        let job = Job {
            id: job_id,
            status: JobStatus::Queued,
            progress: "접수 완료".to_string(),
            created_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            files,
            claims: Vec::new(),
            error: None,
        };
        self.save_job(&job)?;
        Ok(job)
    }

    pub fn job_image_paths(&self, job: &Job) -> Vec<PathBuf> {
        let jdir = self.job_dir(&job.id);
        job.files
            .iter()
            .map(|f| jdir.join(&f.saved))
            .filter(|p| is_supported_image_path(p) && p.is_file())
            .collect()
    }

    pub fn job_file(&self, job: &Job, image_no: usize) -> Option<PathBuf> {
        if image_no == 0 || image_no > job.files.len() {
            return None;
        }
        Some(self.job_dir(&job.id).join(&job.files[image_no - 1].saved))
    }

    fn next_claim_dir_name(
        &self,
        group: &ClassifyGroup,
        taken_names: &mut HashSet<String>,
    ) -> String {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let base = base_claim_dir_name(group, &today);
        let mut candidate = base.clone();
        let mut idx = 2usize;
        while taken_names.contains(&candidate) || self.claims_dir().join(&candidate).exists() {
            candidate = format!("{base}({idx})");
            idx += 1;
        }
        taken_names.insert(candidate.clone());
        candidate
    }

    /// Create `claims/<dir>/` with relative symlinks pointing back to `uploads/<job_id>/<file>`.
    pub fn materialize_claim(
        &self,
        job: &Job,
        group: &ClassifyGroup,
        taken_names: &mut HashSet<String>,
        deleted_jobs: &HashSet<String>,
    ) -> Result<(PathBuf, Vec<PathBuf>), CoreError> {
        if deleted_jobs.contains(&job.id) {
            return Err(CoreError::JobDeleted(job.id.clone()));
        }

        let dir_name = self.next_claim_dir_name(group, taken_names);
        let cdir = self.claims_dir().join(&dir_name);
        ensure_private_dir(&cdir)?;

        let mut linked = Vec::new();
        let mut used_names = HashSet::new();

        let result: Result<(), CoreError> = (|| {
            for &no in &group.image_nos {
                let Some(src) = self.job_file(job, no) else {
                    continue;
                };
                if !src.exists() {
                    continue;
                }
                let orig_name = src
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.jpg");
                let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
                let ext = src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map_or_default(|s| format!(".{s}"));

                let mut candidate = orig_name.to_string();
                let mut idx = 2usize;
                while used_names.contains(&candidate) || cdir.join(&candidate).exists() {
                    candidate = format!("{stem}_{idx}{ext}");
                    idx += 1;
                }
                used_names.insert(candidate.clone());
                let dest = cdir.join(&candidate);

                let canon_src = fs::canonicalize(&src)?;
                let canon_cdir = fs::canonicalize(&cdir)?;
                let rel_target = relative_path(&canon_src, &canon_cdir);
                create_symlink(&rel_target, &dest)?;
                linked.push(dest);
            }
            Ok(())
        })();

        if let Err(err) = result {
            let _ = fs::remove_dir_all(&cdir);
            taken_names.remove(&dir_name);
            return Err(err);
        }

        Ok((cdir, linked))
    }

    pub fn write_claim_summary(
        &self,
        claim_dir: &Path,
        ex: &ExtractedClaim,
        images: &[PathBuf],
        job_id: &str,
    ) -> Result<SummaryYaml, CoreError> {
        let image_names: Vec<String> = images
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
            .collect();
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let summary = build_summary_yaml(ex, &image_names, job_id, &now);
        let yaml_str = serialize_summary_yaml(&summary)?;
        write_atomic_private(&claim_dir.join("summary.yaml"), yaml_str.as_bytes())?;
        Ok(summary)
    }

    pub fn read_claim_summary(&self, claim_dir_name: &str) -> Result<SummaryYaml, CoreError> {
        let cdir = self.claim_dir(claim_dir_name)?;
        let raw = fs::read_to_string(cdir.join("summary.yaml"))?;
        Ok(parse_summary_yaml(&raw)?)
    }

    pub fn update_claim_summary(
        &self,
        job_id: &str,
        claim_dir_name: &str,
        updated: SummaryYaml,
        deleted_jobs: &HashSet<String>,
    ) -> Result<(), CoreError> {
        let cdir = self.claim_dir(claim_dir_name)?;
        let yaml_str = serialize_summary_yaml(&updated)?;
        write_atomic_private(&cdir.join("summary.yaml"), yaml_str.as_bytes())?;

        if let Some(mut job) = self.load_job(job_id, deleted_jobs) {
            let (t_start, t_end) = updated.treatment_dates();
            for claim in &mut job.claims {
                if claim.dir == claim_dir_name {
                    claim.patient = updated
                        .patient
                        .clone()
                        .unwrap_or_else(|| "알수없음".to_string());
                    claim.claim_type = updated
                        .claim_type
                        .clone()
                        .unwrap_or_else(|| "질병".to_string());
                    claim.hospitalization = updated
                        .hospitalization
                        .clone()
                        .unwrap_or_else(|| "통원".to_string());
                    claim.treatment_start = t_start.clone();
                    claim.treatment_end = t_end.clone();
                    claim.date = t_start.clone().or(claim.date.clone());
                    claim.diagnosis = format_diagnosis(updated.diagnosis.as_deref());
                    claim.warnings = updated.meta.warnings.clone();
                }
            }
            self.save_job(&job)?;
        }
        Ok(())
    }

    /// Delete a job's upload folder, thumbnails, and all derived claim folders.
    pub fn delete_job(
        &self,
        job_id: &str,
        taken_names: &mut HashSet<String>,
    ) -> Result<usize, CoreError> {
        let jdir = self.job_dir(job_id);
        let job_opt = fs::read_to_string(jdir.join("job.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Job>(&s).ok());
        if job_opt.is_none() && !jdir.is_dir() {
            return Err(CoreError::Storage(format!(
                "작업을 찾을 수 없습니다: {job_id}"
            )));
        }

        let known_claims: HashSet<String> = job_opt.as_ref().map_or_default(|j| {
            j.claims
                .iter()
                .filter(|c| !c.dir.is_empty())
                .map(|c| c.dir.clone())
                .collect()
        });

        let canon_job_dir = fs::canonicalize(&jdir).ok();
        let mut to_remove = Vec::new();
        if let Ok(entries) = fs::read_dir(self.claims_dir()) {
            for entry in entries.flatten() {
                let cdir = entry.path();
                if !cdir.is_dir() {
                    continue;
                }
                let Some(cname) = cdir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
                else {
                    continue;
                };
                if known_claims.contains(&cname)
                    || summary_job_id(&cdir).as_deref() == Some(job_id)
                    || canon_job_dir
                        .as_deref()
                        .is_some_and(|jd| claim_links_to_job(&cdir, jd))
                {
                    to_remove.push((cname, cdir));
                }
            }
        }

        let count = to_remove.len();
        for (cname, cdir) in to_remove {
            let _ = fs::remove_dir_all(&cdir);
            taken_names.remove(&cname);
        }
        if jdir.exists() {
            let _ = fs::remove_dir_all(&jdir);
        }
        Ok(count)
    }

    /// Export a claim folder as a ZIP containing regular JPEG files + `summary.yaml`.
    pub fn export_claim_zip(
        &self,
        claim_dir_name: &str,
        dest_zip: &Path,
    ) -> Result<PathBuf, CoreError> {
        let cdir = self.claim_dir(claim_dir_name)?;
        if !cdir.is_dir() {
            return Err(CoreError::Storage(format!(
                "청구 디렉터리를 찾을 수 없습니다: {claim_dir_name}"
            )));
        }
        let summary_path = cdir.join("summary.yaml");
        if !summary_path.is_file() {
            return Err(CoreError::Storage(
                "청구 요약(summary.yaml)이 아직 준비되지 않았습니다.".into(),
            ));
        }

        let mut images: Vec<PathBuf> = fs::read_dir(&cdir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_supported_image_path(p))
            .collect();
        images.sort();

        let tmp_zip =
            dest_zip.with_file_name(format!(".export_{}.zip.tmp", uuid::Uuid::new_v4().simple()));
        if let Some(parent) = dest_zip.parent() {
            fs::create_dir_all(parent)?;
        }

        let write_result: Result<(), CoreError> = (|| {
            let file = fs::File::create(&tmp_zip)?;
            let mut writer = ZipWriter::new(file);
            let options =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

            for img_path in &images {
                let resolved = fs::canonicalize(img_path)?;
                let entry_name = if is_jpeg_path(img_path) {
                    img_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image.jpg")
                        .to_string()
                } else {
                    let stem = img_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("image");
                    format!("{stem}.jpg")
                };
                let bytes = read_or_convert_jpeg_bytes(&resolved)?;
                writer
                    .start_file(format!("{claim_dir_name}/{entry_name}"), options)
                    .map_err(|e| CoreError::Storage(format!("ZIP 파일 생성 실패: {e}")))?;
                writer.write_all(&bytes)?;
            }

            let summary_bytes = fs::read(&summary_path)?;
            writer
                .start_file(format!("{claim_dir_name}/summary.yaml"), options)
                .map_err(|e| CoreError::Storage(format!("ZIP 요약 추가 실패: {e}")))?;
            writer.write_all(&summary_bytes)?;
            writer
                .finish()
                .map_err(|e| CoreError::Storage(format!("ZIP 마무리 실패: {e}")))?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_zip);
            return Err(err);
        }

        fs::rename(&tmp_zip, dest_zip)?;
        Ok(dest_zip.to_path_buf())
    }

    pub fn vault_stats(&self, deleted_jobs: &HashSet<String>) -> VaultStats {
        let jobs = self.list_jobs(deleted_jobs);
        let claims_count = fs::read_dir(self.claims_dir()).map_or(0, |entries| {
            entries.flatten().filter(|e| e.path().is_dir()).count()
        });
        let total_bytes = dir_size_bytes(&self.data_dir);
        VaultStats {
            jobs_count: jobs.len(),
            claims_count,
            total_bytes,
        }
    }
}

fn summary_job_id(claim_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(claim_dir.join("summary.yaml")).ok()?;
    let summary = parse_summary_yaml(&raw).ok()?;
    (!summary.meta.job_id.trim().is_empty()).then_some(summary.meta.job_id)
}

fn claim_links_to_job(claim_dir: &Path, canon_job_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(claim_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&path)
            && meta.file_type().is_symlink()
            && let Ok(resolved) = fs::canonicalize(&path)
            && resolved.starts_with(canon_job_dir)
        {
            return true;
        }
    }
    false
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&path));
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn relative_path(target: &Path, base: &Path) -> PathBuf {
    let t_comps: Vec<Component<'_>> = target.components().collect();
    let b_comps: Vec<Component<'_>> = base.components().collect();
    let common = t_comps
        .iter()
        .zip(b_comps.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut out = PathBuf::new();
    for _ in common..b_comps.len() {
        out.push("..");
    }
    for comp in &t_comps[common..] {
        out.push(comp.as_os_str());
    }
    out
}

#[cfg(unix)]
fn create_symlink(target: &Path, link: &Path) -> Result<(), CoreError> {
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[cfg(not(unix))]
fn create_symlink(target: &Path, link: &Path) -> Result<(), CoreError> {
    let resolved = link.parent().unwrap_or_else(|| Path::new(".")).join(target);
    fs::copy(resolved, link)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, RgbaImage};
    use zip::ZipArchive;

    #[test]
    fn vault_end_to_end_ingest_materialize_zip_and_delete() {
        let root =
            std::env::temp_dir().join(format!("ic_vault_test_{}", uuid::Uuid::new_v4().simple()));
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();

        let png_src = src_dir.join("doc1.png");
        let rgba = RgbaImage::from_pixel(400, 200, image::Rgba([20, 120, 220, 255]));
        DynamicImage::ImageRgba8(rgba).save(&png_src).unwrap();

        let vault = VaultStorage::new(root.join("vault"));
        let job = vault.ingest_local_files(&[png_src]).unwrap();
        assert_eq!(job.files.len(), 1);

        let group = ClassifyGroup {
            patient: "홍길동".into(),
            claim_type: "질병".into(),
            date: Some("2026-09-08".into()),
            diagnosis: "H368".into(),
            image_nos: vec![1],
            low_confidence: false,
        };
        let mut taken = HashSet::new();
        let deleted = HashSet::new();
        let (cdir, linked) = vault
            .materialize_claim(&job, &group, &mut taken, &deleted)
            .unwrap();
        assert_eq!(linked.len(), 1);
        #[cfg(unix)]
        {
            let link_meta = fs::symlink_metadata(&linked[0]).unwrap();
            assert!(link_meta.file_type().is_symlink());
            let target = fs::read_link(&linked[0]).unwrap();
            assert!(target.is_relative());
        }

        let ex = ExtractedClaim {
            patient: "홍길동".into(),
            claim_type: "질병".into(),
            hospitalization: "통원".into(),
            treatment_start: Some("2026-09-08".into()),
            treatment_end: Some("2026-09-08".into()),
            diagnosis: Some("H368(기타 망막장애)".into()),
            incident_desc: None,
            incident_place: None,
            incident_datetime: None,
            warnings: None,
        };
        vault
            .write_claim_summary(&cdir, &ex, &linked, &job.id)
            .unwrap();

        let cname = cdir.file_name().unwrap().to_str().unwrap().to_string();
        let zip_out = root.join("claim.zip");
        vault.export_claim_zip(&cname, &zip_out).unwrap();

        let zip_file = fs::File::open(&zip_out).unwrap();
        let mut archive = ZipArchive::new(zip_file).unwrap();
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().to_string())
            .collect();
        assert!(names.iter().any(|n| n.ends_with(".jpg")));
        assert!(names.iter().any(|n| n.ends_with("/summary.yaml")));
        assert!(!names.iter().any(|n| n.ends_with(".png")));

        let deleted_count = vault.delete_job(&job.id, &mut taken).unwrap();
        assert_eq!(deleted_count, 1);
        assert!(!cdir.exists());
        assert!(!vault.job_dir(&job.id).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn load_job_preserves_active_status_until_startup_recovery() {
        let root = std::env::temp_dir().join(format!(
            "ic_vault_recovery_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let png_src = src_dir.join("doc1.png");
        let rgba = RgbaImage::from_pixel(10, 10, image::Rgba([255, 255, 255, 255]));
        DynamicImage::ImageRgba8(rgba).save(&png_src).unwrap();

        let vault = VaultStorage::new(root.join("vault"));
        let job = vault.ingest_local_files(&[png_src]).unwrap();
        let deleted = HashSet::new();

        // Reading a live queued job must not fail it.
        let reloaded = vault.load_job(&job.id, &deleted).unwrap();
        assert_eq!(reloaded.status, JobStatus::Queued);
        assert!(reloaded.error.is_none());

        // Startup recovery marks leftover active jobs as failed.
        assert_eq!(vault.recover_interrupted_jobs(), 1);
        let recovered = vault.load_job(&job.id, &deleted).unwrap();
        assert_eq!(recovered.status, JobStatus::Failed);
        assert!(recovered.error.is_some());

        let _ = fs::remove_dir_all(&root);
    }
}
