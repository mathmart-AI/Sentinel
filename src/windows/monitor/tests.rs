use super::*;

#[test]
#[ignore = "Reads live Windows counters only. No actions, telemetry or device names in output."]
fn live_monitor() {
    let mut sampler = Sampler::default();
    let mut cpu = false;
    let mut network = false;
    let mut disk = false;
    let mut gpu = false;
    for n in 0..4 {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let frame = sampler.sample();
        let mut memory = false;
        for row in &frame.readings {
            for &(metric, value) in &row.values {
                if n == 0
                    && matches!(
                        metric,
                        Metric::Cpu
                            | Metric::Read
                            | Metric::Write
                            | Metric::Receive
                            | Metric::Send
                            | Metric::Engine
                    )
                {
                    assert!(value.is_err(), "Unexpected first speed for {metric:?}");
                }
                let Ok(v) = value else {
                    continue;
                };
                assert!(v.is_finite() && v >= 0.);
                match metric {
                    Metric::Cpu => {
                        assert!(v <= 100.);
                        cpu = true;
                    }
                    Metric::Memory => {
                        assert!(v <= row.capacity.unwrap() as f64);
                        memory = true;
                    }
                    Metric::Read | Metric::Write => disk = true,
                    Metric::Receive | Metric::Send => network = true,
                    Metric::Engine => {
                        assert!(v <= 100.);
                        gpu = true;
                    }
                    Metric::Charge => assert!(v <= 100.),
                    _ => {}
                }
            }
        }
        assert!(memory);
        println!(
            "Frame {n}: {} sources; unavailable: {:?}",
            frame.readings.len(),
            frame.unavailable
        );
    }
    let report = sensors();
    assert!(!report.findings.is_empty());
    println!("Valid samples: CPU={cpu} RAM=true disk={disk} network={network} GPU={gpu}");
    // GitHub runners have a network interface, a physical disk counter and
    // fewer than 64 logical CPUs. They need not expose a GPU or a battery.
    assert!(cpu && network && disk);
    #[cfg(not(feature = "store"))]
    activity::live_counters();
    monitor::native_lifecycle();
}

#[test]
fn providers_report_permissions_without_localized_error_matching() {
    assert_eq!(
        provider_error("HRESULT Call failed with: 0x80041003"),
        Missing::Denied
    );
    assert_eq!(provider_error("0x80070005"), Missing::Denied);
    assert_eq!(provider_error("0x8004100e"), Missing::Unsupported);
    assert_eq!(provider_error("other"), Missing::Interrupted);
}

#[derive(Debug)]
struct Footprint {
    cpu_ticks: u64,
    working_set: usize,
    handles: u32,
}

fn footprint() -> Footprint {
    use ::windows::Win32::{
        Foundation::FILETIME,
        System::{ProcessStatus::*, Threading::*},
    };
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let mut handles = 0;
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    // SAFETY: pseudo-handle for this test process only; buffers are sized as
    // requested by Windows and no handle is transferred to the caller.
    unsafe {
        let process = GetCurrentProcess();
        GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user).unwrap();
        GetProcessHandleCount(process, &mut handles).unwrap();
        GetProcessMemoryInfo(process, &mut memory, size).unwrap();
    }
    let ticks = |v: FILETIME| (v.dwHighDateTime as u64) << 32 | v.dwLowDateTime as u64;
    Footprint {
        cpu_ticks: ticks(kernel) + ticks(user),
        working_set: memory.WorkingSetSize,
        handles,
    }
}

// A short baseline on a disposable VM, not a threshold for end-user hardware.
// The 1h option is intended for a dedicated client; this measures the sampler
// and in-memory aggregation without a window or the separate WMI process.
#[test]
#[ignore = "Read-only sampler overhead; 65 s by default, 1 h with SENTINEL_MONITOR_HOUR=1."]
fn live_overhead() {
    let count = if std::env::var("SENTINEL_MONITOR_HOUR").as_deref() == Ok("1") {
        3600
    } else {
        65
    };
    let mut sampler = Sampler::default();
    let mut panel = monitor::Panel::default();
    let mut costs = Vec::new();
    let start = Instant::now();
    let before = footprint();
    let mut slow = None;
    for second in 0..count {
        let tick = Instant::now();
        if second % 60 == 0 {
            slow = Some(std::thread::spawn(sensors));
        }
        let frame = sampler.sample();
        panel.record(&frame);
        costs.push(tick.elapsed().as_micros());
        let next = start + Duration::from_secs(second + 1);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        if second == 4 || second == 59 {
            let state = footprint();
            println!(
                "t={}s: working set {} B, {} handles",
                second + 1,
                state.working_set,
                state.handles
            );
        }
        if slow.as_ref().is_some_and(|job| job.is_finished()) {
            assert!(!slow.take().unwrap().join().unwrap().findings.is_empty());
        } else if second % 60 == 59 {
            assert!(slow.is_none(), "Storage sensor timed out");
        }
    }
    if let Some(job) = slow {
        assert!(!job.join().unwrap().findings.is_empty());
    }
    let after = footprint();
    let secs = start.elapsed().as_secs_f64();
    let percent = (after.cpu_ticks - before.cpu_ticks) as f64 / 100_000. / secs;
    costs.sort_unstable();
    println!(
        "{count} samples over {secs:.1} s: CPU {percent:.3}% of one core; sampler median {} us, p95 {} us; working set {} B, {} handles",
        costs[costs.len() / 2],
        costs[costs.len() * 95 / 100],
        after.working_set,
        after.handles
    );
    assert!(panel.charts.contains_key(&Device::Cpu));
}
