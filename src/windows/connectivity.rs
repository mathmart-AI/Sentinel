//! Two local IP Helper snapshots and a small set of OS version values.
//! Does not open a socket, read the licence store or change any setting.
use crate::{
    connectivity::{
        self, Kind, Link, Snapshot,
        lifecycle::{self, Edition, System},
    },
    model::{Level, ResultSet},
    monitor::Missing,
};
use ::windows::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
use std::time::{Duration, Instant};
use winreg::{RegKey, enums::*};

fn snapshot() -> Result<Snapshot, Missing> {
    super::monitor::with_interfaces(|rows| {
        let mut sample = Snapshot::default();
        for row in rows {
            if row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            if row.OperStatus != IfOperStatusUp {
                sample.inactive += 1;
                continue;
            }
            let key = row.InterfaceGuid.to_u128();
            if key == 0 || sample.active.contains_key(&key) {
                sample.unmatched += 1;
                continue;
            }
            sample.active.insert(
                key,
                Link {
                    kind: match row.Type {
                        IF_TYPE_ETHERNET_CSMACD => Kind::Ethernet,
                        IF_TYPE_IEEE80211 => Kind::Wifi,
                        _ => Kind::Other,
                    },
                    speed: [row.ReceiveLinkSpeed, row.TransmitLinkSpeed],
                    bytes: [row.InOctets, row.OutOctets],
                    errors: [row.InErrors, row.OutErrors],
                    discarded: [row.InDiscards, row.OutDiscards],
                },
            );
        }
        sample
    })
}

pub(super) fn network(out: &mut ResultSet) {
    let pair = || -> Result<_, Missing> {
        let first = snapshot()?;
        let start = Instant::now();
        std::thread::sleep(Duration::from_secs(1));
        let next = snapshot()?;
        Ok((first, next, start.elapsed()))
    };
    match pair() {
        Ok((first, next, delta)) => connectivity::compare(out, &first, &next, delta),
        Err(reason) => out.push(
            Level::Warning,
            "Réseau · lecture indisponible",
            reason.label(),
        ),
    }
}

fn system() -> Option<System> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
        )
        .ok()?;
    let client = key
        .get_value::<String, _>("InstallationType")
        .ok()?
        .eq_ignore_ascii_case("Client");
    let build = key
        .get_value::<String, _>("CurrentBuildNumber")
        .ok()?
        .parse()
        .ok()?;
    let edition = key
        .get_value::<String, _>("EditionID")
        .ok()
        .and_then(|id| Edition::from_id(&id));
    let revision = key.get_value("UBR").ok();
    Some(System {
        client,
        build,
        revision,
        edition,
    })
}

pub(super) fn support(out: &mut ResultSet) {
    lifecycle::describe(out, system(), crate::dates::local_now().date());
}

#[test]
#[ignore = "Network counters and Windows version of a real machine; no network request."]
fn live_links_and_windows() {
    use crate::model::Job;
    let network = super::execute(&Job::Network, &|_| {}).expect("liaisons");
    assert!(
        network
            .findings
            .iter()
            .any(|f| f.title == "Réseau · observation locale")
    );
    let os = system().expect("version Windows");
    assert!(os.build >= 17763);
    let status = super::execute(&Job::Lifecycle, &|_| {}).expect("support");
    assert!(
        status
            .findings
            .iter()
            .any(|f| f.title == "Windows · calendrier de support")
    );
    if !os.client {
        assert!(status.findings[0].detail.contains("hors du périmètre"));
    }
    println!(
        "Relevés locaux : {} résultat(s) réseau ; calendrier client applicable : {}",
        network.findings.len(),
        os.client
    );
}
