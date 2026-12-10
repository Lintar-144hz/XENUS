//! Process viewer / manager backed directly by /proc.

use crate::events;
use crate::log;
use crate::state::proc_state;
use crate::system;
use crate::types::*;
use crate::util::*;

fn push_u32(buf: &mut Buf<64>, mut value: u32) {
    let mut tmp = [0u8; 12];
    let mut i = tmp.len();
    if value == 0 {
        i -= 1;
        tmp[i] = b'0';
    } else {
        while value > 0 {
            i -= 1;
            tmp[i] = b'0' + (value % 10) as u8;
            value /= 10;
        }
    }
    buf.push_bytes(&tmp[i..]);
}

fn proc_path(pid: i32, suffix: &[u8]) -> Buf<64> {
    let mut p = Buf::<64>::new();
    p.push_str("/proc/");
    push_u32(&mut p, pid as u32);
    p.push_bytes(suffix);
    p
}

fn numeric_name(name: &[u8]) -> bool {
    !name.is_empty() && name.iter().all(|b| b.is_ascii_digit())
}

fn read_uid(pid: i32) -> u32 {
    let p = proc_path(pid, b"/status");
    let mut uid = 0u32;
    for_each_line(p.as_path(), |line| {
        if starts_with(line, b"Uid:") {
            if let (Some(v), _) = parse_u64(&line[4..]) {
                uid = v as u32;
            }
            return false;
        }
        true
    });
    uid
}

fn read_cmdline(pid: i32, out: &mut [u8]) {
    if out.is_empty() {
        return;
    }
    out[0] = 0;
    let p = proc_path(pid, b"/cmdline");
    let cap = out.len() - 1;
    let n = match read_file_into(p.as_path(), &mut out[..cap]) {
        Some(n) => n,
        None => return,
    };
    out[n] = 0;
    for b in &mut out[..n] {
        if *b == 0 {
            *b = b' ';
        }
    }
}

fn hist_lookup(pid: i32) -> u64 {
    let st = proc_state();
    for i in 0..st.hist_n as usize {
        if st.hist[i].pid == pid {
            return st.hist[i].ticks;
        }
    }
    0
}

fn hist_store(pid: i32, ticks: u64) {
    let st = proc_state();
    for i in 0..st.hist_n as usize {
        if st.hist[i].pid == pid {
            st.hist[i].ticks = ticks;
            return;
        }
    }
    if st.hist_n < MAX_PROC as i32 {
        st.hist[st.hist_n as usize].pid = pid;
        st.hist[st.hist_n as usize].ticks = ticks;
        st.hist_n += 1;
    }
}

struct StatInfo {
    ppid: i32,
    threads: i32,
    utime: u64,
    stime: u64,
    rss_pages: i64,
    state: char,
    name: [u8; NAME],
}

fn parse_proc_stat(stat: &[u8]) -> Option<StatInfo> {
    let open = stat.iter().position(|&b| b == b'(')?;
    let close = stat.iter().rposition(|&b| b == b')')?;
    if close < open {
        return None;
    }
    let mut name = [0u8; NAME];
    let bound = (close - open - 1).min(NAME - 1);
    name[..bound].copy_from_slice(&stat[open + 1..open + 1 + bound]);

    let tail = &stat[close + 1..];
    let mut field = 2i32;
    let mut state = '?';
    let mut ppid = 0i32;
    let mut utime = 0u64;
    let mut stime = 0u64;
    let mut threads = 0i32;
    let mut rss_pages = 0i64;
    for_each_token(tail, |tok| {
        field += 1;
        if field == 3 {
            state = tok.first().copied().unwrap_or(b'?') as char;
        } else if field == 4 {
            ppid = parse_u64(tok).0.unwrap_or(0) as i32;
        } else if field == 14 {
            utime = parse_u64(tok).0.unwrap_or(0);
        } else if field == 15 {
            stime = parse_u64(tok).0.unwrap_or(0);
        } else if field == 20 {
            threads = parse_u64(tok).0.unwrap_or(0) as i32;
        } else if field == 24 {
            rss_pages = parse_u64(tok).0.unwrap_or(0) as i64;
        }
    });
    Some(StatInfo { ppid, threads, utime, stime, rss_pages, state, name })
}

