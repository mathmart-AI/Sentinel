//! Windows Update Agent COM. The default service honours the local Windows
//! Update / managed WSUS configuration. Supplemental INFs are kept separate.
use super::err;
use crate::{
    catalog::{self, Driver, Offer},
    model::{Level, Progress, ResultSet},
};
use ::windows::{
    Win32::System::{
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UpdateAgent::*,
    },
    core::{BSTR, Interface, Result as WinResult},
};
use serde::{Deserialize, Serialize};
use wmi::WMIConnection;

pub(super) fn pending() -> Result<bool, String> {
    let system = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    for path in [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
    ] {
        match system.open_subkey(path) {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("Redémarrage non vérifiable · {e}")),
        }
    }
    unsafe {
        let info: ISystemInformation =
            CoCreateInstance(&SystemInformation, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        info.RebootRequired().map(|b| b.as_bool()).map_err(err)
    }
}

struct Catalog {
    session: IUpdateSession,
    items: Vec<IUpdate>,
    offers: Vec<Offer>,
    extended: bool,
}

fn os_upgrade(item: &IUpdate) -> WinResult<bool> {
    // WUA's Upgrades classification is language-independent.
    let categories = unsafe { item.Categories()? };
    for i in 0..unsafe { categories.Count()? } {
        let id = unsafe { categories.get_Item(i)?.CategoryID()? };
        if id
            .to_string()
            .eq_ignore_ascii_case("3689bdc8-b205-4af4-8d4a-a63924c5e9d5")
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn driver_details(item: &IUpdate) -> WinResult<Driver> {
    let d = item.cast::<IWindowsDriverUpdate>()?;
    unsafe {
        let mut additional = Vec::new();
        // Older providers may only expose the primary target. A successful
        // null collection is not an error, but real read failures are.
        match item.cast::<IWindowsDriverUpdate4>() {
            Ok(driver) => {
                let mut raw = std::ptr::null_mut();
                (driver.vtable().WindowsDriverUpdateEntries)(driver.as_raw(), &mut raw).ok()?;
                if !raw.is_null() {
                    let entries = IWindowsDriverUpdateEntryCollection::from_raw(raw);
                    for i in 0..entries.Count()? {
                        let entry = entries.get_Item(i)?;
                        additional.push(catalog::DriverTarget {
                            class: entry.DriverClass()?.to_string(),
                            hardware: entry.DriverHardwareID()?.to_string(),
                            model: entry.DriverModel().unwrap_or_default().to_string(),
                        });
                    }
                }
            }
            Err(e) if e.code() == ::windows::Win32::Foundation::E_NOINTERFACE => (),
            Err(e) => return Err(e),
        }
        additional.sort_unstable();
        additional.dedup();
        let date = d
            .DriverVerDate()
            .ok()
            .filter(|v| v.is_finite() && *v > 0. && *v < 1_000_000.)
            .and_then(|v| {
                time::macros::date!(1899 - 12 - 30).checked_add(time::Duration::days(v as i64))
            })
            .map(crate::dates::day)
            .unwrap_or_default();
        Ok(Driver {
            class: d.DriverClass()?.to_string(),
            hardware: d.DriverHardwareID()?.to_string(),
            model: d.DriverModel().unwrap_or_default().to_string(),
            vendor: d
                .DriverProvider()
                .or_else(|_| d.DriverManufacturer())
                .unwrap_or_default()
                .to_string(),
            date,
            additional,
        })
    }
}

fn bundled(item: &IUpdate) -> WinResult<Option<IUpdateCollection>> {
    let mut raw = std::ptr::null_mut();
    // The projected getter turns even a successful null interface into
    // E_POINTER. Only a successful COM call may represent a leaf. Preserve
    // real HRESULT failures so that an unreadable bundle stays blocked.
    unsafe {
        (item.vtable().BundledUpdates)(item.as_raw(), &mut raw).ok()?;
        Ok((!raw.is_null()).then(|| IUpdateCollection::from_raw(raw)))
    }
}

// A software bundle can contain a child for a device. Reject mixed bundles
// and inspect nested driver classes before making the parent selectable.
fn bundle_allowed(item: &IUpdate, parent_driver: bool, depth: u8) -> WinResult<bool> {
    if depth > 8 {
        return Ok(false);
    }
    unsafe {
        let Some(children) = bundled(item)? else {
            return Ok(true);
        };
        for i in 0..children.Count()? {
            let child = children.get_Item(i)?;
            let driver = child.Type()? == utDriver;
            if (driver && !parent_driver) || (!driver && os_upgrade(&child)?) {
                return Ok(false);
            }
            let child_offer = Offer {
                id: child.Identity()?.UpdateID()?.to_string(),
                title: child.Title()?.to_string(),
                driver: if driver {
                    Some(driver_details(&child)?)
                } else {
                    None
                },
                beta: child.IsBeta()?.as_bool(),
                ..Offer::default()
            };
            if child_offer.blocked().is_some() || !bundle_allowed(&child, parent_driver, depth + 1)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn describe(item: &IUpdate) -> WinResult<Offer> {
    unsafe {
        let identity = item.Identity()?;
        let is_driver = item.Type()? == utDriver;
        let deployment = item.DeploymentAction()?;
        let manual = deployment == daOptionalInstallation;
        let optional = if is_driver {
            item.cast::<IWindowsDriverUpdate3>()
                .and_then(|u| u.BrowseOnly())
        } else {
            item.cast::<IUpdate3>().and_then(|u| u.BrowseOnly())
        };
        let optional = manual
            || optional.map(|v| v.as_bool()).unwrap_or(true)
            || !item.AutoSelectOnWebSites().is_ok_and(|v| v.as_bool());
        let mut caution = if item.IsHidden()?.as_bool()
            || item.IsInstalled()?.as_bool()
            || (deployment != daInstallation && !manual)
        {
            Some("Paquet déjà installé, masqué ou retiré".into())
        } else if !is_driver && os_upgrade(item)? {
            Some("Changement de version · utiliser Windows Update".into())
        } else {
            match bundle_allowed(item, is_driver, 0) {
                Ok(true) => None,
                Ok(false) => Some("Paquet groupé · un composant est exclu ou incomplet".into()),
                Err(e) => Some(format!(
                    "Composants du paquet non vérifiables · 0x{:08X}",
                    e.code().0
                )),
            }
        };
        let driver = is_driver.then(|| {
            driver_details(item).unwrap_or_else(|e| {
                caution = Some(format!(
                    "Métadonnées du pilote indisponibles · 0x{:08X}",
                    e.code().0
                ));
                Driver::default()
            })
        });
        Ok(Offer {
            id: identity.UpdateID()?.to_string(),
            revision: identity.RevisionNumber()?,
            title: item.Title()?.to_string(),
            optional,
            beta: item.IsBeta()?.as_bool(),
            interactive: item
                .InstallationBehavior()?
                .CanRequestUserInput()?
                .as_bool(),
            supplement: None,
            driver,
            license: if item.EulaAccepted()?.as_bool() {
                None
            } else {
                Some(item.EulaText().unwrap_or_default().to_string())
            },
            caution,
        })
    }
}

fn new_session() -> Result<IUpdateSession, String> {
    // All interfaces are created, used and dropped in this worker's apartment.
    let session: IUpdateSession =
        unsafe { CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER) }.map_err(err)?;
    unsafe {
        session
            .SetClientApplicationID(&BSTR::from("Sentinel Maintenance"))
            .map_err(err)?;
    }
    Ok(session)
}

fn catalog() -> Result<Catalog, String> {
    match search_once() {
        Err(e) if catalog::temporary_network(&e) => {
            std::thread::sleep(std::time::Duration::from_secs(5));
            search_once().map_err(|detail| {
                if catalog::temporary_network(&detail) {
                    format!(
                        "Connexion ou résolution réseau indisponible après deux essais · {detail}"
                    )
                } else {
                    detail
                }
            })
        }
        other => other,
    }
}

fn search_once() -> Result<Catalog, String> {
    let session = new_session()?;
    let (search, extended) = unsafe {
        let searcher = session.CreateUpdateSearcher().map_err(err)?;
        searcher.SetOnline(true.into()).map_err(err)?;
        searcher
            .SetIncludePotentiallySupersededUpdates(false.into())
            .map_err(err)?;
        const BASE: &str = "IsInstalled=0 and IsHidden=0 and DeploymentAction='Installation'";
        let criteria = format!(
            "({BASE}) or (IsInstalled=0 and IsHidden=0 and DeploymentAction='OptionalInstallation')"
        );
        match searcher.Search(&BSTR::from(criteria.as_str())) {
            Ok(result) => (result, true),
            Err(e) if matches!(e.code(), WU_E_INVALID_CRITERIA | WU_E_NOT_SUPPORTED) => {
                (searcher.Search(&BSTR::from(BASE)).map_err(err)?, false)
            }
            Err(e) => return Err(err(e)),
        }
    };
    let code = unsafe { search.ResultCode() }.map_err(err)?;
    if code != orcSucceeded {
        return Err(format!(
            "Recherche incomplète (état {}). Vérifiez la connexion et Windows Update.",
            code.0
        ));
    }
    let list = unsafe { search.Updates() }.map_err(err)?;
    let mut entries = Vec::new();
    for i in 0..unsafe { list.Count() }.map_err(err)? {
        let item = unsafe { list.get_Item(i) }.map_err(err)?;
        let offer = describe(&item).unwrap_or_else(|e| Offer {
            title: unsafe { item.Title() }.unwrap_or_default().to_string(),
            driver: unsafe { item.Type() }
                .is_ok_and(|t| t == utDriver)
                .then(Driver::default),
            caution: Some(format!("Informations incomplètes · 0x{:08X}", e.code().0)),
            ..Offer::default()
        });
        entries.push((offer, item));
    }
    entries.sort_by_cached_key(|(o, _)| {
        (
            o.driver.is_none(),
            o.blocked().is_some(),
            o.optional,
            o.title.to_lowercase(),
        )
    });
    let (offers, items) = entries.into_iter().unzip();
    Ok(Catalog {
        session,
        items,
        offers,
        extended,
    })
}

/// Local history only: never copy support URLs or client IDs into a report.
pub(super) fn history(out: &mut ResultSet) -> WinResult<()> {
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let search = session.CreateUpdateSearcher()?;
        let limit = search.GetTotalHistoryCount()?.clamp(0, 50);
        if limit == 0 {
            return Ok(());
        }
        let history = search.QueryHistory(0, limit)?;
        let mut shown = 0;
        for i in 0..history.Count()? {
            let item = history.get_Item(i)?;
            if item.Operation()? != uoInstallation
                || ![orcFailed, orcAborted, orcSucceededWithErrors].contains(&item.ResultCode()?)
            {
                continue;
            }
            let title: String = item.Title()?.to_string().chars().take(200).collect();
            let date = item
                .Date()
                .ok()
                .filter(|v| v.is_finite() && *v > 0. && *v < 1_000_000.)
                .and_then(|v| {
                    time::macros::date!(1899 - 12 - 30).checked_add(time::Duration::days(v as i64))
                })
                .map(crate::dates::day)
                .unwrap_or_else(|| "Date inconnue".into());
            out.push(Level::Info, format!("Historique Windows · {title}"),
                format!("{date} · échec ou interruption · 0x{:08X}. Une tentative ultérieure a pu réussir.", item.HResult()?));
            shown += 1;
            if shown == 5 {
                break;
            }
        }
        Ok(())
    }
}

pub(super) fn search(out: &mut ResultSet) -> Result<(), String> {
    let devices = out.devices.take();
    let mut offers = match catalog() {
        Ok(items) => {
            if !items.extended {
                out.push(
                    Level::Warning,
                    "Recherche limitée",
                    "La source Windows ne prend pas en charge les offres supplémentaires.",
                );
            }
            items.offers
        }
        Err(e) => {
            out.error("Windows Update", e);
            vec![]
        }
    };
    if let Some(devices) = &devices {
        match super::drivers::offers(devices) {
            Ok(extra) => offers.extend(extra),
            Err(e) => out.push(Level::Info, "Catalogue complémentaire indisponible", e),
        }
    }
    catalog::report(
        &offers,
        devices.as_deref().unwrap_or_default(),
        super::options().optional,
        out,
    );
    out.devices = devices;
    out.offers = Some(offers);
    match pending() {
        Ok(state) => out.restart = state,
        Err(e) => out.error("État du redémarrage inconnu", e),
    }
    Ok(())
}

// Use the SystemRestore provider, so Sentinel can run even on an edition
// of Windows without the System Restore client DLL.
#[derive(Deserialize)]
struct SystemRestore;
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Checkpoint {
    description: &'static str,
    restore_point_type: u32,
    event_type: u32,
}
#[derive(Deserialize)]
struct ProviderResult {
    #[serde(rename = "ReturnValue")]
    code: u32,
}

struct RestorePoint(Option<WMIConnection>);
impl RestorePoint {
    fn signal(conn: &WMIConnection, event_type: u32) -> Result<(), String> {
        let reply: ProviderResult = conn
            .exec_class_method::<SystemRestore, _>(
                "CreateRestorePoint",
                Checkpoint {
                    description: "Sentinel - Pilotes Windows",
                    restore_point_type: 10,
                    event_type,
                },
            )
            .map_err(err)?;
        if reply.code != 0 {
            return Err(format!("Erreur système 0x{:08X}", reply.code));
        }
        Ok(())
    }
    fn begin() -> Result<(Self, u64), String> {
        let conn = WMIConnection::with_namespace_path(r"ROOT\DEFAULT").map_err(err)?;
        Self::signal(&conn, 100)?;
        let point = Self(Some(conn));
        // A successful BEGIN may precede the point becoming visible to WMI.
        // Poll, do not request additional checkpoints or change policy.
        for attempt in 0..=8 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            if let Some(id) = point.recent()? {
                return Ok((point, id));
            }
        }
        Err("Aucun point récent vérifiable dans Windows.".into())
    }

    fn recent(&self) -> Result<Option<u64>, String> {
        let rows = super::inventory::query(
            self.0.as_ref().ok_or("Point de restauration fermé.")?,
            "SELECT SequenceNumber,CreationTime FROM SystemRestore",
        )?;
        // Windows may reuse an existing point even on S_OK. Require a recent
        // point actually listed by the provider before touching a driver.
        let now = time::OffsetDateTime::now_utc();
        let id = rows
            .iter()
            .filter_map(|row| {
                let when = crate::dates::wmi(row["CreationTime"].as_str()?)?;
                let age = (now - when).whole_seconds();
                if !(-60..=86400).contains(&age) {
                    return None;
                }
                row["SequenceNumber"].as_u64().filter(|n| *n > 0)
            })
            .max();
        Ok(id)
    }
    fn end(&mut self) -> Result<(), String> {
        if let Some(conn) = self.0.take() {
            Self::signal(&conn, 101)?;
        }
        Ok(())
    }
}
impl Drop for RestorePoint {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

fn ready(session: &IUpdateSession, out: &mut ResultSet) -> Result<(), String> {
    let installer = unsafe { session.CreateUpdateInstaller() }.map_err(err)?;
    if unsafe { installer.IsBusy() }.map_err(err)?.as_bool() {
        return Err("Une installation est déjà en cours dans Windows.".into());
    }
    if pending()?
        || unsafe { installer.RebootRequiredBeforeInstallation() }
            .map_err(err)?
            .as_bool()
    {
        out.restart = true;
        return Err("Windows attend un redémarrage. Relancez la recherche ensuite.".into());
    }
    Ok(())
}

fn install_one(
    session: &IUpdateSession,
    item: &IUpdate,
    expected: &Offer,
    progress: &Progress,
    out: &mut ResultSet,
) -> Result<(), String> {
    if describe(item).map_err(err)? != *expected || expected.blocked().is_some() {
        return Err("Le paquet a changé. Relancez la recherche.".into());
    }
    // A separate collection for every update also handles exclusive packages.
    // Success requires BOTH the overall result and the result for this item.
    unsafe {
        if expected.license.is_some() {
            item.AcceptEula().map_err(err)?;
            if !item.EulaAccepted().map_err(err)?.as_bool() {
                return Err("Licence non acceptée par Windows.".into());
            }
        }
        let items: IUpdateCollection =
            CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        items.Add(item).map_err(err)?;
        if !item.IsDownloaded().map_err(err)?.as_bool() {
            progress(format!("Téléchargement · {}", expected.title));
            let downloader = session.CreateUpdateDownloader().map_err(err)?;
            downloader.SetUpdates(&items).map_err(err)?;
            let result = downloader.Download().map_err(err)?;
            let downloaded = result.GetUpdateResult(0).map_err(err)?;
            let hr = downloaded.HResult().map_err(err)?;
            if result.ResultCode().map_err(err)? != orcSucceeded
                || downloaded.ResultCode().map_err(err)? != orcSucceeded
                || hr < 0
                || !item.IsDownloaded().map_err(err)?.as_bool()
            {
                return Err(format!("Téléchargement incomplet (0x{hr:08X})."));
            }
        }
        ready(session, out)?;
        progress(format!("Installation silencieuse · {}", expected.title));
        let installer = session.CreateUpdateInstaller().map_err(err)?;
        installer.SetAllowSourcePrompts(false.into()).map_err(err)?;
        installer
            .cast::<IUpdateInstaller2>()
            .map_err(err)?
            .SetForceQuiet(true.into())
            .map_err(err)?;
        installer.SetUpdates(&items).map_err(err)?;
        let result = installer.Install().map_err(err)?;
        let installed = result.GetUpdateResult(0).map_err(err)?;
        let restart = result.RebootRequired().map_err(err)?.as_bool()
            || installed.RebootRequired().map_err(err)?.as_bool();
        out.restart |= restart;
        let hr = installed.HResult().map_err(err)?;
        let overall = result.ResultCode().map_err(err)?;
        let code = installed.ResultCode().map_err(err)?;
        if overall != orcSucceeded || code != orcSucceeded || hr < 0 {
            return Err(format!(
                "Installation silencieuse non confirmée (états {}/{}, 0x{hr:08X}).",
                overall.0, code.0
            ));
        }
        Ok(())
    }
}

pub(super) fn install(
    keys: &[String],
    automatic: bool,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    progress("Nouvelle vérification du catalogue Windows Update".into());
    let mut data = match catalog() {
        Ok(data) => data,
        Err(e) => {
            // A failed online search need not prevent a vendor-only selection.
            // All keys must still resolve from fresh, eligible offers below.
            out.push(Level::Warning, "Recherche Windows Update indisponible", e);
            Catalog {
                session: new_session()?,
                items: vec![],
                offers: vec![],
                extended: false,
            }
        }
    };
    let mut inventory = ResultSet::default();
    let inspected = super::inventory::devices(&mut inventory, progress).is_ok()
        && inventory.level() < Level::Error
        && inventory.devices.is_some();
    let devices = inventory.devices.as_deref().unwrap_or_default();
    if inspected && let Ok(extra) = super::drivers::offers(devices) {
        data.offers.extend(extra);
    }
    let remaining = catalog::remaining_keys(&data.offers, keys)?;
    if remaining.len() < keys.len() {
        out.push(
            Level::Info,
            "Catalogue actualisé",
            format!(
                "{} offre(s) disparue(s) ou modifiée(s) écartée(s). Les autres continuent.",
                keys.len() - remaining.len()
            ),
        );
    }
    if remaining.is_empty() {
        return Ok(());
    }
    let mut selected = catalog::resolve_for_devices(&data.offers, &remaining, devices)?;
    ready(&data.session, out)?;
    if automatic {
        selected.retain(|i| {
            let offer = &data.offers[*i];
            if offer.driver.is_none() || (inspected && !offer.older_than_installed(devices)) {
                return true;
            }
            out.push(
                Level::Warning,
                &offer.title,
                "Pilote différé · inventaire incomplet ou pilote installé plus récent.",
            );
            false
        });
    }
    selected.sort_by_key(|i| data.offers[*i].install_order());
    let mut cache = super::drivers::Cache::default();
    selected.retain(|i| {
        let item = &data.offers[*i];
        if item.supplement.is_some()
            && let Err(e) = cache.stage(item, progress)
        {
            out.push(
                Level::Warning,
                &item.title,
                format!("Préparation impossible · {e}"),
            );
            return false;
        }
        true
    });
    let mut point = if selected.iter().any(|i| data.offers[*i].driver.is_some()) {
        progress("Vérification du point de restauration système".into());
        match RestorePoint::begin() {
            Ok((point, id)) => {
                out.push(
                    Level::Info,
                    "Protection du système",
                    format!("Point n° {id} disponible. Windows peut réutiliser un point récent."),
                );
                Some(point)
            }
            Err(e) => {
                out.push(Level::Warning, "Pilotes différés", format!("Point de restauration non confirmé ({e}). Vérifiez la protection du système. Les autres mises à jour restent possibles."));
                selected.retain(|i| {
                    let offer = &data.offers[*i];
                    if offer.driver.is_some() {
                        out.push(
                            Level::Warning,
                            &offer.title,
                            "Non installé · aucun point de restauration vérifiable.",
                        );
                        return false;
                    }
                    true
                });
                None
            }
        }
    } else {
        None
    };
    let mut finish_reboot = false;
    for (pos, i) in selected.iter().enumerate() {
        let offer = &data.offers[*i];
        progress(format!("{}/{} · {}", pos + 1, selected.len(), offer.title));
        let result = ready(&data.session, out).and_then(|_| {
            if offer.supplement.is_some() {
                cache.install(offer, &mut finish_reboot, progress)
            } else {
                install_one(&data.session, &data.items[*i], offer, progress, out)
            }
        });
        match result {
            Ok(()) => {
                out.system_installed |= offer.driver.is_none();
                out.push(
                    Level::Ok,
                    &offer.title,
                    if offer.supplement.is_some() {
                        "Version active et signature du pilote confirmées."
                    } else {
                        "Installation confirmée par Windows Update."
                    },
                );
            }
            Err(e) => out.push(Level::Warning, &offer.title, format!("Non confirmé · {e}")),
        }
        let state = pending();
        if let Err(e) = &state {
            out.error("État du redémarrage", e);
        }
        out.restart |= matches!(state, Ok(true));
        if state.is_err() || out.restart {
            for j in &selected[pos + 1..] {
                out.push(
                    Level::Warning,
                    &data.offers[*j].title,
                    "Différée. Relancez une recherche après vérification de Windows.",
                );
            }
            break;
        }
    }
    if finish_reboot {
        out.restart = true;
        out.push(Level::Warning,"Pilotes en attente de redémarrage","Enregistrez votre travail et redémarrez pour terminer les installations. Sentinel vérifiera les offres à la prochaine ouverture.");
    }
    if let Some(point) = &mut point
        && let Err(e) = point.end()
    {
        out.error("Clôture du point de restauration", e);
    }
    Ok(())
}
