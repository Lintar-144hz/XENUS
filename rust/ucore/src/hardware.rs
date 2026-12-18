//! Real hardware bridge: sysfs/procfs first, platform command bridges last.

use crate::events;
use crate::state::system;
use crate::types::*;
use crate::util::*;
use std::path::Path;

const CMD_TIMEOUT: i32 = 450;
const HW_TTL_MS: u64 = 4000;

fn read_u64_file(path: &Path) -> Option<u64> {
    let mut buf = [0u8; 64];
    read_line(path, &mut buf)?;
    parse_u64(&buf[..cstr_len(&buf)]).0
}

fn wifi_sysfs(hw: &mut Hardware) -> bool {
    hw.wifi = HW_UNAVAILABLE;
    hw.wifi_iface = [0; 32];
    hw.wifi_ssid = [0; 64];

    if let Some(mut d) = DirIter::open("/sys/class/net") {
        let mut name = [0u8; 256];
        while d.next_name(&mut name) {
            let n = &name[..cstr_len(&name)];
            if starts_with(n, b"wlan") || starts_with(n, b"wlp") || starts_with(n, b"wifi") {
                copy_cstr(&mut hw.wifi_iface, n);
                let mut path = Buf::<PATH>::new();
                path.push_str("/sys/class/net/");
                path.push_bytes(n);
                path.push_str("/operstate");
                let mut state = [0u8; 32];
                read_line(path.as_path(), &mut state);
                hw.wifi_on = (&state[..cstr_len(&state)] == b"up") as i32;
                hw.wifi = HW_AVAILABLE;
                return true;
            }
        }
    }
    false
}

fn wifi_controllable() -> i32 {
    (cmdline_exists(b"termux-wifi-enable")
        || cmdline_exists(b"/system/bin/cmd")
        || cmdline_exists(b"nmcli")
        || cmdline_exists(b"rfkill")) as i32
}

fn probe_wifi(hw: &mut Hardware) {
    hw.wifi_controllable = 0;
    let found = wifi_sysfs(hw);

    if !found && cmdline_exists(b"termux-wifi-connectioninfo") {
        let mut out = [0u8; 512];
        let argv: [&[u8]; 1] = [b"termux-wifi-connectioninfo"];
        if run_capture(&argv, &mut out, CMD_TIMEOUT) == 0 {
            let text = &out[..cstr_len(&out)];
            hw.wifi = HW_AVAILABLE;
            hw.wifi_on = (contains(text, b"\"supplicant_state\":\"COMPLETED\"")
                || contains(text, b"\"state\":\"CONNECTED\"")) as i32;
            if let Some(ssid) = find(text, b"\"ssid\"") {
                let rest = &text[ssid..];
                if let Some(c) = find(rest, b":") {
                    if let Some(q) = find(&rest[c..], b"\"") {
                        let start = c + q + 1;
                        if let Some(e) = find(&rest[start..], b"\"") {
                            if e < 64 {
                                copy_cstr(&mut hw.wifi_ssid, &rest[start..start + e]);
                            }
                        }
                    }
                }
            }
        }
    }

    hw.wifi_controllable = wifi_controllable();
    if hw.wifi == HW_UNAVAILABLE && hw.wifi_controllable == 0 {
        copy_cstr(&mut hw.detail, b"Wi-Fi interface not exposed to this container");
    }
}

fn bluetooth_sysfs(hw: &mut Hardware) -> bool {
    hw.bluetooth = HW_UNAVAILABLE;
    hw.bt_name = [0; 64];

    let mut found = false;
    if let Some(mut d) = DirIter::open("/sys/class/rfkill") {
        let mut name = [0u8; 256];
        while d.next_name(&mut name) {
            let n = &name[..cstr_len(&name)];
            if n.is_empty() || n[0] == b'.' {
                continue;
            }
            let mut path = Buf::<PATH>::new();
            path.push_str("/sys/class/rfkill/");
            path.push_bytes(n);
            path.push_str("/type");
            let mut typ = [0u8; 32];
            read_line(path.as_path(), &mut typ);
            if &typ[..cstr_len(&typ)] != b"bluetooth" {
                continue;
            }
            found = true;
            let mut soft = [0u8; 8];
            let mut hard = [0u8; 8];
            path.clear();
            path.push_str("/sys/class/rfkill/");
            path.push_bytes(n);
            path.push_str("/soft");
            read_line(path.as_path(), &mut soft);
            path.clear();
            path.push_str("/sys/class/rfkill/");
            path.push_bytes(n);
            path.push_str("/hard");
            read_line(path.as_path(), &mut hard);
            hw.bluetooth_on = ((&soft[..cstr_len(&soft)] == b"0")
                && (&hard[..cstr_len(&hard)] == b"0")) as i32;
            break;
        }
    }
    if !found && is_dir("/sys/class/bluetooth") {
        found = true;
        hw.bluetooth_on = 1;
    }
    if found {
        let mut name = [0u8; 64];
        read_line(Path::new("/sys/class/bluetooth/hci0/name"), &mut name);
        copy_cstr(&mut hw.bt_name, &name[..cstr_len(&name)]);
        hw.bluetooth = HW_AVAILABLE;
    }
    found
}