pub fn snapshot(out: &mut [Proc], max: i32) -> i32 {
    if max <= 0 || out.is_empty() {
        return 0;
    }
    let max = max.min(out.len() as i32);
    let total = system::cpu_total_ticks();
    let dtotal = {
        let st = proc_state();
        if st.last_total != 0 && total > st.last_total {
            total - st.last_total
        } else {
            0
        }
    };
    let cpus = cpu_count();
    let mut load = ZERO_LOAD;
    let mem_total = if system::load(&mut load) == 0 {
        load.mem.total_kb
    } else {
        0
    };

    let mut dir = match DirIter::open("/proc") {
        Some(d) => d,
        None => return 0,
    };

    let mut n = 0usize;
    let mut name_buf = [0u8; 256];
    while dir.next_name(&mut name_buf) && n < max as usize {
        let name_len = cstr_len(&name_buf);
        let entry = &name_buf[..name_len];
        if !numeric_name(entry) {
            continue;
        }
        let pid = match parse_u64(entry).0 {
            Some(v) if v > 0 && v <= i32::MAX as u64 => v as i32,
            _ => continue,
        };

        let stat_path = proc_path(pid, b"/stat");
        let mut stat = [0u8; 512];
        if read_line(stat_path.as_path(), &mut stat).is_none() {
            continue;
        }
        let stat_len = cstr_len(&stat);
        let parsed = match parse_proc_stat(&stat[..stat_len]) {
            Some(p) => p,
            None => continue,
        };

        let mut p = ZERO_PROC;
        p.pid = pid;
        p.name = parsed.name;
        p.state = parsed.state as u8;
        p.ppid = parsed.ppid;
        p.threads = if parsed.threads > 0 { parsed.threads } else { 1 };
        p.kernel_thread = if pid == 2 || parsed.ppid == 2 { 1 } else { 0 };
        p.uid = read_uid(pid);
        let ticks = parsed.utime.wrapping_add(parsed.stime);
        p.cpu_ticks = ticks;
        if dtotal > 0 {
            let old = hist_lookup(pid);
            let dt = ticks.saturating_sub(old);
            p.cpu_percent = dt as f64 * 100.0 * cpus as f64 / dtotal as f64;
        }
        hist_store(pid, ticks);
        if parsed.rss_pages > 0 {
            p.rss_kb = parsed.rss_pages as u64 * page_kb();
        }
        if mem_total > 0 {
            p.mem_percent = p.rss_kb as f64 * 100.0 / mem_total as f64;
        }
        read_cmdline(pid, &mut p.cmdline);
        out[n] = p;
        n += 1;
    }
    drop(dir);
    proc_state().last_total = total;

    // top-like ordering: busiest first, then memory.
    for i in 1..n {
        let key = out[i];
        let mut j = i;
        while j > 0
            && (out[j - 1].cpu_percent < key.cpu_percent
                || (out[j - 1].cpu_percent == key.cpu_percent
                    && out[j - 1].mem_percent < key.mem_percent))
        {
            out[j] = out[j - 1];
            j -= 1;
        }
        out[j] = key;
    }
    n as i32
}

pub fn reset_history() {
    let st = proc_state();
    st.hist = [ZERO_PROC_HIST; MAX_PROC];
    st.hist_n = 0;
    st.last_total = 0;
    st.launched = [ZERO_LAUNCH; MAX_LAUNCHED];
    st.launched_n = 0;
}

/// Remember a child launched by the Universal Application Runner.
///
/// This is a bounded registry owned by the process manager; it is not a
/// scheduler and never polls.  Entries are informational so System Center and
/// UCore consumers can attribute launched children to XENUS.
pub fn note_launch(pid: i32, program: &[u8], detached: bool) {
    if pid <= 0 || program.is_empty() {
        return;
    }
    let st = proc_state();
    if st.launched_n >= MAX_LAUNCHED as i32 {
        for i in 1..MAX_LAUNCHED {
            st.launched[i - 1] = st.launched[i];
        }
        st.launched_n = MAX_LAUNCHED as i32 - 1;
    }
    let slot = st.launched_n as usize;
    let mut entry = ZERO_LAUNCH;
    entry.pid = pid;
    entry.detached = if detached { 1 } else { 0 };
    entry.started_ms = now_ms();
    let name = &program[..cstr_len(program)];
    copy_cstr(&mut entry.program, name);
    st.launched[slot] = entry;
    st.launched_n += 1;
}

