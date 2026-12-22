//! Offline index of reviewed, vendor-signed driver packages. No hardware ID
//! is sent over the network. The worker reconstructs offers from this index.
use crate::catalog::{Device, Driver, Offer};

pub const NVIDIA_LICENSE: &str = "https://www.nvidia.com/en-us/drivers/nvidia-license/";
pub const INTEL_LICENSE: &str = "https://www.intel.com/content/www/us/en/download/18231/intel-proset-wireless-software-and-wi-fi-drivers-for-it-administrators.html";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Wifi,
    Bluetooth,
    Ethernet,
    Mei,
    Display,
    Audio,
    VirtualAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bundle {
    IntelWifi,
    Bluetooth,
    Ethernet,
    Mei,
    Nvidia,
}

pub struct Source {
    pub host: &'static str,
    pub path: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

impl Bundle {
    pub fn source(self) -> Source {
        const MS: &str = "catalog.s.download.windowsupdate.com";
        match self {
            Self::IntelWifi => Source {
                host: "downloadmirror.intel.com",
                path: "/933046/WiFi-24.90.0-Driver64-Win10-Win11.zip",
                bytes: 64545271,
                sha256: "59e0310f2068530e9df5cbe0c440478c69e67b974785b12f66d256616c9cb125",
            },
            Self::Nvidia => Source {
                host: "us.download.nvidia.com",
                path: "/Windows/582.78/582.78-desktop-win10-win11-64bit-international-dch-whql.exe",
                bytes: 912739352,
                sha256: "b1e687cc29392de4338831fab23d66b4a331fb2ee0f4ca1e4901d38fd48e8dae",
            },
            Self::Bluetooth => Source {
                host: MS,
                path: "/d/msdownload/update/driver/drvs/2026/09/8e1accf9-a9d7-40a6-b52f-40bbc15558ff_57b0d89c37a6e3d7dcd41189c4d2ad573c5090b8.cab",
                bytes: 1661315,
                sha256: "818bf2eb81d3d83b19f46705ec2c57c436cd8799e846e0f78cc8ef780018f63a",
            },
            Self::Ethernet => Source {
                host: MS,
                path: "/d/msdownload/update/driver/drvs/2026/10/ed9e2c55-ef69-4fd2-b58b-3d6a285e5e33_5a1c4f057b2fb26735579312e1cb773ded31cc9f.cab",
                bytes: 286793,
                sha256: "b4d8f496796667bfedc2fe196485904b37cfa0b3242b259c13ffa1e65cfe7fcf",
            },
            Self::Mei => Source {
                host: MS,
                path: "/d/msdownload/update/driver/drvs/2026/03/ffe82eba-2531-40f6-a481-f8e98b9b884c_346cff88ac6e0f0ab04ca3052d7a9487987bae88.cab",
                bytes: 242265,
                sha256: "4b850fd3d97206a97b4bd39cce5511dde94c25376328bff86601804fcf3c1899",
            },
        }
    }

    pub fn publisher(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA",
            Self::IntelWifi => "Intel",
            _ => "Catalogue Microsoft",
        }
    }
}

pub struct Component {
    pub key: &'static str,
    pub bundle: Bundle,
    pub inf: &'static str,
    pub version: &'static str,
    pub date: &'static str,
    pub class: &'static str,
}

impl Family {
    pub const ALL: [Self; 7] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::Ethernet,
        Self::Mei,
        Self::Display,
        Self::Audio,
        Self::VirtualAudio,
    ];
    pub fn component(self) -> Component {
        let (key, bundle, inf, version, date, class) = match self {
            Self::Wifi => (
                "wifi",
                Bundle::IntelWifi,
                "Netwtw08.INF",
                "24.90.0.3",
                "25/10/2026",
                "Net",
            ),
            Self::Bluetooth => (
                "bluetooth",
                Bundle::Bluetooth,
                "ibtusb.inf",
                "24.80.0.2",
                "01/09/2026",
                "Bluetooth",
            ),
            Self::Ethernet => (
                "ethernet",
                Bundle::Ethernet,
                "e1d.inf",
                "12.19.2.69",
                "28/06/2026",
                "Net",
            ),
            Self::Mei => (
                "mei",
                Bundle::Mei,
                "heci.inf",
                "2603.9.4.0",
                "13/01/2026",
                "System",
            ),
            Self::Display => (
                "gpu",
                Bundle::Nvidia,
                "Display.Driver/nv_dispi.inf",
                "32.0.15.8278",
                "25/06/2026",
                "Display",
            ),
            Self::Audio => (
                "audio",
                Bundle::Nvidia,
                "HDAudio/nvhda.inf",
                "1.4.5.7",
                "01/12/2025",
                "MEDIA",
            ),
            Self::VirtualAudio => (
                "vad",
                Bundle::Nvidia,
                "NvVAD/nvvad.inf",
                "4.65.0.3",
                "28/02/2024",
                "MEDIA",
            ),
        };
        Component {
            key,
            bundle,
            inf,
            version,
            date,
            class,
        }
    }
}

pub fn version(raw: &str) -> Option<[u16; 4]> {
    let mut fields = raw.trim().split('.');
    let mut result = [0; 4];
    for field in &mut result {
        let v = fields.next()?;
        if !v.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *field = v.parse().ok()?;
    }
    fields.next().is_none().then_some(result)
}