fn bluetooth_controllable() -> i32 {
    (cmdline_exists(b"rfkill")
        || cmdline_exists(b"/system/bin/cmd")
        || cmdline_exists(b"bluetoothctl")) as i32
}

fn probe_bluetooth(hw: &mut Hardware) {
    hw.bluetooth_controllable = 0;
    let mut found = bluetooth_sysfs(hw);
    if !found && cmdline_exists(b"/system/bin/cmd") {
        let mut out = [0u8; 256];
        let argv: [&[u8]; 3] = [b"/system/bin/cmd", b"bluetooth_manager", b"get-state"];
        if run_capture(&argv, &mut out, CMD_TIMEOUT) == 0 {
            let text = &out[..cstr_len(&out)];
            if contains(text, b"enabled") || contains(text, b"ON") {
                hw.bluetooth_on = 1;
            }
            if contains(text, b"enabled")
                || contains(text, b"disabled")
                || contains(text, b"ON")
                || contains(text, b"OFF")
            {
                found = true;
            }
        }
    }
    if found {
        hw.bluetooth = HW_AVAILABLE;
    }
    hw.bluetooth_controllable = bluetooth_controllable();
}

fn probe_airplane(hw: &mut Hardware) {
    hw.airplane = HW_UNAVAILABLE;
    hw.airplane_on = 0;
    hw.airplane_controllable = 0;

    if !cmdline_exists(b"/system/bin/cmd") {
        return;
    }
    let mut out = [0u8; 256];
    let argv: [&[u8]; 3] = [b"/system/bin/cmd", b"connectivity", b"airplane-mode"];
    let rc = run_capture(&argv, &mut out, CMD_TIMEOUT);
    if rc == 0 {
        let text = &out[..cstr_len(&out)];
        hw.airplane = HW_AVAILABLE;
        hw.airplane_controllable = 1;
        if contains(text, b"enabled") && !contains(text, b"disabled") {
            hw.airplane_on = 1;
        } else if contains(text, b"on") && !contains(text, b"off") {
            hw.airplane_on = 1;
        }
    }
}

