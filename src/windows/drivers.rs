//! Extra INF offers are disabled on managed PCs and never bypass Windows
//! driver ranking, signing policy or the restore-point requirement.
use super::{err, http, inventory, optimization, updates};
use crate::{
    catalog::{Device, Offer},
    drivers::{self, Bundle},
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

fn allowed() -> Result<bool, String> {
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
    Ok(drivers::offers(devices, build, optimization::desktop_ac()))
}

#[derive(Default)]
pub(super) struct Cache(HashMap<Bundle, Result<TempDir, String>>);

fn download(bundle: Bundle, progress: &Progress) -> Result<TempDir, String> {
    // Use the protected Program Files directory rather than the interactive
    // account's TEMP. Only staged, hash-verified files will be given to SetupAPI.
    let root = tempfile::Builder::new()
        .prefix("Sentinel-Drivers-")
        .tempdir_in(super::known_folder(&FOLDERID_ProgramFiles)?)
        .map_err(err)?;
    let source = bundle.source();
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
    packages::unpack(bundle, file, &root.path().join("drivers")).map_err(err)?;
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
        let c = expected
            .supplement
            .ok_or("Composant manquant.")?
            .component();
        let package = self.0.entry(c.bundle).or_insert_with(|| {
            let result = download(c.bundle, progress);
            if result
                .as_ref()
                .is_err_and(|e| crate::catalog::temporary_network(e))
            {
                progress(
                    "Connexion momentanément indisponible · nouvel essai du téléchargement".into(),
                );
                std::thread::sleep(std::time::Duration::from_secs(5));
                return download(c.bundle, progress);
            }
            result
        });
        let root = package.as_ref().map_err(Clone::clone)?;
        Ok(root.path().join("drivers").join(c.inf))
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
