//! Extra INF offers are disabled on managed PCs and never bypass Windows
//! driver ranking, signing policy or the restore-point requirement.
use super::{err, http, inventory, optimization, updates};
use crate::{
    catalog::{Device, Offer},
    drivers::{self, Family, Record},
    model::{Level, Progress, ResultSet},
    packages,
};
use ::windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            DIINSTALLDRIVER_FLAGS, DiInstallDriverW, SetupSetNonInteractiveMode,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            UpdateAgent::{IUpdateServiceManager, UpdateServiceManager},
        },
        UI::Shell::FOLDERID_ProgramFiles,
    },
    core::{BOOL, HSTRING},
};
use std::{collections::HashMap, fs::File, path::PathBuf};
use tempfile::TempDir;
use wmi::WMIConnection;

pub(super) fn allowed() -> Result<bool, String> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let system = RegKey::predef(HKEY_LOCAL_MACHINE);
    for path in [
        r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
        r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
        r"SOFTWARE\Microsoft\PolicyManager\current\device\Update",
    ] {
        match system.open_subkey(path) {
            Ok(key) => {
                for name in [
                    "UseWUServer",
                    "DisableWindowsUpdateAccess",
                    "DoNotConnectToWindowsUpdateInternetLocations",
                    "ExcludeWUDriversInQualityUpdate",
                    "SetPolicyDrivenUpdateSourceForDriverUpdates",
                    "DisableDualScan",
                ] {
                    match key.get_value::<u32, _>(name) {
                        Ok(0) => (),
                        Ok(_) => return Ok(false),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                        Err(e) => return Err(err(e)),
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(err(e)),
        }
    }
    unsafe {
        let manager: IUpdateServiceManager =
            CoCreateInstance(&UpdateServiceManager, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        let services = manager.Services().map_err(err)?;
        for i in 0..services.Count().map_err(err)? {
            if services
                .get_Item(i)
                .and_then(|s| s.IsManaged())
                .map_err(err)?
                .as_bool()
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn offers(devices: &[Device]) -> Result<Vec<Offer>, String> {
    if !allowed()? {
        return Err("Source gérée ou stratégie Windows active.".into());
    }
    let cim = WMIConnection::new().map_err(err)?;
    let os = inventory::query(
        &cim,
        "SELECT BuildNumber,ProductType FROM Win32_OperatingSystem",
    )?;
    let Some(row) = os.first() else {
        return Err("Version Windows inconnue.".into());
    };
    if row["ProductType"].as_u64() != Some(1) {
        return Ok(vec![]);
    }
    let build = inventory::field(row, "BuildNumber")
        .parse::<u32>()
        .map_err(err)?;
    let remote = if unsafe { ::windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() } {
        super::feed::authoritative().ok().map(std::sync::Arc::new)
    } else {
        super::feed::snapshot()
    };
    let local = Family::ALL.map(Family::bundled);
    let records = remote
        .as_ref()
        .map_or(local.as_slice(), |v| v.drivers.as_slice());
    Ok(drivers::from_records(
        devices,
        build,
        optimization::desktop_ac(),
        records,
    ))
}

#[derive(Default)]
pub(super) struct Cache(HashMap<String, Result<TempDir, String>>);

fn download(record: &Record, progress: &Progress) -> Result<TempDir, String> {
    // Use the protected Program Files directory rather than the interactive
    // account's TEMP. Only staged, hash-verified files will be given to SetupAPI.
    let root = tempfile::Builder::new()
        .prefix("Sentinel-Drivers-")
        .tempdir_in(super::known_folder(&FOLDERID_ProgramFiles)?)
        .map_err(err)?;
    let bundle = record.family.component().bundle;
    let source = record.source();
    let mut file = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(root.path().join("package.bin"))
        .map_err(err)?;
    let mut step = 0;
    progress(format!(
        "Téléchargement · {} · {}",
        bundle.publisher(),
        crate::model::bytes(source.bytes)
    ));
    http::get(source.host, source.path, source.bytes, &mut file, |size| {
        let next = size * 10 / source.bytes;
        if next > step {
            step = next;
            progress(format!(
                "Téléchargement · {} · {} %",
                bundle.publisher(),
                next * 10
            ));
        }
    })?;
    progress("Vérification SHA-256 et extraction des pilotes".into());
    packages::extract(bundle, &source, file, &root.path().join("drivers")).map_err(err)?;
    Ok(root)
}

fn current(progress: &Progress) -> Result<Vec<Device>, String> {
    let mut result = ResultSet::default();
    inventory::devices(&mut result, progress)?;
    if result.level() >= Level::Error {
        return Err("Inventaire incomplet.".into());
    }
    result
        .devices
        .ok_or_else(|| "Aucun périphérique vérifiable.".into())
}

impl Cache {
    pub(super) fn stage(
        &mut self,
        expected: &Offer,
        progress: &Progress,
    ) -> Result<PathBuf, String> {
        let record = expected.supplement.as_ref().ok_or("Composant manquant.")?;
        let c = record.family.component();
        let package = self.0.entry(record.sha256.clone()).or_insert_with(|| {
            let result = download(record, progress);
            if result
                .as_ref()
                .is_err_and(|e| crate::catalog::temporary_network(e))
            {
                progress(
                    "Connexion momentanément indisponible · nouvel essai du téléchargement".into(),
                );
                std::thread::sleep(std::time::Duration::from_secs(5));
                return download(record, progress);
            }
            result
        });
        let root = package.as_ref().map_err(Clone::clone)?;
        let path = root.path().join("drivers").join(c.inf);
        let hardware = &expected
            .driver
            .as_ref()
            .ok_or("Matériel non identifié.")?
            .hardware;
        packages::check_inf(&path, record, hardware)?;
        verify_inf(&path)?;
        Ok(path)
    }

    pub(super) fn install(
        &mut self,
        expected: &Offer,
        finish_reboot: &mut bool,
        progress: &Progress,
    ) -> Result<(), String> {
        let inf = self.stage(expected, progress)?;
        let devices = current(progress)?;
        if expected.active_on(&devices) {
            progress("Version cible déjà active · aucune réinstallation".into());
            return Ok(());
        }
        if !offers(&devices)?.contains(expected)
            || expected.blocked().is_some()
            || expected.older_than_installed(&devices)
        {
            return Err("Pilote ou configuration modifiés depuis la recherche.".into());
        }
        if updates::pending()? {
            return Err("Redémarrage demandé par Windows.".into());
        }
        progress(format!("Installation silencieuse · {}", expected.title));
        let mut reboot = BOOL::default();
        let path = HSTRING::from(inf.as_os_str());
        // SAFETY: this operation is serial, the verified directory lives in
        // Cache throughout installation. Zero flags = only a better match.
        // Supply NeedReboot so the operating system does not prompt/restart.
        let result = unsafe {
            let previous = SetupSetNonInteractiveMode(true);
            let result = DiInstallDriverW(None, &path, DIINSTALLDRIVER_FLAGS(0), Some(&mut reboot));
            let _ = SetupSetNonInteractiveMode(previous.as_bool());
            result
        };
        // NeedReboot is cumulative across DiInstallDriver calls. A hard
        // Windows servicing boundary is still checked between every item.
        *finish_reboot |= reboot.as_bool();
        result.map_err(err)?;
        for attempt in 0..=3 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            if expected.active_on(&current(progress)?) {
                return Ok(());
            }
            if reboot.as_bool() {
                return Err(
                    "Paquet transmis à Windows · activation à contrôler après le redémarrage."
                        .into(),
                );
            }
        }
        Err("Paquet transmis à Windows · version active non confirmée. Windows peut conserver un pilote mieux classé.".into())
    }
}

// Check the actual INF against its Windows catalog without installing it.
fn verify_inf(path: &std::path::Path) -> Result<(), String> {
    use ::windows::Win32::Devices::DeviceAndDriverInstallation::{
        SP_INF_SIGNER_INFO_V2_W, SetupVerifyInfFileW,
    };
    let mut info = SP_INF_SIGNER_INFO_V2_W {
        cbSize: size_of::<SP_INF_SIGNER_INFO_V2_W>() as u32,
        ..Default::default()
    };
    let path = HSTRING::from(path.as_os_str());
    unsafe { SetupVerifyInfFileW(&path, None, &mut info) }
        .ok()
        .map_err(|e| format!("Signature INF non confirmée par Windows : {e}"))
}

#[test]
#[ignore = "Online driver downloads and SetupAPI signature checks only. No driver installation."]
fn live_signed_drivers() {
    let index = super::feed::authoritative().unwrap();
    assert!(!index.drivers.is_empty());
    let mut seen = std::collections::HashSet::new();
    for record in &index.drivers {
        let bundle = record.family.component().bundle;
        if !seen.insert(bundle) {
            continue;
        }
        let dir = download(record, &|s| println!("{s}")).unwrap();
        for r in index
            .drivers
            .iter()
            .filter(|v| v.family.component().bundle == bundle)
        {
            let c = r.family.component();
            let id = r.models.first().cloned().unwrap_or_else(|| {
                let row = include_str!("../../assets/driver-models.txt")
                    .lines()
                    .find(|l| l.split_whitespace().next() == Some(c.key))
                    .unwrap();
                let mut fields = row.split_whitespace().skip(1);
                format!("{}{}", fields.next().unwrap(), fields.next().unwrap())
            });
            let path = dir.path().join("drivers").join(c.inf);
            packages::check_inf(&path, r, &id).unwrap();
            verify_inf(&path).unwrap_or_else(|e| panic!("{} · {e}", c.inf));
            println!("{} · {} · signature Windows OK", c.inf, r.version);
        }
        dir.close().unwrap();
    }
}
