//! freedesktop `.desktop` registry and application launching.

use crate::events;
use crate::log;
use crate::process;
use crate::state::apps_state;
use crate::types::*;
use crate::util::*;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const APP_DIRS: usize = 12;

fn trimmed(bytes: &[u8]) -> &[u8] {
    let mut start = 0usize;
    while start < bytes.len() && (bytes[start] == b' ' || bytes[start] == b'\t') {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start
        && (bytes[end - 1] == b'\n'
            || bytes[end - 1] == b'\r'
            || bytes[end - 1] == b' '
            || bytes[end - 1] == b'\t')
    {
        end -= 1;
    }
    &bytes[start..end]
}

fn trim_cstr(buf: &mut [u8]) {
    let len = cstr_len(buf);
    let clean = trimmed(&buf[..len]);
    let start = clean.as_ptr() as usize - buf.as_ptr() as usize;
    let n = clean.len();
    if start > 0 {
        buf.copy_within(start..start + n, 0);
    }
    for b in &mut buf[n..] {
        *b = 0;
    }
}

fn strip_exec_codes(buf: &mut [u8]) {
    let len = cstr_len(buf);
    let mut r = 0usize;
    let mut w = 0usize;
    while r < len {
        if buf[r] == b'%' && r + 1 < len {
            r += 2;
            continue;
        }
        buf[w] = buf[r];
        w += 1;
        r += 1;
    }
    for b in &mut buf[w..] {
        *b = 0;
    }
    trim_cstr(buf);
}

fn parse_desktop(path: &Path, apps: &mut [App; MAX_APPS], count: &mut usize) {
    let mut name = [0u8; NAME];
    let mut generic = [0u8; NAME];
    let mut exec = [0u8; 192];
    let mut icon = [0u8; NAME];
    let mut categories = [0u8; 96];
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut in_entry = false;
    let mut type_ok = false;

    for_each_line(path, |raw| {
        let mut line = [0u8; 512];
        let n = raw.len().min(line.len() - 1);
        line[..n].copy_from_slice(&raw[..n]);
        trim_cstr(&mut line);
        let llen = cstr_len(&line);
        if llen == 0 {
            return true;
        }
        if line[0] == b'[' {
            in_entry = trimmed(&line[..llen]) == b"[Desktop Entry]";
            return true;
        }
        if !in_entry || line[0] == b'#' {
            return true;
        }
        let eq = match line[..llen].iter().position(|&b| b == b'=') {
            Some(i) => i,
            None => return true,
        };
        let key = trimmed(&line[..eq]);
        let val = trimmed(&line[eq + 1..llen]);
        if key == b"Name" {
            copy_cstr(&mut name, val);
        } else if key == b"GenericName" {
            copy_cstr(&mut generic, val);
        } else if key == b"Exec" {
            copy_cstr(&mut exec, val);
        } else if key == b"Icon" {
            copy_cstr(&mut icon, val);
        } else if key == b"Categories" {
            copy_cstr(&mut categories, val);
        } else if key == b"Terminal" {
            terminal = val == b"true";
        } else if key == b"NoDisplay" {
            no_display = val == b"true";
        } else if key == b"Hidden" {
            hidden = val == b"true";
        } else if key == b"Type" {
            type_ok = val == b"Application";
        }
        true
    });

    if no_display || hidden || cstr_len(&name) == 0 || cstr_len(&exec) == 0 {
        return;
    }
    if !type_ok {
        return;
    }
    strip_exec_codes(&mut exec);
    if cstr_len(&exec) == 0 || *count >= MAX_APPS {
        return;
    }
    let ex = &exec[..cstr_len(&exec)];
    for i in 0..*count {
        if &apps[i].exec[..cstr_len(&apps[i].exec)] == ex {
            return;
        }
    }

    let mut a = ZERO_APP;
    copy_cstr(&mut a.name, &name[..cstr_len(&name)]);
    copy_cstr(&mut a.generic_name, &generic[..cstr_len(&generic)]);
    copy_cstr(&mut a.exec, ex);
    copy_cstr(&mut a.icon, &icon[..cstr_len(&icon)]);
    copy_cstr(&mut a.categories, &categories[..cstr_len(&categories)]);
    a.terminal = terminal as i32;
    a.pid = -1;
    apps[*count] = a;
    *count += 1;
}

fn scan_dir(dir: &[u8], apps: &mut [App; MAX_APPS], count: &mut usize) {
    let mut iter = match DirIter::open_bytes(dir) {
        Some(d) => d,
        None => return,
    };
    let mut name = [0u8; 256];
    while iter.next_name(&mut name) {
        let len = cstr_len(&name);
        if len == 0 || name[0] == b'.' || len < 8 {
            continue;
        }
        if &name[len - 8..len] != b".desktop" {
            continue;
        }
        if *count >= MAX_APPS {
            break;
        }
        let mut path = Buf::<1024>::new();
        path.push_bytes(dir);
        path.push(b'/');
        path.push_bytes(&name[..len]);
        parse_desktop(path.as_path(), apps, count);
    }
}

/// Allocation-free strcasecmp ordering with a byte tiebreak.
fn cmp_ci(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    let n = a.len().min(b.len());
    for i in 0..n {
        let x = a[i].to_ascii_lowercase();
        let y = b[i].to_ascii_lowercase();
        if x != y {
            return x.cmp(&y);
        }
    }
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn base_name(path: &[u8], out: &mut [u8]) {
    let start = path.iter().rposition(|&b| b == b'/').map(|i| i + 1).unwrap_or(0);
    let clean = &path[start..];
    copy_cstr(out, clean);
}

pub fn load() -> i32 {
    let mut apps = [ZERO_APP; MAX_APPS];
    let mut count = 0usize;
    let mut dirs: [Buf<PATH>; APP_DIRS] = core::array::from_fn(|_| Buf::new());
    let mut nd = 0usize;

    if let Some(home) = getenv_bytes(b"HOME") {
        if !home.is_empty() {
            dirs[nd].push_bytes(home);
            dirs[nd].push_str("/.local/share/applications");
            nd += 1;
        }
    }
    dirs[nd].push_str("/usr/local/share/applications");
    nd += 1;
    if nd < APP_DIRS {
        if let Some(prefix) = getenv_bytes(b"PREFIX") {
            if !prefix.is_empty() {
                dirs[nd].push_bytes(prefix);
                dirs[nd].push_str("/share/applications");
                nd += 1;
            }
        }
    }
    if nd < APP_DIRS {
        if let Some(xdg) = getenv_bytes(b"XDG_DATA_DIRS") {
            if !xdg.is_empty() {
                let mut rest = xdg;
                loop {
                    let (tok, next) = match rest.iter().position(|&b| b == b':') {
                        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
                        None => (rest, None),
                    };
                    if nd >= APP_DIRS {
                        break;
                    }
                    if !tok.is_empty() {
                        dirs[nd].push_bytes(tok);
                        dirs[nd].push_str("/applications");
                        nd += 1;
                    }
                    match next {
                        Some(n) if !n.is_empty() => rest = n,
                        _ => break,
                    }
                }
            }
        }
    }
    if nd < APP_DIRS {
        dirs[nd].push_str("/usr/share/applications");
        nd += 1;
    }

    for i in 0..nd {
        if !dirs[i].as_slice().is_empty() {
            scan_dir(dirs[i].as_slice(), &mut apps, &mut count);
        }
    }

    // Case-insensitive label order (matches the launcher's historic qsort).
    apps[..count].sort_by(|a, b| {
        cmp_ci(
            &a.name[..cstr_len(&a.name)],
            &b.name[..cstr_len(&b.name)],
        )
    });

    let st = apps_state();
    st.apps = apps;
    st.count = count as i32;
    st.loaded = 1;
    st.correlated = 0;
    count as i32
}

/// Mark which registry entries currently have a live process.  Costs one
/// /proc walk, so the menu path never pays for it.
fn correlate() {
    let st = apps_state();
    let count = st.count.max(0) as usize;
    st.correlated = 1;
    let mut procs = [ZERO_PROC; MAX_PROC];
    let n = process::snapshot(&mut procs, MAX_PROC as i32);
    for i in 0..count {
        st.apps[i].running = 0;
        st.apps[i].pid = -1;
        let mut first = [0u8; 192];
        let elen = cstr_len(&st.apps[i].exec);
        let cut = st.apps[i].exec[..elen]
            .iter()
            .position(|&b| b == b' ')
            .unwrap_or(elen);
        first[..cut].copy_from_slice(&st.apps[i].exec[..cut]);
        let mut want = [0u8; NAME];
        base_name(&first[..cut], &mut want);
        let wlen = cstr_len(&want);
        if wlen == 0 {
            continue;
        }
        for j in 0..n as usize {
            let pname = &procs[j].name[..cstr_len(&procs[j].name)];
            let cmd = &procs[j].cmdline[..cstr_len(&procs[j].cmdline)];
            if pname == &want[..wlen] || (!cmd.is_empty() && contains(cmd, &want[..wlen])) {
                st.apps[i].running = 1;
                st.apps[i].pid = procs[j].pid;
                break;
            }
        }
    }
}

pub fn snapshot(out: &mut [App], max: i32) -> i32 {
    if max <= 0 || out.is_empty() {
        return 0;
    }
    if apps_state().loaded == 0 {
        load();
    }
    if apps_state().correlated == 0 {
        correlate();
    }
    let st = apps_state();
    let mut i = 0i32;
    while i < st.count && i < max {
        out[i as usize] = st.apps[i as usize];
        i += 1;
    }
    i
}

pub fn launch(index: i32) -> i32 {
    if index < 0 || index >= apps_state().count {
        return ERR_ARG;
    }
    let mut exec = [0u8; 192];
    let mut name = [0u8; NAME];
    {
        let st = apps_state();
        copy_cstr(&mut exec, &st.apps[index as usize].exec);
        copy_cstr(&mut name, &st.apps[index as usize].name);
    }
    if crate::runner::spawn_detached_line(&exec[..cstr_len(&exec)]) < 0 {
        return ERR;
    }

    let mut text = Buf::<220>::new();
    text.push_str("launched ");
    text.push_bytes(&name[..cstr_len(&name)]);
    let mut msg = Buf::<240>::new();
    msg.push_str("app: ");
    msg.push_bytes(text.as_slice());
    log::write(1, msg.as_slice());
    events::emit(EV_PROCESS, b"applications", text.as_slice());
    OK
}

pub fn refresh() -> i32 {
    load()
}

// ------------------------------------------------- application detection --
//
// The executable name lists live here (not in src/apps.c) so detection has a
// single owner.  Every lookup is bounded: `util::cmdline_exists` walks PATH
// plus the Termux fallback directories and never allocates.

pub const PICK_TERMINAL: i32 = 0;
pub const PICK_EDITOR: i32 = 1;
pub const PICK_BROWSER: i32 = 2;
pub const PICK_FILEMANAGER: i32 = 3;
pub const PICK_IMAGEVIEWER: i32 = 4;
pub const PICK_MEDIAPLAYER: i32 = 5;
pub const PICK_XDG_OPEN: i32 = 6;

static TERMINALS: [&[u8]; 19] = [
    b"x-terminal-emulator", b"xterm", b"uxterm", b"urxvt", b"rxvt", b"st",
    b"aterm", b"xfce4-terminal", b"gnome-terminal", b"konsole", b"lxterminal",
    b"sakura", b"qterminal", b"mate-terminal", b"terminator", b"tilix",
    b"alacritty", b"kitty", b"foot",
];
static EDITORS_GUI: [&[u8]; 11] = [
    b"gedit", b"gnome-text-editor", b"mousepad", b"leafpad", b"xed", b"kate",
    b"kwrite", b"geany", b"code", b"sublime_text", b"emacs",
];
static EDITORS_CLI: [&[u8]; 5] = [b"vi", b"vim", b"nvim", b"nano", b"micro"];
static BROWSERS: [&[u8]; 11] = [
    b"firefox", b"firefox-esr", b"chromium", b"chromium-browser",
    b"google-chrome", b"google-chrome-stable", b"brave-browser",
    b"falkon", b"midori", b"epiphany", b"xdg-open",
];
static FILEMANAGERS_GUI: [&[u8]; 10] = [
    b"pcmanfm", b"thunar", b"nautilus", b"dolphin", b"nemo", b"caja", b"rox",
    b"xfe", b"spacefm", b"pcmanfm-qt",
];
static FILEMANAGERS_CLI: [&[u8]; 5] = [b"mc", b"ranger", b"vifm", b"nnn", b"lf"];
static IMAGEVIEWERS: [&[u8]; 7] = [
    b"feh", b"nsxiv", b"sxiv", b"display", b"eog", b"ristretto", b"gpicview",
];
static MEDIAPLAYERS: [&[u8]; 4] = [b"mpv", b"vlc", b"mplayer", b"ffplay"];

/// PATH-only executable lookup, matching the historic C detector: no extra
/// fallback directories, an unset PATH behaves like /usr/bin:/bin.
fn path_exists(name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    if name.contains(&b'/') {
        return access_ok(Path::new(std::ffi::OsStr::from_bytes(name)), X_OK);
    }
    let env = getenv_bytes(b"PATH").unwrap_or(b"/usr/bin:/bin");
    let mut rest = env;
    loop {
        let (part, next) = match rest.iter().position(|&b| b == b':') {
            Some(i) => (&rest[..i], Some(&rest[i + 1..])),
            None => (rest, None),
        };
        if !part.is_empty() && part.len() + name.len() + 2 <= PATH {
            let mut p = Buf::<PATH>::new();
            p.push_bytes(part);
            p.push(b'/');
            p.push_bytes(name);
            if access_ok(p.as_path(), X_OK) {
                return true;
            }
        }
        match next {
            Some(n) => rest = n,
            None => break,
        }
    }
    false
}

/// Public `apps_have()` predicate: same lookup rules as detection.
pub fn have(name: &[u8]) -> bool {
    path_exists(name)
}

fn first_present(names: &[&[u8]], out: &mut [u8]) -> bool {
    for name in names {
        if path_exists(name) {
            copy_cstr(out, name);
            return true;
        }
    }
    false
}

fn first_present_env(vars: &[&[u8]], out: &mut [u8]) -> bool {
    for var in vars {
        if let Some(val) = getenv_bytes(var) {
            if !val.is_empty() && path_exists(val) {
                copy_cstr(out, val);
                return true;
            }
        }
    }
    false
}

/// Detect the preferred executable for `kind`; writes the bare name.
pub fn detect(kind: i32, out: &mut [u8]) -> bool {
    if out.is_empty() {
        return false;
    }
    out[0] = 0;
    match kind {
        PICK_TERMINAL => first_present(&TERMINALS, out),
        PICK_EDITOR => {
            first_present_env(&[b"VISUAL", b"EDITOR"], out)
                || first_present(&EDITORS_GUI, out)
                || first_present(&EDITORS_CLI, out)
        }
        PICK_BROWSER => first_present(&BROWSERS, out),
        PICK_FILEMANAGER => {
            first_present(&FILEMANAGERS_GUI, out) || first_present(&FILEMANAGERS_CLI, out)
        }
        PICK_IMAGEVIEWER => first_present(&IMAGEVIEWERS, out),
        PICK_MEDIAPLAYER => first_present(&MEDIAPLAYERS, out),
        PICK_XDG_OPEN => first_present(&[b"xdg-open"], out),
        _ => false,
    }
}

/// Non-zero when the detected program opens its own window (no terminal needed).
pub fn is_gui(kind: i32, name: &[u8]) -> bool {
    let list: &[&[u8]] = match kind {
        PICK_EDITOR => &EDITORS_GUI,
        PICK_FILEMANAGER => &FILEMANAGERS_GUI,
        _ => return false,
    };
    list.iter().any(|n| *n == name)
}

fn ext_of(path: &[u8]) -> &[u8] {
    let dot = match path.iter().rposition(|&b| b == b'.') {
        Some(i) => i,
        None => return b"",
    };
    if let Some(slash) = path.iter().rposition(|&b| b == b'/') {
        if dot < slash {
            return b"";
        }
    }
    &path[dot + 1..]
}

fn ext_in(ext: &[u8], list: &[&[u8]]) -> bool {
    !ext.is_empty() && list.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

static K_IMAGES: [&[u8]; 16] = [
    b"jpg", b"jpeg", b"png", b"gif", b"bmp", b"svg", b"webp", b"ico", b"tif",
    b"tiff", b"ppm", b"pgm", b"xbm", b"xpm", b"avif", b"jxl",
];
static K_VIDEOS: [&[u8]; 15] = [
    b"mp4", b"mkv", b"webm", b"avi", b"mov", b"m4v", b"mpg", b"mpeg", b"flv",
    b"ts", b"mts", b"wmv", b"3gp", b"ogv", b"m2ts",
];
static K_AUDIOS: [&[u8]; 14] = [
    b"mp3", b"flac", b"ogg", b"oga", b"wav", b"m4a", b"aac", b"opus", b"wma",
    b"ape", b"mid", b"midi", b"mka", b"alac",
];
static K_TEXTS: [&[u8]; 24] = [
    b"txt", b"md", b"log", b"c", b"h", b"cpp", b"hpp", b"py", b"sh", b"conf",
    b"cfg", b"ini", b"json", b"xml", b"csv", b"patch", b"diff", b"desktop",
    b"yml", b"yaml", b"toml", b"cmake", b"mk", b"rst",
];
static K_ARCHIVES: [&[u8]; 14] = [
    b"zip", b"tar", b"gz", b"tgz", b"bz2", b"xz", b"7z", b"rar", b"lz", b"zst",
    b"jar", b"deb", b"rpm", b"iso",
];
static K_HTML: [&[u8]; 3] = [b"html", b"htm", b"xhtml"];

pub const F_KIND_OTHER: i32 = 0;
pub const F_KIND_IMAGE: i32 = 1;
pub const F_KIND_VIDEO: i32 = 2;
pub const F_KIND_AUDIO: i32 = 3;
pub const F_KIND_TEXT: i32 = 4;
pub const F_KIND_ARCHIVE: i32 = 5;
pub const F_KIND_HTML: i32 = 6;

/// Extension classification, matching the F_KIND_* contract in src/xenus.h.
pub fn file_kind(path: &[u8]) -> i32 {
    if path.is_empty() {
        return F_KIND_OTHER;
    }
    let ext = ext_of(path);
    for (list, kind) in [
        (&K_IMAGES[..], F_KIND_IMAGE),
        (&K_VIDEOS[..], F_KIND_VIDEO),
        (&K_AUDIOS[..], F_KIND_AUDIO),
        (&K_TEXTS[..], F_KIND_TEXT),
        (&K_ARCHIVES[..], F_KIND_ARCHIVE),
        (&K_HTML[..], F_KIND_HTML),
    ] {
        if ext_in(ext, list) {
            return kind;
        }
    }
    F_KIND_OTHER
}

// ------------------------------------------------------------- launcher --
//
// The start menu is assembled here so `.desktop` parsing, dedupe and the
// hide-list exist exactly once.  Layout matches MenuEntry in src/xenus.h.

pub const MENU_LABEL: usize = 64;
pub const MENU_CMD: usize = 256;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MenuEntry {
    pub label: [u8; MENU_LABEL],
    pub cmd: [u8; MENU_CMD],
}

pub const ZERO_MENU_ENTRY: MenuEntry = MenuEntry {
    label: [0u8; MENU_LABEL],
    cmd: [0u8; MENU_CMD],
};

static HIDDEN: [&[u8]; 5] = [
    b"editor",
    b"control panel",
    b"imagemagick",
    b"removable drives and media",
    b"mpv media player",
];

fn contains_ci(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    let first = needle[0].to_ascii_lowercase();
    for i in 0..=hay.len() - needle.len() {
        if hay[i].to_ascii_lowercase() != first {
            continue;
        }
        if hay[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            return true;
        }
    }
    false
}

fn entry_hidden(label: &[u8], cmd: &[u8]) -> bool {
    HIDDEN
        .iter()
        .any(|h| contains_ci(label, h) || contains_ci(cmd, h))
}

fn label_taken(out: &[MenuEntry], n: usize, label: &[u8]) -> bool {
    out[..n].iter().any(|e| {
        let l = &e.label[..cstr_len(&e.label)];
        l.eq_ignore_ascii_case(label)
    })
}

/// Terminal to use for `Terminal=true` entries; honours the config override.
fn terminal_name(over: &[u8], out: &mut [u8]) -> bool {
    if !over.is_empty() {
        let has_space = over.iter().any(|&b| b == b' ' || b == b'\t');
        if has_space || path_exists(over) {
            copy_cstr(out, over);
            return true;
        }
        /* Explicit but unusable: do not silently pick another terminal. */
        out[0] = 0;
        return false;
    }
    detect(PICK_TERMINAL, out)
}

fn entry_cmd(app: &App, term: &[u8]) -> MenuEntry {
    let mut e = ZERO_MENU_ENTRY;
    let exec = &app.exec[..cstr_len(&app.exec)];
    if app.terminal != 0 && !term.is_empty() {
        let mut text = Buf::<MENU_CMD>::new();
        text.push_bytes(term);
        text.push_str(" -e ");
        text.push_bytes(exec);
        copy_cstr(&mut e.cmd, text.as_slice());
    } else {
        copy_cstr(&mut e.cmd, exec);
    }
    e
}

/// Build the start menu: pinned entries, separator, installed apps,
/// separator, Security Center.  Returns the entry count written.
pub fn menu_build(pinned: &[MenuEntry], term_override: &[u8], out: &mut [MenuEntry]) -> i32 {
    if out.is_empty() {
        return 0;
    }
    if apps_state().loaded == 0 {
        load();
    }
    let max = out.len();
    let mut n = 0usize;

    for pin in pinned {
        if n >= max {
            return n as i32;
        }
        let label = &pin.label[..cstr_len(&pin.label)];
        let cmd = &pin.cmd[..cstr_len(&pin.cmd)];
        if entry_hidden(label, cmd) {
            continue;
        }
        out[n] = *pin;
        n += 1;
    }

    let mut term = [0u8; NAME];
    terminal_name(term_override, &mut term);
    let term = &term[..cstr_len(&term)];
    let st = apps_state();
    let apps_len = st.count.max(0) as usize;
    let mut visible = 0usize;
    for i in 0..apps_len {
        let name = &st.apps[i].name[..cstr_len(&st.apps[i].name)];
        let cmd = entry_cmd(&st.apps[i], term);
        if !entry_hidden(name, &cmd.cmd[..cstr_len(&cmd.cmd)]) {
            visible += 1;
        }
    }
    if visible > 0 && n < max {
        out[n] = ZERO_MENU_ENTRY;
        out[n].label[0] = b'-';
        n += 1;
        for i in 0..apps_len {
            if n >= max {
                break;
            }
            let name = &st.apps[i].name[..cstr_len(&st.apps[i].name)];
            let mut e = entry_cmd(&st.apps[i], term);
            if entry_hidden(name, &e.cmd[..cstr_len(&e.cmd)])
                || label_taken(out, n, name)
            {
                continue;
            }
            copy_cstr(&mut e.label, name);
            out[n] = e;
            n += 1;
        }
    }
    if n > 0 && n < max {
        out[n] = ZERO_MENU_ENTRY;
        out[n].label[0] = b'-';
        n += 1;
    }
    if n < max {
        let mut e = ZERO_MENU_ENTRY;
        copy_cstr(&mut e.label, b"Security Center");
        copy_cstr(&mut e.cmd, b"@security");
        out[n] = e;
        n += 1;
    }
    n as i32
}

/// XDG autostart entries (`$HOME/.config/autostart/*.desktop`).  One-shot:
/// the caller spawns them through the security gate.
pub fn autostart(term_override: &[u8], out: &mut [MenuEntry]) -> i32 {
    if out.is_empty() {
        return 0;
    }
    let home = match getenv_bytes(b"HOME") {
        Some(h) if !h.is_empty() => h,
        _ => return 0,
    };
    let mut dir = Buf::<512>::new();
    dir.push_bytes(home);
    dir.push_str("/.config/autostart");
    let mut iter = match DirIter::open_bytes(dir.as_slice()) {
        Some(d) => d,
        None => return 0,
    };
    let mut term = [0u8; NAME];
    terminal_name(term_override, &mut term);
    let term = &term[..cstr_len(&term)];
    let mut apps = [ZERO_APP; MAX_APPS];
    let mut name = [0u8; 256];
    let mut n = 0usize;
    while n < out.len() && iter.next_name(&mut name) {
        let len = cstr_len(&name);
        if len <= 8 || &name[len - 8..len] != b".desktop" {
            continue;
        }
        let mut path = Buf::<1024>::new();
        path.push_bytes(dir.as_slice());
        path.push(b'/');
        path.push_bytes(&name[..len]);
        let mut count = 0usize;
        parse_desktop(path.as_path(), &mut apps, &mut count);
        for a in &apps[..count] {
            if n >= out.len() {
                break;
            }
            if cstr_len(&a.exec) == 0 {
                continue;
            }
            let mut e = entry_cmd(a, term);
            copy_cstr(&mut e.label, &a.name[..cstr_len(&a.name)]);
            out[n] = e;
            n += 1;
        }
    }
    n as i32
}
