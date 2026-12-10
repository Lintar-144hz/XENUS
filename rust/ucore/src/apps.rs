//! freedesktop `.desktop` registry and application launching.

use crate::events;
use crate::log;
use crate::process;
use crate::state::apps_state;
use crate::types::*;
use crate::util::*;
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

    apps[..count].sort_by(|a, b| {
        let an = &a.name[..cstr_len(&a.name)];
        let bn = &b.name[..cstr_len(&b.name)];
        an.cmp(bn)
    });

    // Correlate the registry with the live process table.
    let mut procs = [ZERO_PROC; MAX_PROC];
    let n = process::snapshot(&mut procs, MAX_PROC as i32);
    for i in 0..count {
        let mut first = [0u8; 192];
        let elen = cstr_len(&apps[i].exec);
        let cut = apps[i].exec[..elen]
            .iter()
            .position(|&b| b == b' ')
            .unwrap_or(elen);
        first[..cut].copy_from_slice(&apps[i].exec[..cut]);
        let mut want = [0u8; NAME];
        base_name(&first[..cut], &mut want);
        let wlen = cstr_len(&want);
        for j in 0..n as usize {
            let pname = &procs[j].name[..cstr_len(&procs[j].name)];
            let cmd = &procs[j].cmdline[..cstr_len(&procs[j].cmdline)];
            if pname == &want[..wlen] || (!cmd.is_empty() && contains(cmd, &want[..wlen])) {
                apps[i].running = 1;
                apps[i].pid = procs[j].pid;
                break;
            }
        }
    }

    let st = apps_state();
    st.apps = apps;
    st.count = count as i32;
    st.loaded = 1;
    count as i32
}

pub fn snapshot(out: &mut [App], max: i32) -> i32 {
    if max <= 0 || out.is_empty() {
        return 0;
    }
    if apps_state().loaded == 0 {
        load();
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