fn models() -> &'static std::collections::HashMap<String, Family> {
    use std::{collections::HashMap, sync::OnceLock};
    static MAP: OnceLock<HashMap<String, Family>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        for line in include_str!("../assets/driver-models.txt")
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let mut parts = line.split_ascii_whitespace();
            let key = parts.next().unwrap();
            let family = Family::ALL
                .into_iter()
                .find(|f| f.component().key == key)
                .expect("known model family");
            let prefix = parts.next().unwrap();
            for suffix in parts {
                map.insert(format!("{prefix}{suffix}"), family);
            }
        }
        map
    })
}

pub fn match_device(device: &Device) -> Option<(Family, String)> {
    device.hardware.iter().find_map(|hw| {
        let id = hw.to_ascii_uppercase();
        let family = *models().get(&id)?;
        device
            .class
            .eq_ignore_ascii_case(family.component().class)
            .then_some((family, id))
    })
}

pub fn offers(devices: &[Device], build: u32, desktop: bool) -> Vec<Offer> {
    // These INFs can cover more than one device. Do not select one device
    // silently on behalf of several matching devices.
    let matched: Vec<_> = devices
        .iter()
        .filter_map(|d| match_device(d).map(|(f, id)| (d, f, id)))
        .collect();
    let mut result = Vec::new();
    for (device, family, hw) in &matched {
        let c = family.component();
        if build < 19041
            || (build >= 22000
                && matches!(family, Family::Ethernet | Family::Bluetooth | Family::Mei))
            || (*family == Family::Display && !desktop)
        {
            continue;
        }
        let Some(local) = version(&device.version) else {
            continue;
        };
        if local >= version(c.version).unwrap() {
            continue;
        }
        let caution = if device.problem != Some(0) || device.signed != Some(true) {
            Some("État ou signature du pilote actuel à vérifier")
        } else if matched.iter().filter(|(_, f, _)| f == family).count() != 1 {
            Some("Plusieurs appareils concernés par le même INF · installation différée")
        } else if *family == Family::Bluetooth && local[0] == 23 && (10..=50).contains(&local[1]) {
            Some("Intel demande de dissocier les appareils Bluetooth avant cette migration")
        } else {
            None
        };
        let license = match c.bundle {
            Bundle::Nvidia => Some(NVIDIA_LICENSE),
            Bundle::IntelWifi => Some(INTEL_LICENSE),
            _ => None,
        };
        result.push(Offer {
            id: format!("inf:{}:{}", c.key, device.version),
            title: format!("{} · {}", device.name, c.version),
            driver: Some(Driver {
                class: c.class.into(),
                model: device.name.clone(),
                vendor: if c.bundle == Bundle::Nvidia {
                    "NVIDIA"
                } else {
                    "Intel"
                }
                .into(),
                hardware: hw.clone(),
                date: c.date.into(),
                additional: vec![],
            }),
            optional: true,
            supplement: Some(*family),
            caution: caution.map(str::to_owned),
            license: license.map(str::to_owned),
            ..Offer::default()
        });
    }
    result
}

pub fn group(class: &str) -> &'static str {
    match class.to_ascii_lowercase().as_str() {
        "display" | "video" => "Affichage",
        "media" | "audioendpoint" | "audio" => "Audio",
        "bluetooth" => "Bluetooth",
        "net" | "netclient" | "netservice" => "Réseau",
        "system" | "computer" | "processor" => "Système",
        "camera" | "image" => "Caméras et image",
        "usb" | "hidclass" | "mouse" | "keyboard" => "USB et périphériques",
        "hdc" | "diskdrive" | "scsiadapter" => "Stockage",
        _ => "Autres périphériques",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn device(hw: &str, class: &str, v: &str) -> Device {
        Device {
            class: class.into(),
            hardware: vec![hw.into()],
            version: v.into(),
            problem: Some(0),
            signed: Some(true),
            ..Device::default()
        }
    }

    #[test]
    fn exact_hardware_and_strictly_newer_versions_only() {
        let mut pc = [
            device(r"PCI\VEN_10DE&DEV_1C03", "DISPLAY", "32.0.15.6590"),
            device(r"PCI\VEN_8086&DEV_A370&SUBSYS_00348086", "NET", "22.10.0.1"),
            device(r"PCI\VEN_8086&DEV_15BC", "NET", "12.19.2.68"),
            device(r"USB\VID_8087&PID_0AAA&REV_0002", "Bluetooth", "23.60.0.0"),
            device(r"PCI\VEN_8086&DEV_A360", "System", "2300.9.4.0"),
        ];
        let list = offers(&pc, 19045, true);
        assert_eq!(list.len(), 5);
        assert_eq!(list[0].target_version(), Some("32.0.15.8278"));
        assert!(
            list.iter()
                .all(|o| o.blocked().is_none() && o.related(&pc).count() == 1)
        );
        assert_eq!(offers(&pc, 22631, false).len(), 1);
        pc[0].version = "32.0.15.8278".into();
        pc[1].hardware = vec![r"PCI\VEN_8086&DEV_A370&SUBSYS_FFFFFFFF".into()];
        pc[2].version = "12.19.2.70".into();
        pc[3].version = "23.40.1.1".into();
        pc[4].version = "invalid".into();
        let list = offers(&pc, 19045, true);
        assert_eq!(list.len(), 1);
        assert!(list[0].blocked().unwrap().contains("dissocier"));
    }
}