pub fn launched(out: &mut [Launch], max: i32) -> i32 {
    if max <= 0 || out.is_empty() {
        return 0;
    }
    let st = proc_state();
    let mut i = 0i32;
    while i < st.launched_n && i < max {
        out[i as usize] = st.launched[i as usize];
        i += 1;
    }
    i
}

pub fn get(pid: i32, out: &mut Proc) -> i32 {
    if pid <= 0 {
        return ERR_ARG;
    }

    // Read just the requested process instead of building (and sorting) a
    // full 256-entry snapshot on the stack.  System Center detail views call
    // this often and must not pay for the whole /proc walk.
    let stat_path = proc_path(pid, b"/stat");
    let mut stat = [0u8; 512];
    if read_line(stat_path.as_path(), &mut stat).is_none() {
        return ERR_UNAVAILABLE;
    }
    let stat_len = cstr_len(&stat);
    let parsed = match parse_proc_stat(&stat[..stat_len]) {
        Some(p) => p,
        None => return ERR_UNAVAILABLE,
    };

    let total = system::cpu_total_ticks();
    let dtotal = {
        let st = proc_state();
        if st.last_total != 0 && total > st.last_total {
            total - st.last_total
        } else {
            0
        }
    };
    let cpus = cpu_count();
    let mut load = ZERO_LOAD;
    let mem_total = if system::load(&mut load) == 0 {
        load.mem.total_kb
    } else {
        0
    };

    let mut p = ZERO_PROC;
    p.pid = pid;
    p.name = parsed.name;
    p.state = parsed.state as u8;
    p.ppid = parsed.ppid;
    p.threads = if parsed.threads > 0 { parsed.threads } else { 1 };
    p.kernel_thread = if pid == 2 || parsed.ppid == 2 { 1 } else { 0 };
    p.uid = read_uid(pid);
    let ticks = parsed.utime.wrapping_add(parsed.stime);
    p.cpu_ticks = ticks;
    if dtotal > 0 {
        let old = hist_lookup(pid);
        let dt = ticks.saturating_sub(old);
        p.cpu_percent = dt as f64 * 100.0 * cpus as f64 / dtotal as f64;
    }
    hist_store(pid, ticks);
    if parsed.rss_pages > 0 {
        p.rss_kb = parsed.rss_pages as u64 * page_kb();
    }
    if mem_total > 0 {
        p.mem_percent = p.rss_kb as f64 * 100.0 / mem_total as f64;
    }
    read_cmdline(pid, &mut p.cmdline);
    *out = p;
    OK
}

pub fn action_name(action: i32) -> &'static [u8] {
    match action {
        PROC_TERM => b"end\0",
        PROC_KILL => b"kill\0",
        PROC_STOP => b"suspend\0",
        PROC_CONT => b"resume\0",
        _ => b"?\0",
    }
}

pub fn is_critical(target: i32) -> bool {
    target <= 1 || target == pid() || target == ppid()
}

fn push_i32(buf: &mut Buf<160>, value: i32) {
    let mut tmp = [0u8; 12];
    let mut i = tmp.len();
    let mut v = value;
    if v == 0 {
        i -= 1;
        tmp[i] = b'0';
    } else {
        while v > 0 {
            i -= 1;
            tmp[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    buf.push_bytes(&tmp[i..]);
}

pub fn action(pid: i32, action: i32) -> i32 {
    if pid <= 0 {
        return ERR_ARG;
    }
    if is_critical(pid) {
        return ERR_DENIED;
    }
    let sig = match action {
        PROC_TERM => SIGTERM,
        PROC_KILL => SIGKILL,
        PROC_STOP => SIGSTOP,
        PROC_CONT => SIGCONT,
        _ => return ERR_ARG,
    };
    if let Err(errno) = kill_pid(pid, sig) {
        if errno == ESRCH {
            return ERR_UNAVAILABLE;
        }
        if errno == EPERM {
            return ERR_DENIED;
        }
        return ERR;
    }

    let mut text = Buf::<160>::new();
    text.push_bytes(&action_name(action)[..cstr_len(action_name(action))]);
    text.push_str(" pid ");
    push_i32(&mut text, pid);
    let mut msg = Buf::<192>::new();
    msg.push_str("process: ");
    msg.push_bytes(text.as_slice());
    log::write(2, msg.as_slice());
    events::emit(EV_PROCESS, b"process", text.as_slice());
    OK
}