fn probe_volume(hw: &mut Hardware) {
    hw.volume = HW_UNAVAILABLE;
    hw.volume_controllable = 0;
    hw.volume_percent = 0;
    hw.muted = 0;

    if cmdline_exists(b"termux-volume") {
        let mut out = [0u8; 768];
        let argv: [&[u8]; 1] = [b"termux-volume"];
        if run_capture(&argv, &mut out, CMD_TIMEOUT) == 0 {
            let text = &out[..cstr_len(&out)];
            hw.volume = HW_AVAILABLE;
            hw.volume_controllable = 1;
            if let Some(p) = find(text, b"\"stream\":\"music\"") {
                let region = &text[p..];
                let v = find(region, b"\"volume\":");
                let m = find(region, b"\"max_volume\":");
                if let Some(m) = m {
                    if let (Some(v), _) = parse_u64(&region[(m + 13).min(region.len())..]) {
                        system().termux_volume_max = v as i32;
                    }
                }
                let max = system().termux_volume_max;
                let max = if max < 1 { 1 } else { max };
                if let Some(v) = v {
                    if let (Some(level), _) = parse_u64(&region[(v + 9).min(region.len())..]) {
                        hw.volume_percent = (level as i32) * 100 / max;
                    }
                }
                hw.muted = (hw.volume_percent == 0) as i32;
            }
            return;
        }
    }
    if cmdline_exists(b"pactl") {
        let mut out = [0u8; 512];
        let getvol: [&[u8]; 3] =
            [b"pactl", b"get-sink-volume", b"@DEFAULT_SINK@"];
        if run_capture(&getvol, &mut out, CMD_TIMEOUT) == 0 {
            let text = &out[..cstr_len(&out)];
            if let Some(p) = find(text, b" / ") {
                if let (Some(pct), _) = parse_u64(&text[(p + 3).min(text.len())..]) {
                    hw.volume = HW_AVAILABLE;
                    hw.volume_controllable = 1;
                    hw.volume_percent = pct as i32;
                }
            }
        }
        if hw.volume == HW_AVAILABLE {
            let getmute: [&[u8]; 3] =
                [b"pactl", b"get-sink-mute", b"@DEFAULT_SINK@"];
            if run_capture(&getmute, &mut out, CMD_TIMEOUT) == 0 {
                hw.muted = contains(&out[..cstr_len(&out)], b"Mute: yes") as i32;
            }
        }
        if hw.volume == HW_AVAILABLE {
            return;
        }
    }
    if cmdline_exists(b"amixer") {
        let mut out = [0u8; 512];
        let argv: [&[u8]; 3] = [b"amixer", b"get", b"Master"];
        if run_capture(&argv, &mut out, CMD_TIMEOUT) == 0 {
            let text = &out[..cstr_len(&out)];
            let mut pct: i32 = -1;
            if let Some(mut p) = find(text, b"[") {
                loop {
                    if let Some(end) = find(&text[p + 1..], b"]") {
                        let inner = &text[p + 1..p + 1 + end];
                        if inner.len() >= 2 && inner[inner.len() - 1] == b'%' {
                            if let (Some(v), _) = parse_u64(inner) {
                                pct = v as i32;
                                break;
                            }
                        }
                    }
                    match find(&text[p + 1..], b"[") {
                        Some(next) => p = p + 1 + next,
                        None => break,
                    }
                }
            }
            hw.volume = HW_AVAILABLE;
            hw.volume_controllable = 1;
            hw.volume_percent = if pct < 0 { 0 } else { pct };
            hw.muted = contains(text, b"[off]") as i32;
        }
    }
}

fn probe_brightness(hw: &mut Hardware) {
    hw.brightness = HW_UNAVAILABLE;
    hw.brightness_percent = 0;
    hw.brightness_writable = 0;

    let mut d = match DirIter::open("/sys/class/backlight") {
        Some(d) => d,
        None => match DirIter::open("/sys/class/leds") {
            Some(d) => d,
            None => return,
        },
    };
    let mut name = [0u8; 256];
    while d.next_name(&mut name) {
        let n = &name[..cstr_len(&name)];
        if n.is_empty() || n[0] == b'.' {
            continue;
        }
        if !starts_with(n, b"lcd-backlight")
            && !starts_with(n, b"backlight")
            && !contains(n, b"backlight")
        {
            continue;
        }
        let mut path = Buf::<PATH>::new();
        path.push_str("/sys/class/backlight/");
        path.push_bytes(n);
        path.push_str("/brightness");
        let cur = match read_u64_file(path.as_path()) {
            Some(v) => v,
            None => {
                path.clear();
                path.push_str("/sys/class/leds/");
                path.push_bytes(n);
                path.push_str("/brightness");
                match read_u64_file(path.as_path()) {
                    Some(v) => v,
                    None => continue,
                }
            }
        };
        path.clear();
        path.push_str("/sys/class/backlight/");
        path.push_bytes(n);
        path.push_str("/max_brightness");
        let mut max = match read_u64_file(path.as_path()) {
            Some(v) => v,
            None => {
                path.clear();
                path.push_str("/sys/class/leds/");
                path.push_bytes(n);
                path.push_str("/max_brightness");
                match read_u64_file(path.as_path()) {
                    Some(v) if v != 0 => v,
                    _ => 255,
                }
            }
        };
        if max == 0 {
            max = 255;
        }
        if max > 0 {
            hw.brightness = HW_AVAILABLE;
            hw.brightness_percent = (cur * 100 / max) as i32;
            path.clear();
            path.push_str("/sys/class/backlight/");
            path.push_bytes(n);
            path.push_str("/brightness");
            hw.brightness_writable = access_ok(path.as_path(), W_OK) as i32;
            break;
        }
    }
}

