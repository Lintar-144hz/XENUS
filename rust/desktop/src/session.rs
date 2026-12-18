//! Session management: XDG autostart, bounded session state (workspace and
//! applications) and consent-gated restore.
//!
//! Nothing here forks a supervisor or starts a daemon.  Restore decisions are
//! made from the existing configuration channels and applied by the shell
//! during startup or logout.

use core::ffi::{c_char, c_int};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::config;
use crate::util;

const STATE_VERSION: &str = "1";
const MAX_APPS: usize = 32;

#[derive(Default, Clone)]
pub struct SessionState {
    pub workspace: i32,
    pub apps: Vec<String>,
}

static STATE: Mutex<Option<SessionState>> = Mutex::new(None);

fn state_path() -> Option<PathBuf> {
    util::session_state_path().map(|p| p.join("state"))
}

fn parse_state(text: &str) -> SessionState {
    let mut state = SessionState::default();
    let mut version_ok = false;
    for line in text.lines().take(256) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "version" => version_ok = value.trim() == STATE_VERSION,
            "workspace" => {
                if let Ok(v) = value.trim().parse::<i32>() {
                    if (0..16).contains(&v) {
                        state.workspace = v;
                    }
                }
            }
            "app" => {
                let command = value.trim();
                if state.apps.len() < MAX_APPS
                    && !command.is_empty()
                    && command.len() <= 1024
                    && util::parse_exec(command).is_some()
                {
                    state.apps.push(command.to_string());
                }
            }
            _ => {}
        }
    }
    if !version_ok {
        return SessionState::default();
    }
    state
}

pub fn load() -> SessionState {
    let parsed = state_path()
        .and_then(|p| util::read_text(&p, 64 * 1024))
        .map(|text| parse_state(&text))
        .unwrap_or_default();
    *STATE.lock().unwrap() = Some(parsed.clone());
    parsed
}

pub fn snapshot() -> SessionState {
    STATE
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| load())
}

pub fn save(workspace: i32, apps: &[String]) -> Result<(), String> {
    let path = state_path().ok_or_else(|| "no session state directory".to_string())?;
    let mut text = String::new();
    text.push_str("# XENUS session state (version 1)\n");
    text.push_str(&format!("version={STATE_VERSION}\n"));
    text.push_str(&format!("workspace={}\n", workspace.clamp(0, 15)));
    for app in apps.iter().take(MAX_APPS) {
        if app.len() <= 1024
            && !app.bytes().any(|b| b == b'\n' || b == b'\r' || b == 0)
            && util::parse_exec(app).is_some()
        {
            text.push_str("app=");
            text.push_str(app);
            text.push('\n');
        }
    }
    if text.len() > 32 * 1024 {
        return Err("session state too large".into());
    }
    util::write_atomic(&path, text.as_bytes(), 0o600).map_err(|e| e.to_string())?;
    *STATE.lock().unwrap() = Some(SessionState {
        workspace: workspace.clamp(0, 15),
        apps: apps.iter().take(MAX_APPS).cloned().collect(),
    });
    Ok(())
}

pub fn clear() -> Result<(), String> {
    *STATE.lock().unwrap() = None;
    if let Some(path) = state_path() {
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        Ok(())
    }
}

/// Restore applications only when the user opted in twice: the channel
/// `restore_windows` enables the feature and `restore_consent` records the
/// explicit consent prompt.  Missing executables are skipped, never replaced
/// by an approximation.
pub fn restore_apps(state: &SessionState) -> usize {
    if !config::get_bool("xenus.session", "restore_windows", false)
        || !config::get_bool("xenus.session", "restore_consent", false)
    {
        return 0;
    }
    let mut started = 0;
    for command in state.apps.iter().take(MAX_APPS) {
        let Some(argv) = util::parse_exec(command) else {
            continue;
        };
        if util::which(&argv[0]).is_none() {
            continue;
        }
        if util::spawn_argv(&argv).is_ok() {
            started += 1;
        }
    }
    started
}

pub fn grant_consent() -> Result<(), String> {
    config::set_bool("xenus.session", "restore_windows", true)?;
    config::set_bool("xenus.session", "restore_consent", true)
}

pub fn revoke_consent() -> Result<(), String> {
    config::set_bool("xenus.session", "restore_consent", false)
}

// ------------------------------------------------------------- autostart --

struct AutostartEntry {
    exec: String,
    hidden: bool,
    only: Vec<String>,
    not: Vec<String>,
    try_exec: Option<String>,
    enabled: bool,
    terminal: bool,
}

