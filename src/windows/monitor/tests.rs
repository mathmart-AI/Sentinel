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