fn probe_battery(hw: &mut Hardware) {
    hw.battery = HW_UNAVAILABLE;
    hw.battery_percent = 0;
    hw.battery_status = [0; 24];

    let mut d = match DirIter::open("/sys/class/power_supply") {
        Some(d) => d,
        None => return,
    };
    let mut name = [0u8; 256];
    while d.next_name(&mut name) {
        let n = &name[..cstr_len(&name)];
        if n.is_empty() || n[0] == b'.' {
            continue;
        }
        let mut path = Buf::<PATH>::new();
        path.push_str("/sys/class/power_supply/");
        path.push_bytes(n);
        path.push_str("/type");
        let mut typ = [0u8; 32];
        read_line(path.as_path(), &mut typ);
        let typ = &typ[..cstr_len(&typ)];
        if typ != b"Battery" && typ != b"battery" {
            continue;
        }
        path.clear();
        path.push_str("/sys/class/power_supply/");
        path.push_bytes(n);
        path.push_str("/capacity");
        let mut cap = [0u8; 32];
        read_line(path.as_path(), &mut cap);
        let pct = match parse_i32(&cap[..cstr_len(&cap)]).0 {
            Some(v) => v,
            None => continue,
        };
        path.clear();
        path.push_str("/sys/class/power_supply/");
        path.push_bytes(n);
        path.push_str("/status");
        let mut status = [0u8; 32];
        read_line(path.as_path(), &mut status);
        hw.battery = HW_AVAILABLE;
        hw.battery_percent = if pct < 0 { 0 } else if pct > 100 { 100 } else { pct };
        copy_cstr(&mut hw.battery_status, &status[..cstr_len(&status)]);
        break;
    }
}

fn store(hw: Hardware, at: u64) {
    let sys = system();
    sys.hw = hw;
    sys.hw_at = at;
    sys.hw_valid = 1;
}

/// Refresh only facts that live in sysfs/procfs.  Command-backed probes
/// (Termux API, pactl, amixer) can block for hundreds of milliseconds, so
/// the UI event loop never runs them on the TTL refresh; they run on the
/// first probe and on explicit `refresh != 0` requests.
fn refresh_fast(hw: &mut Hardware) {
    let prev = *hw;

    if wifi_sysfs(hw) {
        hw.wifi_controllable = wifi_controllable();
    } else if cstr_len(&prev.wifi_iface) > 0 {
        /* The interface we last saw through sysfs is gone. */
        hw.wifi = HW_UNAVAILABLE;
        hw.wifi_iface = [0; 32];
        hw.wifi_ssid = [0; 64];
        hw.wifi_on = 0;
    } else {
        /* Command-backed state (Termux) stays valid until a full probe. */
        hw.wifi = prev.wifi;
        hw.wifi_iface = prev.wifi_iface;
        hw.wifi_ssid = prev.wifi_ssid;
        hw.wifi_on = prev.wifi_on;
    }

    if bluetooth_sysfs(hw) {
        hw.bluetooth_controllable = bluetooth_controllable();
    } else if cstr_len(&prev.bt_name) > 0 {
        /* The sysfs adapter disappeared. */
        hw.bluetooth = HW_UNAVAILABLE;
        hw.bt_name = [0; 64];
        hw.bluetooth_on = 0;
        hw.bluetooth_controllable = bluetooth_controllable();
    } else {
        /* Command-backed state stays valid until a full probe. */
        hw.bluetooth = prev.bluetooth;
        hw.bluetooth_on = prev.bluetooth_on;
        hw.bluetooth_controllable = prev.bluetooth_controllable;
    }

    probe_brightness(hw);
    probe_battery(hw);
}

pub fn hardware(out: &mut Hardware, refresh: i32) -> i32 {
    let now = now_ms();
    let (valid, at, cached) = {
        let sys = system();
        (sys.hw_valid, sys.hw_at, sys.hw)
    };
    if valid == 0 || refresh != 0 {
        if refresh == 0 {
            /* First snapshot: paint fast sysfs facts immediately.  The
             * command-backed fields are filled on the first explicit
             * refresh so startup and the panel never wait on Termux API
             * calls that can take longer than their 450 ms timeout. */
            let mut hw = ZERO_HARDWARE;
            refresh_fast(&mut hw);
            store(hw, now);
            *out = system().hw;
            return OK;
        }
        let mut hw = ZERO_HARDWARE;
        probe_wifi(&mut hw);
        probe_bluetooth(&mut hw);
        probe_airplane(&mut hw);
        probe_volume(&mut hw);
        probe_brightness(&mut hw);
        probe_battery(&mut hw);
        if hw.airplane == HW_UNAVAILABLE {
            copy_cstr(
                &mut hw.detail,
                b"Android airplane control is not available here",
            );
        }
        store(hw, now);
    } else if now.saturating_sub(at) > HW_TTL_MS {
        let mut hw = cached;
        refresh_fast(&mut hw);
        store(hw, now);
    }
    *out = system().hw;
    OK
}

