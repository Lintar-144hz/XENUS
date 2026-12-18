//! System facts, resource sampling and uptime.
//!
//! Data comes exclusively from procfs/sysfs and uname(); nothing is fabricated.

use crate::state::system;
use crate::types::*;
use crate::util::*;
use std::path::Path;

pub fn version() -> &'static [u8] {
    b"1.0\0"
}

pub fn status_str(status: i32) -> &'static [u8] {
    match status {
        OK => b"ok\0",
        ERR => b"error\0",
        ERR_ARG => b"bad argument\0",
        ERR_STATE => b"invalid state\0",
        ERR_NOMEM => b"out of memory\0",
        ERR_IO => b"i/o error\0",
        ERR_UNAVAILABLE => b"unavailable\0",
        ERR_DENIED => b"permission denied\0",
        ERR_FULL => b"table full\0",
        _ => b"unknown\0",
    }
}

pub fn state() -> i32 {
    crate::state::core().state
}

pub fn started_ms() -> u64 {
    crate::state::core().started_ms
}

pub fn config_path_ptr() -> *const core::ffi::c_char {
    crate::state::core().config_path.as_ptr() as *const core::ffi::c_char
}

pub fn info_ptr() -> *const SysInfo {
    &system().info
}

fn read_os_name(info: &mut SysInfo) {
    for_each_line(Path::new("/etc/os-release"), |line| {
        if starts_with(line, b"PRETTY_NAME=") {
            let mut v = &line[12..];
            while !v.is_empty() && (v[0] == b'"' || v[0] == b' ') {
                v = &v[1..];
            }
            let mut end = v.len();
            while end > 0
                && (v[end - 1] == b'\n' || v[end - 1] == b'\r' || v[end - 1] == b'"')
            {
                end -= 1;
            }
            copy_cstr(&mut info.os, &v[..end]);
            return false;
        }
        true
    });
}

fn read_cpu_model(info: &mut SysInfo) {
    let mut fallback = [0u8; 96];
    let mut done = false;
    for_each_line(Path::new("/proc/cpuinfo"), |line| {
        let colon = match line.iter().position(|&b| b == b':') {
            Some(i) => i,
            None => return true,
        };
        let key = &line[..colon];
        let mut v = &line[colon + 1..];
        while !v.is_empty() && (v[0] == b' ' || v[0] == b'\t') {
            v = &v[1..];
        }
        let mut end = v.len();
        while end > 0 && (v[end - 1] == b'\n' || v[end - 1] == b'\r') {
            end -= 1;
        }
        let v = &v[..end];
        if starts_with(key, b"model name") || starts_with(key, b"Hardware") {
            copy_cstr(&mut info.cpu_model, v);
            done = true;
            return false;
        }
        if starts_with(key, b"Processor") && fallback[0] == 0 {
            copy_cstr(&mut fallback, v);
        }
        true
    });
    if done {
        return;
    }
    if fallback[0] != 0 {
        copy_cstr(&mut info.cpu_model, &fallback[..cstr_len(&fallback)]);
    } else {
        let arch = info.arch;
        copy_cstr(&mut info.cpu_model, &arch[..cstr_len(&arch)]);
    }
}

fn detect_platform(info: &mut SysInfo) {
    info.android = (exists(Path::new("/system/build.prop"))
        || exists(Path::new("/system/bin/app_process64"))
        || exists(Path::new("/system/bin/app_process32"))) as i32;

    let release = uname_release();
    let env_proot = env_nonempty(b"PROOT_TMP_DIR");
    let l2s = env_nonempty(b"PROOT_L2S_DIR");
    let container_proot = env_contains(b"container", b"proot");
    let rel_proot = release
        .map(|r| {
            let n = r.iter().position(|&b| b == 0).unwrap_or(r.len());
            contains(&r[..n], b"PRoot") || contains(&r[..n], b"proot")
        })
        .unwrap_or(false);
    info.proot = (rel_proot || env_proot || l2s || container_proot) as i32;

    info.termux = (env_contains(b"PREFIX", b"com.termux")
        || exists(Path::new("/data/data/com.termux/files/usr/bin"))
        || env_contains(b"PATH", b"com.termux")) as i32;
}

