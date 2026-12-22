use super::{err, inventory::query, system_dir, updates};
use crate::{
    disks::{self, Volume},
    model::{AdminTask, Finding, FollowUp, Level, Progress, ResultSet},
};
use ::windows::Win32::System::Threading::CREATE_NO_WINDOW;
use std::{
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
use wmi::WMIConnection;

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.iter().take(128).filter(|v| **v == 0).count() > 12
    {
        String::from_utf16_lossy(
            &bytes
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect::<Vec<_>>(),
        )
    } else if let Ok(utf8) = std::str::from_utf8(bytes) {
        utf8.into()
    } else {
        use ::windows::Win32::Globalization::*;
        let mut wide = vec![0u16; bytes.len()];
        let n = unsafe {
            MultiByteToWideChar(
                CP_OEMCP,
                MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
                bytes,
                Some(&mut wide),
            )
        };
        String::from_utf16_lossy(&wide[..n as usize])
    }
}

fn tail(bytes: &[u8]) -> String {
    let output = decode(bytes);
    let mut lines = output
        .split(['\n', '\r'])
        .rev()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('%'))
        .take(3)
        .map(|line| line.chars().take(250).collect::<String>())
        .collect::<Vec<_>>();
    lines.reverse();
    lines.join("\n")
}

fn invoke(name: &str, args: &[&str]) -> Result<std::process::Output, String> {
    let system = system_dir()?;
    Command::new(system.join(name))
        .current_dir(&system)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(err)
}

fn tool(name: &str, args: &[&str], out: &mut ResultSet) -> Result<bool, String> {
    let result = invoke(name, args)?;
    let code = result.status.code().unwrap_or(-1);
    let summary = tail(if result.stderr.is_empty() {
        &result.stdout
    } else {
        &result.stderr
    });
    if code == 3010 {
        out.restart = true;
        out.push(
            Level::Warning,
            name,
            "Windows demande un redémarrage pour terminer l’opération.",
        );
    } else if code != 0 {
        out.push(
            Level::Error,
            name,
            format!("Code Windows 0x{code:08X} · {summary}"),
        );
    } else {
        out.push(
            Level::Info,
            name,
            if summary.is_empty() {
                "Commande terminée. Consultez les journaux Windows.".into()
            } else {
                summary
            },
        );
    }
    Ok(code == 0)
}

fn system_drive() -> Result<String, String> {
    let path = system_dir()?;
    let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
        return Err("Volume inconnu.".into());
    };
    let std::path::Prefix::Disk(letter) = prefix.kind() else {
        return Err("Volume système non local.".into());
    };
    disks::drive(&format!("{}:", letter as char)).ok_or_else(|| "Volume système non valide.".into())
}

fn storage(stmt: &str) -> Result<Vec<serde_json::Value>, String> {
    let cim = WMIConnection::with_namespace_path(r"ROOT\Microsoft\Windows\Storage").map_err(err)?;
    query(&cim, stmt)
}

fn volumes(out: &mut ResultSet) -> Result<Vec<Volume>, String> {
    let cim = WMIConnection::new().map_err(err)?;
    let list = query(
        &cim,
        "SELECT DriveLetter,FileSystem,Capacity,FreeSpace,DirtyBitSet FROM Win32_Volume WHERE DriveType=3 AND DriveLetter IS NOT NULL",
    )?;
    let health = storage("SELECT DriveLetter,HealthStatus FROM MSFT_Volume").unwrap_or_else(|e| {
        out.error("État des volumes non vérifiable", e);
        vec![]
    });
    let mut items = list
        .iter()
        .filter_map(|row| Volume::from_row(row, &health))
        .collect::<Vec<_>>();
    if items.is_empty() || items.len() != list.len() {
        return Err("Impossible d’identifier tous les volumes fixes locaux avec lettre.".into());
    }
    items.sort_by(|a, b| a.letter.cmp(&b.letter));
    if items.windows(2).any(|p| p[0].letter == p[1].letter) {
        return Err("Liste des volumes ambiguë.".into());
    }
    Ok(items)
}

fn reliability(out: &mut ResultSet) {
    match storage("SELECT DeviceId,Temperature,TemperatureMax,ReadErrorsUncorrected,WriteErrorsUncorrected,PowerOnHours,Wear FROM MSFT_StorageReliabilityCounter"){
        Ok(rows) if !rows.is_empty()=>{
            for (i,row) in rows.iter().enumerate().take(32) {
                out.findings.push(disks::reliability(row,i+1));
            }
            if rows.len()>32 {out.push(Level::Warning,"Fiabilité","Seuls les 32 premiers relevés sont affichés.");}
        }
        _=>out.push(Level::Info,"Fiabilité matérielle","Compteurs non disponibles sur cette configuration. Ne présumez pas de l’état du disque."),
    }
}