/// Keep the cached hardware snapshot coherent after a successful setter so
/// the next read does not have to run the blocking command probes again.
fn hw_commit(f: impl FnOnce(&mut Hardware)) {
    let sys = system();
    if sys.hw_valid == 0 {
        return; /* the next read will run a full probe */
    }
    f(&mut sys.hw);
    sys.hw_at = now_ms();
}

fn set_result(rc: i32) -> i32 {
    if rc == 0 {
        OK
    } else if rc == -2 {
        ERR
    } else {
        ERR_DENIED
    }
}

pub fn wifi_set(on: i32) -> i32 {
    let mut rc = -1;
    if cmdline_exists(b"termux-wifi-enable") {
        let argv: [&[u8]; 2] =
            [b"termux-wifi-enable", if on != 0 { b"true" } else { b"false" }];
        rc = run_silent(&argv, 1200);
    }
    if rc != 0 && cmdline_exists(b"/system/bin/cmd") {
        let argv: [&[u8]; 4] = [
            b"/system/bin/cmd",
            b"wifi",
            b"set-wifi-enabled",
            if on != 0 { b"enabled" } else { b"disabled" },
        ];
        rc = run_silent(&argv, 1200);
    }
    if rc != 0 && cmdline_exists(b"nmcli") {
        let argv: [&[u8]; 4] =
            [b"nmcli", b"radio", b"wifi", if on != 0 { b"on" } else { b"off" }];
        rc = run_silent(&argv, 1200);
    }
    if rc != 0 && cmdline_exists(b"rfkill") {
        let argv: [&[u8]; 3] =
            [b"rfkill", if on != 0 { b"unblock" } else { b"block" }, b"wifi"];
        rc = run_silent(&argv, 1200);
    }
    if rc == 0 {
        hw_commit(|hw| {
            hw.wifi_on = (on != 0) as i32;
            if hw.wifi != HW_AVAILABLE {
                hw.wifi = HW_AVAILABLE;
            }
        });
        events::emit(
            EV_HARDWARE,
            b"wifi",
            if on != 0 { b"Wi-Fi enabled" } else { b"Wi-Fi disabled" },
        );
        return OK;
    }
    set_result(rc)
}

pub fn bluetooth_set(on: i32) -> i32 {
    let mut rc = -1;
    if cmdline_exists(b"/system/bin/cmd") {
        let argv: [&[u8]; 3] = [
            b"/system/bin/cmd",
            b"bluetooth_manager",
            if on != 0 { b"enable" } else { b"disable" },
        ];
        rc = run_silent(&argv, 1500);
    }
    if rc != 0 && cmdline_exists(b"rfkill") {
        let argv: [&[u8]; 3] =
            [b"rfkill", if on != 0 { b"unblock" } else { b"block" }, b"bluetooth"];
        rc = run_silent(&argv, 1200);
    }
    if rc != 0 && cmdline_exists(b"bluetoothctl") {
        let argv: [&[u8]; 3] =
            [b"bluetoothctl", b"power", if on != 0 { b"on" } else { b"off" }];
        rc = run_silent(&argv, 1500);
    }
    if rc == 0 {
        hw_commit(|hw| hw.bluetooth_on = (on != 0) as i32);
        events::emit(
            EV_HARDWARE,
            b"bluetooth",
            if on != 0 { b"Bluetooth enabled" } else { b"Bluetooth disabled" },
        );
        return OK;
    }
    set_result(rc)
}

pub fn airplane_set(on: i32) -> i32 {
    if !cmdline_exists(b"/system/bin/cmd") {
        return ERR_UNAVAILABLE;
    }
    let argv: [&[u8]; 4] = [
        b"/system/bin/cmd",
        b"connectivity",
        b"airplane-mode",
        if on != 0 { b"enable" } else { b"disable" },
    ];
    let rc = run_silent(&argv, 1200);
    if rc == 0 {
        hw_commit(|hw| hw.airplane_on = (on != 0) as i32);
        events::emit(
            EV_HARDWARE,
            b"airplane",
            if on != 0 { b"Airplane mode on" } else { b"Airplane mode off" },
        );
        return OK;
    }
    set_result(rc)
}