pub fn refresh_info() {
    {
        let info = &mut system().info;
        *info = ZERO_SYSINFO;

        if let Some((release, machine, nodename)) = uname_fields() {
            copy_cstr(&mut info.kernel, &release);
            copy_cstr(&mut info.arch, &machine);
            copy_cstr(&mut info.hostname, &nodename);
        }
        copy_cstr(&mut info.desktop, b"XENUS");
        read_os_name(info);
        if info.os[0] == 0 {
            copy_cstr(&mut info.os, b"Linux");
        }
        info.cpus = cpu_count();
        read_cpu_model(info);
    }

    refresh_load();
    let mem_kb = system().load.mem.total_kb;
    let mem_kb = if mem_kb == 0 {
        read_mem_total_fallback()
    } else {
        mem_kb
    };
    {
        let info = &mut system().info;
        info.mem_total_mb = mem_kb / 1024;
        detect_platform(info);
        info.uptime_sec = uptime() as u64;
    }
}

fn read_mem_total_fallback() -> u64 {
    let mut total = 0u64;
    for_each_line(Path::new("/proc/meminfo"), |line| {
        let mut i = 0usize;
        while i < line.len() && line[i] != b' ' && line[i] != b'\t' {
            i += 1;
        }
        if &line[..i] == b"MemTotal:" {
            let (v, _) = parse_u64(&line[i..]);
            if let Some(v) = v {
                total = v;
            }
        }
        total == 0
    });
    total
}

pub fn cpu_total_ticks() -> u64 {
    let mut values = [0u64; 8];
    let mut n = 0usize;
    let mut first = true;
    for_each_line(Path::new("/proc/stat"), |line| {
        if !starts_with(line, b"cpu ") {
            return true;
        }
        let rest = &line[4..];
        for_each_token(rest, |tok| {
            if n < 8 {
                values[n] = parse_u64(tok).0.unwrap_or(0);
                n += 1;
            }
        });
        first = false;
        false
    });
    if first || n < 4 {
        return 0;
    }
    let mut sum = 0u64;
    for v in values {
        sum = sum.wrapping_add(v);
    }
    sum
}

pub fn cpu_idle_ticks() -> u64 {
    let mut values = [0u64; 8];
    let mut n = 0usize;
    let mut seen = false;
    for_each_line(Path::new("/proc/stat"), |line| {
        if !starts_with(line, b"cpu ") {
            return true;
        }
        let rest = &line[4..];
        for_each_token(rest, |tok| {
            if n < 8 {
                values[n] = parse_u64(tok).0.unwrap_or(0);
                n += 1;
            }
        });
        seen = true;
        false
    });
    if !seen || n < 4 {
        return 0;
    }
    values[3].saturating_add(values[4])
}

fn read_meminfo(m: &mut MemInfo) {
    *m = ZERO_MEM;
    for_each_line(Path::new("/proc/meminfo"), |line| {
        let mut i = 0usize;
        while i < line.len() && line[i] != b' ' && line[i] != b'\t' {
            i += 1;
        }
        let key = &line[..i];
        let (val, _) = parse_u64(&line[i..]);
        let val = match val {
            Some(v) => v,
            None => return true,
        };
        if key == b"MemTotal:" {
            m.total_kb = val;
        } else if key == b"MemFree:" {
            m.free_kb = val;
        } else if key == b"MemAvailable:" {
            m.available_kb = val;
        } else if key == b"Buffers:" {
            m.buffers_kb = val;
        } else if key == b"Cached:" {
            m.cached_kb = val;
        } else if key == b"SwapTotal:" {
            m.swap_total_kb = val;
        } else if key == b"SwapFree:" {
            m.swap_free_kb = val;
        }
        true
    });
}