fn parse_autostart(path: &Path) -> Option<AutostartEntry> {
    let text = util::read_text(path, 128 * 1024)?;
    let mut in_section = false;
    let mut entry = AutostartEntry {
        exec: String::new(),
        hidden: false,
        only: Vec::new(),
        not: Vec::new(),
        try_exec: None,
        enabled: true,
        terminal: false,
    };
    for line in text.lines().take(2048) {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[Desktop Entry]");
            continue;
        }
        if !in_section || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" if !value.eq_ignore_ascii_case("Application") => return None,
            "Exec" => entry.exec = value.to_string(),
            "Hidden" => entry.hidden = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => {}
            "Terminal" => entry.terminal = value.eq_ignore_ascii_case("true"),
            "TryExec" => entry.try_exec = Some(value.to_string()),
            "OnlyShowIn" => entry.only = split_list(value),
            "NotShowIn" => entry.not = split_list(value),
            "X-GNOME-Autostart-enabled" => {
                entry.enabled = !value.eq_ignore_ascii_case("false")
            }
            _ => {}
        }
    }
    if entry.exec.is_empty() || entry.exec.len() > 4096 {
        return None;
    }
    Some(entry)
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(16)
        .collect()
}

fn desktop_matches(entry: &AutostartEntry) -> bool {
    if entry.hidden || !entry.enabled || entry.terminal {
        return false;
    }
    if let Some(try_exec) = &entry.try_exec {
        if util::which(try_exec).is_none() {
            return false;
        }
    }
    let current: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    if !entry.only.is_empty()
        && !entry
            .only
            .iter()
            .any(|s| current.iter().any(|c| c.eq_ignore_ascii_case(s)))
    {
        return false;
    }
    if entry
        .not
        .iter()
        .any(|s| current.iter().any(|c| c.eq_ignore_ascii_case(s)))
    {
        return false;
    }
    true
}

fn autostart_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(user) = util::config_home() {
        dirs.push(user.join("autostart"));
    }
    for dir in std::env::var("XDG_CONFIG_DIRS")
        .unwrap_or_else(|_| "/etc/xdg".to_string())
        .split(':')
        .take(8)
    {
        if dir.is_empty() {
            continue;
        }
        dirs.push(PathBuf::from(dir).join("autostart"));
    }
    dirs
}

fn collect_autostart() -> Vec<(String, AutostartEntry)> {
    let mut collected: BTreeMap<String, AutostartEntry> = BTreeMap::new();
    for dir in autostart_dirs() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten().take(256) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // Earlier directories take precedence, matching the XDG spec.
            if collected.contains_key(name) {
                continue;
            }
            if let Some(parsed) = parse_autostart(&path) {
                collected.insert(name.to_string(), parsed);
            }
        }
    }
    collected.into_iter().collect()
}

/// Launch eligible autostart entries exactly once per shell start.
pub fn run_autostart() -> usize {
    if !config::get_bool("xenus.session", "autostart", true) {
        return 0;
    }
    let mut started = 0;
    for (_, entry) in collect_autostart().into_iter().take(32) {
        if !desktop_matches(&entry) {
            continue;
        }
        let Some(argv) = util::parse_exec(&entry.exec) else {
            continue;
        };
        if util::which(&argv[0]).is_none() {
            continue;
        }
        if util::spawn_argv(&argv).is_ok() {
            started += 1;
        }
    }
    started
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub extern "C" fn xenus_desktop_session_load() -> c_int {
    let state = load();
    state.apps.len().min(i32::MAX as usize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_session_save(
    workspace: c_int,
    apps: *const c_char,
) -> c_int {
    let list = if apps.is_null() {
        Vec::new()
    } else {
        util::cstr(apps)
            .map(|bytes| {
                String::from_utf8_lossy(bytes)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .take(MAX_APPS)
                    .collect()
            })
            .unwrap_or_default()
    };
    match save(workspace, &list) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_workspace() -> c_int {
    snapshot().workspace
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_restore_apps() -> c_int {
    restore_apps(&snapshot()) as c_int
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_autostart() -> c_int {
    run_autostart() as c_int
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_grant_consent() -> c_int {
    if grant_consent().is_ok() {
        0
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_revoke_consent() -> c_int {
    if revoke_consent().is_ok() {
        0
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_session_state_path(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let path = state_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        path.as_bytes(),
    );
}

#[no_mangle]
pub extern "C" fn xenus_desktop_session_consent_granted() -> c_int {
    if config::get_bool("xenus.session", "restore_consent", false) {
        1
    } else {
        0
    }
}
