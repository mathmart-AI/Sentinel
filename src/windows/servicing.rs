use super::{err, system_dir, updates};
use crate::model::{AdminTask, Level, Progress, ResultSet};
use ::windows::Win32::System::Threading::CREATE_NO_WINDOW;
use std::{
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

fn tail(bytes: &[u8]) -> String {
    let output = if bytes.starts_with(&[0xff, 0xfe])
        || bytes.iter().take(128).filter(|v| **v == 0).count() > 12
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
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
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

fn tool(name: &str, args: &[&str], out: &mut ResultSet) -> Result<bool, String> {
    let system = system_dir()?;
    let result = Command::new(system.join(name))
        .current_dir(&system)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(err)?;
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

pub(super) fn run(
    task: &AdminTask,
    out: &mut ResultSet,
    progress: &Progress,
) -> Result<(), String> {
    if *task == AdminTask::OptimizeDisk {
        let path = system_dir()?;
        let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
            return Err("Volume inconnu.".into());
        };
        let std::path::Prefix::Disk(letter) = prefix.kind() else {
            return Err("Volume système non local.".into());
        };
        progress("Optimisation adaptée au support par Windows".into());
        tool("defrag.exe", &[&format!("{}:", letter as char), "/O"], out)?;
        return Ok(());
    }
    let repair = *task == AdminTask::RepairSystem;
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