/// Current `MemAvailable` in kB, parsed allocation-free from `/proc/meminfo`.
///
/// Returns 0 when the kernel does not expose the field; callers must treat 0
/// as "unknown" and stay conservative.
pub fn mem_available_kb() -> u64 {
    let mut m = ZERO_MEM;
    read_meminfo(&mut m);
    m.available_kb
}

fn count_proc_entries() -> u64 {
    let mut n = 0u64;
    let mut dir = match DirIter::open("/proc") {
        Some(d) => d,
        None => return 0,
    };
    let mut name = [0u8; 256];
    while dir.next_name(&mut name) {
        let len = cstr_len(&name);
        if len > 0 && name[..len].iter().all(|b| b.is_ascii_digit()) {
            n += 1;
        }
    }
    n
}

pub fn refresh_load() -> i32 {
    let total = cpu_total_ticks();
    let idle = cpu_idle_ticks();

    // Scope the first borrow: parsing helpers may call back into SYSTEM.
    {
        let sys = system();
        if total > sys.prev_total && sys.have_prev != 0 {
            let dt = total - sys.prev_total;
            let di = idle.wrapping_sub(sys.prev_idle);
            let di = di.min(dt);
            sys.load.cpu_percent = if dt > 0 {
                (dt - di) as f64 * 100.0 / dt as f64
            } else {
                0.0
            };
        }
        if total > 0 {
            sys.prev_total = total;
            sys.prev_idle = idle;
            sys.have_prev = 1;
        }
        read_meminfo(&mut sys.load.mem);
        if sys.load.mem.total_kb > 0 {
            let avail = if sys.load.mem.available_kb != 0 {
                sys.load.mem.available_kb
            } else {
                sys.load.mem.free_kb
            };
            let used = sys.load.mem.total_kb.saturating_sub(avail);
            sys.load.mem_percent =
                used as f64 * 100.0 / sys.load.mem.total_kb as f64;
        }
    }

    let mut have_load = false;
    let mut l1 = 0.0f64;
    let mut l5 = 0.0f64;
    let mut l15 = 0.0f64;
    for_each_line(Path::new("/proc/loadavg"), |line| {
        let mut vals = [0.0f64; 3];
        let mut idx = 0usize;
        let mut rest = line;
        while idx < 3 {
            let mut i = 0usize;
            while i < rest.len() && (rest[i] == b' ' || rest[i] == b'\t') {
                i += 1;
            }
            rest = &rest[i..];
            let mut j = 0usize;
            while j < rest.len() && rest[j] != b' ' && rest[j] != b'\t' {
                j += 1;
            }
            match parse_f64(&rest[..j]) {
                Some(v) => vals[idx] = v,
                None => return false,
            }
            idx += 1;
            rest = &rest[j..];
        }
        l1 = vals[0];
        l5 = vals[1];
        l15 = vals[2];
        have_load = true;
        false
    });

    {
        let sys = system();
        if have_load {
            sys.load.load1 = l1;
            sys.load.load5 = l5;
            sys.load.load15 = l15;
            sys.load.processes = count_proc_entries();
        } else if sys.load.processes == 0 {
            sys.load.processes = count_proc_entries();
        }
    }

    let mut up = 0.0f64;
    for_each_line(Path::new("/proc/uptime"), |line| {
        up = parse_f64(line).unwrap_or(0.0);
        false
    });
    if up >= 0.0 {
        system().load.uptime_sec = up as u64;
    }
    let val = system().load.uptime_sec;
    system().info.uptime_sec = val;
    0
}

pub fn load(out: &mut Load) -> i32 {
    refresh_load();
    *out = system().load;
    0
}

pub fn uptime() -> i32 {
    let mut up = 0.0f64;
    for_each_line(Path::new("/proc/uptime"), |line| {
        up = parse_f64(line).unwrap_or(0.0);
        false
    });
    up as i32
}
