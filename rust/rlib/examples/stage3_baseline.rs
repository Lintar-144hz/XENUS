//! Stage 3 baseline measurements. Run under Xvfb in release mode:
//! `xvfb-run -a cargo run --release --example stage3_baseline --offline`

use std::error::Error;
use std::fs;
use std::time::Instant;

use xenus_rlib::client::{Client, CreateWindowSpec, PropertyMode, WindowConfig};
use xenus_rlib::events::{EventQueue, EventQueueConfig};

fn proc_cpu_ticks() -> Option<(u64, u64)> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let end = stat.rfind(')')?;
    let fields: Vec<&str> = stat[end + 1..].split_whitespace().collect();
    let utime = fields.get(11)?.parse().ok()?;
    let stime = fields.get(12)?.parse().ok()?;
    Some((utime, stime))
}

fn proc_status_kb(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn main() -> Result<(), Box<dyn Error>> {
    let cpu_ticks_start = proc_cpu_ticks();
    let rss_start = proc_status_kb("VmRSS:");

    let mut client = Client::connect_default()?;
    let root = client.root();

    // Window operation throughput: map/configure/unmap on one live window,
    // with a final GetGeometry round trip as the synchronization point.
    let mut spec = CreateWindowSpec::default();
    spec.width = 64;
    spec.height = 64;
    let window = client.create_window(root, &spec)?;
    let config = WindowConfig {
        x: Some(20),
        y: Some(20),
        width: Some(80),
        height: Some(60),
        ..WindowConfig::default()
    };
    const WINDOW_ITERATIONS: u64 = 2_000;
    let started = Instant::now();
    for _ in 0..WINDOW_ITERATIONS {
        client.map_window(window)?;
        client.configure_window(window, &config)?;
        client.unmap_window(window)?;
    }
    let _ = client.get_geometry(window)?;
    let window_elapsed = started.elapsed();
    let window_requests = WINDOW_ITERATIONS * 3;
    println!(
        "window_ops requests={} elapsed_ms={:.3} ops_per_sec={:.1}",
        window_requests,
        window_elapsed.as_secs_f64() * 1e3,
        window_requests as f64 / window_elapsed.as_secs_f64()
    );

    // Property round-trip throughput for a 32-byte format-8 property.
    let property = client.intern_atom(b"XENUS_STAGE3_BENCH_PROP")?;
    let property_type = client.intern_atom(b"XENUS_STAGE3_BENCH_TYPE")?;
    let payload = [0x5au8; 32];
    const PROPERTY_ITERATIONS: u64 = 1_000;
    let started = Instant::now();
    for _ in 0..PROPERTY_ITERATIONS {
        client.change_property(
            window,
            property,
            property_type,
            8,
            &payload,
            PropertyMode::Replace,
        )?;
        let value = client.get_property(window, property, property_type, 0, 8, false)?;
        if value.data != payload {
            return Err("property round trip returned different data".into());
        }
    }
    let property_elapsed = started.elapsed();
    println!(
        "property_roundtrips iterations={} elapsed_ms={:.3} roundtrips_per_sec={:.1}",
        PROPERTY_ITERATIONS,
        property_elapsed.as_secs_f64() * 1e3,
        PROPERTY_ITERATIONS as f64 / property_elapsed.as_secs_f64()
    );

    // Large property throughput (uses BIG-REQUESTS for the write and chunked
    // GetProperty for the read).
    let large: Vec<u8> = (0..300_000usize).map(|i| (i % 251) as u8).collect();
    let started = Instant::now();
    client.change_property(
        window,
        property,
        property_type,
        8,
        &large,
        PropertyMode::Replace,
    )?;
    let fetched = client.get_property_all(window, property, property_type, 400_000)?;
    let large_elapsed = started.elapsed();
    if fetched.data != large {
        return Err("large property round trip returned different data".into());
    }
    println!(
        "large_property bytes={} elapsed_ms={:.3} mb_per_sec={:.1}",
        large.len(),
        large_elapsed.as_secs_f64() * 1e3,
        large.len() as f64 / large_elapsed.as_secs_f64() / 1_000_000.0
    );

    // Synthetic event queue + dispatch throughput (local CPU path, no socket).
    const EVENT_COUNT: u64 = 50_000;
    let mut queue = EventQueue::new(EventQueueConfig {
        max_events: EVENT_COUNT as usize,
        max_bytes: (EVENT_COUNT as usize) * 32,
        coalesce_motion: false,
        coalesce_expose: false,
    })?;
    let mut raw = vec![0u8; 32];
    raw[0] = 19; // MapNotify
    raw[2..4].copy_from_slice(&7u16.to_le_bytes());
    let started = Instant::now();
    for _ in 0..EVENT_COUNT {
        queue.push_raw(raw.clone())?;
    }
    let push_elapsed = started.elapsed();
    let started = Instant::now();
    let dispatched = queue.dispatch_matching(|_| true, |_| {})?;
    let dispatch_elapsed = started.elapsed();
    if dispatched != EVENT_COUNT as usize {
        return Err("event dispatch count mismatch".into());
    }
    println!(
        "event_dispatch events={} push_ms={:.3} dispatch_ms={:.3} events_per_sec={:.1} ns_per_event={:.1}",
        EVENT_COUNT,
        push_elapsed.as_secs_f64() * 1e3,
        dispatch_elapsed.as_secs_f64() * 1e3,
        EVENT_COUNT as f64 / dispatch_elapsed.as_secs_f64(),
        dispatch_elapsed.as_nanos() as f64 / EVENT_COUNT as f64
    );

    client.destroy_window(window)?;

    let rss_end = proc_status_kb("VmRSS:");
    let rss_hwm = proc_status_kb("VmHWM:");
    let cpu_ticks_end = proc_cpu_ticks();
    let cpu_ms = match (cpu_ticks_start, cpu_ticks_end) {
        // Linux USER_HZ is 100 on the target; documented as a baseline caveat.
        (Some((u0, s0)), Some((u1, s1))) => Some(((u1 + s1).saturating_sub(u0 + s0)) as f64 * 10.0),
        _ => None,
    };
    println!(
        "process cpu_ms={:?} rss_start_kb={:?} rss_end_kb={:?} rss_peak_kb={:?}",
        cpu_ms, rss_start, rss_end, rss_hwm
    );
    Ok(())
}