fn push_i32<const N: usize>(buf: &mut Buf<N>, mut value: i32) {
    let mut tmp = [0u8; 12];
    let mut i = tmp.len();
    if value < 0 {
        value = 0;
    }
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

pub fn volume_set(percent: i32) -> i32 {
    let percent = percent.clamp(0, 100);
    let mut rc = -1;

    if cmdline_exists(b"termux-volume") {
        let mut lvl = Buf::<16>::new();
        push_i32(&mut lvl, percent * system().termux_volume_max / 100);
        let argv: [&[u8]; 3] = [b"termux-volume", b"music", lvl.as_slice()];
        rc = run_silent(&argv, 1000);
    }
    if rc != 0 && cmdline_exists(b"pactl") {
        let mut arg = Buf::<32>::new();
        push_i32(&mut arg, percent);
        arg.push(b'%');
        let argv: [&[u8]; 4] =
            [b"pactl", b"set-sink-volume", b"@DEFAULT_SINK@", arg.as_slice()];
        rc = run_silent(&argv, 1000);
    }
    if rc != 0 && cmdline_exists(b"amixer") {
        let mut arg = Buf::<16>::new();
        push_i32(&mut arg, percent);
        arg.push(b'%');
        let argv: [&[u8]; 4] = [b"amixer", b"set", b"Master", arg.as_slice()];
        rc = run_silent(&argv, 1000);
    }
    if rc == 0 {
        hw_commit(|hw| {
            hw.volume = HW_AVAILABLE;
            hw.volume_controllable = 1;
            hw.volume_percent = percent;
        });
    }
    set_result(rc)
}

pub fn volume_mute(on: i32) -> i32 {
    let mut rc = -1;
    if cmdline_exists(b"pactl") {
        let argv: [&[u8]; 4] = [
            b"pactl",
            b"set-sink-mute",
            b"@DEFAULT_SINK@",
            if on != 0 { b"1" } else { b"0" },
        ];
        rc = run_silent(&argv, 1000);
    }
    if rc != 0 && cmdline_exists(b"amixer") {
        let argv: [&[u8]; 4] = [
            b"amixer",
            b"set",
            b"Master",
            if on != 0 { b"mute" } else { b"unmute" },
        ];
        rc = run_silent(&argv, 1000);
    }
    if rc != 0 && cmdline_exists(b"termux-volume") {
        let argv: [&[u8]; 3] = [
            b"termux-volume",
            b"music",
            if on != 0 { b"0" } else { b"8" },
        ];
        rc = run_silent(&argv, 1000);
    }
    if rc == 0 {
        hw_commit(|hw| hw.muted = on);
    }
    set_result(rc)
}

pub fn brightness_set(percent: i32) -> i32 {
    let percent = percent.clamp(1, 100);
    let mut d = match DirIter::open("/sys/class/backlight") {
        Some(d) => d,
        None => return ERR_UNAVAILABLE,
    };
    let mut wrote = false;
    let mut name = [0u8; 256];
    while d.next_name(&mut name) {
        let n = &name[..cstr_len(&name)];
        if n.is_empty() || n[0] == b'.' {
            continue;
        }
        let mut path = Buf::<PATH>::new();
        path.push_str("/sys/class/backlight/");
        path.push_bytes(n);
        path.push_str("/max_brightness");
        let mut max = read_u64_file(path.as_path()).unwrap_or(255);
        if max == 0 {
            max = 255;
        }
        path.clear();
        path.push_str("/sys/class/backlight/");
        path.push_bytes(n);
        path.push_str("/brightness");
        let mut value = Buf::<32>::new();
        let target = (percent as u64) * max / 100;
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut v = target;
        if v == 0 {
            at -= 1;
            digits[at] = b'0';
        } else {
            while v > 0 {
                at -= 1;
                digits[at] = b'0' + (v % 10) as u8;
                v /= 10;
            }
        }
        value.push_bytes(&digits[at..]);
        if !write_line(path.as_path(), value.as_slice()) {
            continue;
        }
        wrote = true;
        break;
    }
    if wrote {
        hw_commit(|hw| {
            hw.brightness = HW_AVAILABLE;
            hw.brightness_percent = percent;
        });
    }
    if wrote { OK } else { ERR_DENIED }
}
