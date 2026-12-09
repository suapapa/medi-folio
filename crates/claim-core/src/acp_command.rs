//! Resolve an ACP agent executable from `PATH`.
//!
//! `std::process::Command` looks up a bare program name with the parent
//! process `PATH`, and ignores a `PATH` value applied only to the child.
//! A Dock-launched macOS app also does not inherit the login shell `PATH`,
//! so a command such as `npx` fails unless the user pastes an absolute path.
//! Bare names are resolved here, then spawned by absolute path.

use crate::error::CoreError;
use std::collections::HashSet;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Resolve `command` for ACP spawn.
///
/// A name with no path separator is searched on `PATH`. `path_override` is
/// the ACP environment `PATH` when the user set one; otherwise the process
/// `PATH`, macOS `path_helper`, and the login shell `PATH` are merged.
/// A command that already contains a separator (`/usr/bin/npx`, `~/bin/claude`,
/// `./agent`) is returned as given, with a leading `~` expanded.
pub(crate) fn resolve_acp_command(
    command: &str,
    path_override: Option<&str>,
) -> Result<PathBuf, CoreError> {
    let command = command.trim();
    if command.is_empty() {
        return Err(CoreError::Acp(
            "ACP 실행 명령어가 비어 있습니다. AI 설정에서 에이전트 명령어를 지정하세요.".into(),
        ));
    }
    let expanded = expand_tilde(Path::new(command), home_dir().as_deref());
    if command_is_explicit_path(command) {
        return Ok(expanded);
    }
    let search_path = match path_override {
        Some(path) => join_dirs(&absolute_path_dirs(OsStr::new(path))),
        None => default_search_path(),
    };
    if let Some(found) = find_executable(command, &search_path) {
        return Ok(found);
    }
    Err(CoreError::Acp(format!(
        "ACP 실행 명령어 '{command}'를 PATH에서 찾지 못했습니다. PATH에 있으면 이름만 적어도 되고, 없으면 전체 경로를 지정하세요."
    )))
}

/// `PATH` to pass to the agent when the ACP environment does not set one.
///
/// The value is the same list used to resolve a bare command, so a wrapper
/// such as `npx` can still find `node`.
pub(crate) fn inherited_path_for_child(path_override: Option<&str>) -> Option<String> {
    if path_override.is_some() {
        return None;
    }
    default_search_path().into_string().ok()
}

fn command_is_explicit_path(command: &str) -> bool {
    command.contains('/') || command.contains('\\')
}

fn find_executable(name: &str, path_var: &OsStr) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains('\\') {
        return None;
    }
    for dir in absolute_path_dirs(path_var) {
        let candidate = dir.join(name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn absolute_path_dirs(path_var: &OsStr) -> Vec<PathBuf> {
    let home = home_dir();
    env::split_paths(path_var)
        .map(|dir| expand_tilde(&dir, home.as_deref()))
        .filter(|dir| dir.is_absolute())
        .collect()
}

fn join_dirs(dirs: &[PathBuf]) -> OsString {
    env::join_paths(dirs).unwrap_or_default()
}

fn default_search_path() -> OsString {
    static CACHE: std::sync::OnceLock<OsString> = std::sync::OnceLock::new();
    CACHE.get_or_init(build_default_search_path).clone()
}

fn build_default_search_path() -> OsString {
    let dirs = unique_absolute_dirs([process_path(), path_helper_path(), user_shell_path()]);
    env::join_paths(&dirs).unwrap_or_else(|_| process_path().unwrap_or_default())
}

fn unique_absolute_dirs(sources: impl IntoIterator<Item = Option<OsString>>) -> Vec<PathBuf> {
    let mut seen = HashSet::<PathBuf>::new();
    let mut dirs = Vec::new();
    for source in sources.into_iter().flatten() {
        if source.is_empty() {
            continue;
        }
        for dir in absolute_path_dirs(&source) {
            if seen.insert(dir.clone()) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn process_path() -> Option<OsString> {
    env::var_os("PATH").filter(|path| !path.is_empty())
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn expand_tilde(path: &Path, home: Option<&Path>) -> PathBuf {
    let raw = path.as_os_str();
    let Some(text) = raw.to_str() else {
        return path.to_path_buf();
    };
    let Some(home) = home else {
        return path.to_path_buf();
    };
    if text == "~" {
        return home.to_path_buf();
    }
    let Some(rest) = text.strip_prefix("~/") else {
        return path.to_path_buf();
    };
    home.join(rest)
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(target_os = "macos")]
fn path_helper_path() -> Option<OsString> {
    let output = Command::new("/usr/libexec/path_helper")
        .arg("-s")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_path_helper_output(&text)
}

#[cfg(not(target_os = "macos"))]
fn path_helper_path() -> Option<OsString> {
    None
}

fn parse_path_helper_output(text: &str) -> Option<OsString> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("PATH="))?;
    let rest = line.trim().strip_prefix("PATH=")?;
    let value = rest.split(';').next()?.trim();
    let value = value.strip_prefix('"').unwrap_or(value);
    let value = value.strip_suffix('"').unwrap_or(value);
    let value = value.strip_prefix('\'').unwrap_or(value);
    let value = value.strip_suffix('\'').unwrap_or(value);
    if value.is_empty() {
        None
    } else {
        Some(OsString::from(value))
    }
}

fn user_shell_path() -> Option<OsString> {
    static CACHE: std::sync::OnceLock<Option<OsString>> = std::sync::OnceLock::new();
    CACHE.get_or_init(discover_user_shell_path).clone()
}

fn discover_user_shell_path() -> Option<OsString> {
    let shell = env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && is_executable_file(path))
        .or_else(|| {
            ["/bin/zsh", "/bin/bash"]
                .into_iter()
                .map(PathBuf::from)
                .find(|path| is_executable_file(path))
        })?;
    let script = shell_path_script(&shell);
    let bytes = run_shell_command(&shell, &["-ilc", script], Duration::from_secs(5))?;
    let path = parse_path_output(&bytes)?;
    if path.is_empty() {
        tracing::debug!("ACP PATH lookup: login shell returned an empty PATH");
        None
    } else {
        tracing::debug!("ACP PATH lookup: loaded login shell PATH");
        Some(path)
    }
}

fn shell_path_script(shell: &Path) -> &'static str {
    match shell.file_name().and_then(|name| name.to_str()) {
        Some("fish") => "string join : $PATH",
        _ => "printf '%s\\n' \"$PATH\"",
    }
}

fn run_shell_command(shell: &Path, args: &[&str], limit: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(shell)
        .args(args)
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(read_capped(&mut stdout, 256 * 1024));
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                tracing::debug!("ACP PATH lookup: login shell timed out");
                break;
            }
            Ok(None) => thread::sleep(Duration::from_millis(30)),
            Err(err) => {
                tracing::debug!("ACP PATH lookup: login shell wait failed: {err}");
                let _ = child.kill();
                break;
            }
        }
    }
    rx.recv_timeout(Duration::from_secs(1)).ok()
}