fn analyze(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    progress("État des volumes et fiabilité matérielle".into());
    reliability(out);
    let items = volumes(out)?;
    for (i, v) in items.iter().enumerate() {
        out.findings.push(v.report());
        if v.safe(false).is_err() {
            continue;
        }
        let title = format!("Fragmentation · {}", v.letter);
        progress(format!("{}/{} · {title}", i + 1, items.len()));
        match invoke("defrag.exe",&[&v.letter,"/A","/V"]){
            Ok(result) if result.status.success()=>{
                let text=decode(&result.stdout);
                let message=match disks::fragmented(&text) {
                    Some(n)=>format!("Espace fragmenté total · {} %. Ce taux ne suffit pas à décider de défragmenter un SSD.",n.to_string().replace('.',",")),
                    None=>"Analyse terminée, taux non communiqué ou sortie non reconnue. Consultez Optimiser les lecteurs dans Windows.".into(),
                };
                out.push(Level::Info,title,message);
            },
            Ok(result)=>out.error(title,format!("Analyse indisponible · {}. Vérifiez le volume et les opérations déjà en cours.",result.status)),
            Err(e)=>out.error(title,e),
        }
    }
    out.push(Level::Info,"Analyse sans optimisation","Aucune défragmentation ni TRIM exécuté. L’optimisation de Sentinel cible uniquement le volume système.");
    Ok(())
}

pub(super) fn run(
    task: &AdminTask,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    let repair = match task {
        AdminTask::DiskAnalysis => return analyze(out, progress),
        AdminTask::FileSystem => {
            let drive = system_drive()?;
            progress(format!("CHKDSK · vérification de {drive} sans réparation"));
            let result = invoke("chkdsk.exe", &[&drive])?;
            let finding=match result.status.code(){
                Some(0)=>Finding::new(Level::Ok,format!("CHKDSK · {drive}"),"Aucune erreur signalée par cette vérification."),
                Some(1|2)=>Finding::new(Level::Warning,format!("CHKDSK · {drive}"),format!("Résultat à examiner · {}. Sauvegardez vos données et consultez le détail dans Windows. Aucune option de réparation demandée.",result.status)).suggest(FollowUp::Logs),
                _=>Finding::new(Level::Error,format!("CHKDSK · {drive}"),format!("Contrôle incomplet ou erreurs non réparées · {}. Vérifiez la sauvegarde et le volume.",result.status)).suggest(FollowUp::Logs),
            };
            out.findings.push(finding);
            return Ok(());
        }
        AdminTask::OptimizeDisk => {
            let drive = system_drive()?;
            if updates::pending()? {
                out.restart = true;
                return Err("Redémarrez avant d’optimiser le disque.".into());
            }
            let volume = volumes(out)?
                .into_iter()
                .find(|v| v.letter == drive)
                .ok_or("Volume système introuvable.")?;
            out.findings.push(volume.report());
            volume.safe(true)?;
            progress("Optimisation adaptée au support par Windows".into());
            tool("defrag.exe", &[&drive, "/O"], out)?;
            return Ok(());
        }
        AdminTask::RepairSystem => true,
        AdminTask::CheckSystem => false,
        _ => return Err("Opération d’entretien inconnue.".into()),
    };
    if repair && updates::pending()? {
        out.restart = true;
        return Err("Redémarrez avant la réparation.".into());
    }
    progress("1/2 · Magasin de composants Windows (DISM)".into());
    let dism = tool(
        "Dism.exe",
        &[
            "/Online",
            "/Cleanup-Image",
            if repair {
                "/RestoreHealth"
            } else {
                "/ScanHealth"
            },
            "/NoRestart",
        ],
        out,
    )?;
    if out.restart || (repair && !dism) {
        out.push(
            Level::Warning,
            "SFC différé",
            "Relancez la réparation après vérification de DISM.",
        );
    } else {
        progress("2/2 · Fichiers protégés de Windows (SFC)".into());
        tool(
            "sfc.exe",
            &[if repair { "/scannow" } else { "/verifyonly" }],
            out,
        )?;
    }
    out.push(
        Level::Info,
        "Journaux Windows",
        r"%windir%\Logs\DISM\dism.log et %windir%\Logs\CBS\CBS.log",
    );
    Ok(())
}