fn read_capped(reader: &mut impl Read, limit: usize) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    while buf.len() < limit {
        match reader.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                let room = limit - buf.len();
                buf.extend_from_slice(&tmp[..n.min(room)]);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    buf
}

fn parse_path_output(bytes: &[u8]) -> Option<OsString> {
    let text = String::from_utf8_lossy(bytes);
    let cleaned = strip_ansi(&text);
    // Login shells print prompts and the working directory. A real PATH has
    // more than one directory, so a single absolute path is not enough.
    cleaned
        .lines()
        .map(str::trim)
        .filter(|line| looks_like_path_line(line) && line.contains(':'))
        .max_by_key(|line| line.len())
        .map(OsString::from)
}

fn looks_like_path_line(line: &str) -> bool {
    if line.is_empty() || line.chars().any(char::is_whitespace) {
        return false;
    }
    line.split(':').all(|part| {
        part.is_empty() || part == "." || part.starts_with('/') || part.starts_with('~')
    })
}

fn strip_ansi(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\u{1b}' {
            if chars[i] != '\r' {
                out.push(chars[i]);
            }
            i += 1;
            continue;
        }
        i += 1;
        if i >= chars.len() {
            break;
        }
        if chars[i] == '[' {
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                i += 1;
                if ('\u{40}'..='\u{7e}').contains(&c) {
                    break;
                }
            }
            continue;
        }
        if chars[i] == ']' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\u{7}' {
                    i += 1;
                    break;
                }
                if chars[i] == '\u{1b}' && i + 1 < chars.len() && chars[i + 1] == '\\' {
                    i += 2;
                    break;
                }
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = env::temp_dir().join(format!("medi-folio-acp-path-{}", uuid_suffix()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn uuid_suffix() -> String {
        format!("{}-{}", uuid::Uuid::new_v4().simple(), std::process::id())
    }

    fn write_exec(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&path, perms).unwrap();
        }
        path
    }

    #[test]
    fn bare_command_resolves_from_path_override() {
        let dir = TempDir::new();
        let bin = write_exec(&dir.0, "medi-folio-acp-fake");
        let resolved =
            resolve_acp_command("medi-folio-acp-fake", Some(dir.0.to_str().unwrap())).unwrap();
        assert_eq!(resolved, bin);
    }

    #[test]
    fn explicit_path_is_kept_even_when_missing() {
        let command = "/tmp/medi-folio-acp-does-not-exist";
        let resolved = resolve_acp_command(command, None).unwrap();
        assert_eq!(resolved, PathBuf::from(command));
    }

    #[test]
    fn relative_path_is_not_searched_on_path() {
        let resolved = resolve_acp_command("./medi-folio-acp-fake", Some("/var/empty")).unwrap();
        assert_eq!(resolved, PathBuf::from("./medi-folio-acp-fake"));
    }

    #[test]
    fn missing_bare_command_reports_path() {
        let dir = TempDir::new();
        let err = resolve_acp_command("medi-folio-acp-missing", Some(dir.0.to_str().unwrap()))
            .unwrap_err();
        let message = err.to_string();
        assert!(message.contains("medi-folio-acp-missing"), "{message}");
        assert!(message.contains("PATH"), "{message}");
    }

    #[test]
    fn empty_and_relative_path_entries_are_skipped() {
        let dir = TempDir::new();
        let bin = write_exec(&dir.0, "medi-folio-acp-fake");
        let path_var = format!(":.:{}", dir.0.display());
        let resolved = resolve_acp_command("medi-folio-acp-fake", Some(&path_var)).unwrap();
        assert_eq!(resolved, bin);
        assert!(resolved.is_absolute());
    }

    #[cfg(unix)]
    #[test]
    fn non_executable_file_is_skipped_for_later_path_dir() {
        use std::os::unix::fs::PermissionsExt;

        let root = TempDir::new();
        let first = root.0.join("a");
        let second = root.0.join("b");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        let plain = first.join("medi-folio-acp-tool");
        fs::write(&plain, "nope").unwrap();
        let mut perms = fs::metadata(&plain).unwrap().permissions();
        perms.set_mode(0o644);
        fs::set_permissions(&plain, perms).unwrap();
        let exec = write_exec(&second, "medi-folio-acp-tool");
        let path_var = format!("{}:{}", first.display(), second.display());
        let resolved = resolve_acp_command("medi-folio-acp-tool", Some(&path_var)).unwrap();
        assert_eq!(resolved, exec);
    }

    #[test]
    fn tilde_expands_only_at_the_start() {
        let home = Path::new("/Users/example");
        assert_eq!(
            expand_tilde(Path::new("~/bin/claude"), Some(home)),
            PathBuf::from("/Users/example/bin/claude")
        );
        assert_eq!(expand_tilde(Path::new("~"), Some(home)), home);
        assert_eq!(
            expand_tilde(Path::new("/usr/bin/npx"), Some(home)),
            PathBuf::from("/usr/bin/npx")
        );
        assert_eq!(
            expand_tilde(Path::new("npx"), Some(home)),
            PathBuf::from("npx")
        );
        assert_eq!(
            expand_tilde(Path::new("~other/bin"), Some(home)),
            PathBuf::from("~other/bin")
        );
    }

    #[test]
    fn tilde_command_expands_without_searching_path() {
        let Some(home) = home_dir() else {
            return;
        };
        let resolved = resolve_acp_command("~/bin/medi-folio-not-installed", None).unwrap();
        assert_eq!(resolved, home.join("bin/medi-folio-not-installed"));
    }

    #[test]
    fn path_helper_output_parses_quoted_assignment() {
        let parsed =
            parse_path_helper_output("PATH=\"/usr/bin:/bin:/opt/homebrew/bin\"; export PATH;\n")
                .unwrap();
        assert_eq!(parsed, OsString::from("/usr/bin:/bin:/opt/homebrew/bin"));
    }

    #[test]
    fn shell_path_output_ignores_prompts_and_ansi() {
        let raw = b"\x1b[31mwelcome\x1b[0m\nuser@host % \n/usr/bin:/opt/homebrew/bin\n";
        let parsed = parse_path_output(raw).unwrap();
        assert_eq!(parsed, OsString::from("/usr/bin:/opt/homebrew/bin"));

        let with_pwd = b"/usr/bin:/bin:/opt/homebrew/bin\n/Users/example/ws\n";
        let parsed = parse_path_output(with_pwd).unwrap();
        assert_eq!(parsed, OsString::from("/usr/bin:/bin:/opt/homebrew/bin"));
    }

    #[test]
    fn default_search_path_keeps_first_directory() {
        let merged = unique_absolute_dirs([
            Some(OsString::from("/usr/bin:/opt/homebrew/bin")),
            Some(OsString::from(
                "/opt/homebrew/bin:/Users/example/.local/bin",
            )),
            None,
        ]);
        assert_eq!(
            merged,
            vec![
                PathBuf::from("/usr/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/Users/example/.local/bin"),
            ]
        );
    }

    #[test]
    fn shell_command_captures_stdout() {
        let shell = Path::new("/bin/sh");
        if !is_executable_file(shell) {
            return;
        }
        let bytes = run_shell_command(
            shell,
            &["-c", "printf '%s\\n' /bin:/usr/bin"],
            Duration::from_secs(3),
        )
        .unwrap();
        let parsed = parse_path_output(&bytes).unwrap();
        assert_eq!(parsed, OsString::from("/bin:/usr/bin"));
    }
}
