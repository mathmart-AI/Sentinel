//! Read a bounded set of Windows events. Never persist full messages,
//! computer names, user SIDs or the application-specific event payload.
use super::err;
use crate::{
    diagnostics::{self, Channel, Record},
    model::{Level, Progress, ResultSet},
};
use ::windows::{
    Win32::{Foundation::ERROR_NO_MORE_ITEMS, System::EventLog::*},
    core::HSTRING,
};
use std::collections::BTreeMap;

struct Event(EVT_HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { EvtClose(self.0) };
    }
}

fn summary(context: &Event, event: &Event) -> Result<Record, String> {
    // EVT_VARIANTs must be aligned. Limit the system fields to 16 KiB.
    let mut buffer = vec![EVT_VARIANT::default(); 1024];
    let mut used = 0;
    let mut count = 0;
    unsafe {
        EvtRender(
            Some(context.0),
            event.0,
            EvtRenderEventValues.0,
            size_of_val(buffer.as_slice()) as u32,
            Some(buffer.as_mut_ptr().cast()),
            &mut used,
            &mut count,
        )
        .map_err(err)?;
        let name = &buffer[EvtSystemProviderName.0 as usize];
        let id = &buffer[EvtSystemEventID.0 as usize];
        let level = &buffer[EvtSystemLevel.0 as usize];
        let stamp = &buffer[EvtSystemTimeCreated.0 as usize];
        if count <= EvtSystemTimeCreated.0 as u32
            || stamp.Type != EvtVarTypeFileTime.0 as u32
            || id.Type != EvtVarTypeUInt16.0 as u32
            || name.Type != EvtVarTypeString.0 as u32
            || level.Type != EvtVarTypeByte.0 as u32
            || name.Anonymous.StringVal.is_null()
        {
            return Err("En-tête d’événement incomplet.".into());
        }
        // StringVal is owned by buffer. Copy it before releasing the buffer.
        let provider = name.Anonymous.StringVal.to_string().map_err(err)?;
        let ticks = i128::from(stamp.Anonymous.FileTimeVal) - 116_444_736_000_000_000;
        Ok(Record {
            provider: provider
                .chars()
                .filter(|ch| !ch.is_control())
                .take(80)
                .collect(),
            id: id.Anonymous.UInt16Val,
            level: level.Anonymous.ByteVal,
            when: time::OffsetDateTime::from_unix_timestamp_nanos(ticks * 100).map_err(err)?,
        })
    }
}

fn read(channel: Channel, filter: &str, limit: usize) -> Result<Vec<Record>, String> {
    let selector = format!(
        "*[System[({filter}) and TimeCreated[timediff(@SystemTime) >= 0 and timediff(@SystemTime) <= 604800000]]]"
    );
    let query = Event(
        unsafe {
            EvtQuery(
                None,
                &HSTRING::from(channel.path()),
                &HSTRING::from(selector),
                EvtQueryChannelPath.0 | EvtQueryReverseDirection.0,
            )
        }
        .map_err(err)?,
    );
    let context =
        Event(unsafe { EvtCreateRenderContext(None, EvtRenderContextSystem.0) }.map_err(err)?);
    let mut results = Vec::new();
    while results.len() < limit {
        let mut handles = [0; 1];
        let mut count = 0;
        match unsafe { EvtNext(query.0, &mut handles, 2000, 0, &mut count) } {
            Err(e) if e.code() == ERROR_NO_MORE_ITEMS.to_hresult() => break,
            Err(e) => return Err(err(e)),
            Ok(()) if count == 1 && handles[0] != 0 => (),
            _ => return Err("Énumération des événements incomplète.".into()),
        }
        let event = Event(EVT_HANDLE(handles[0]));
        results.push(summary(&context, &event)?);
    }
    Ok(results)
}

pub(super) fn storage_clearance() -> Result<(), String> {
    #[cfg(test)]
    {
        let sample = read(Channel::System, "EventID=98", 32)?;
        let ntfs = sample
            .iter()
            .filter(|row| row.provider.eq_ignore_ascii_case("Microsoft-Windows-Ntfs"))
            .map(|row| row.level)
            .collect::<Vec<_>>();
        println!("NTFS #98 · niveaux du dernier échantillon : {ntfs:?}");
    }
    let rows = read(
        Channel::System,
        diagnostics::STORAGE_FILTER,
        diagnostics::LIMIT + 1,
    )
    .map_err(|e| format!("Journal de stockage non vérifiable · {e}"))?;
    diagnostics::storage_clearance(&rows)
}

pub(super) fn audit(out: &mut ResultSet, progress: &Progress) -> Result<(), String> {
    for channel in Channel::ALL {
        progress(format!("Lecture du journal {} · 7 jours", channel.label()));
        match read(channel, channel.filter(), diagnostics::LIMIT + 1) {
            Ok(rows) => diagnostics::summarize(channel, &rows, out),
            Err(e) => out.error(format!("Journal {} non vérifiable", channel.label()), e),
        }
    }
    out.findings
        .sort_by_key(|item| std::cmp::Reverse(item.level));
    Ok(())
}

pub(super) fn recent(out: &mut ResultSet) -> Result<(), String> {
    let rows = read(Channel::System, "Level=1 or Level=2", 50)?;
    let mut grouped = BTreeMap::<(String, u16), usize>::new();
    let total = rows.len();
    let actionable = rows
        .iter()
        .filter(|e| !diagnostics::routine_dcom(&e.provider, e.id))
        .count();
    let critical = rows.iter().filter(|e| e.level == 1).count();
    for row in rows {
        *grouped.entry((row.provider, row.id)).or_default() += 1;
    }
    let mut top = grouped.into_iter().collect::<Vec<_>>();
    top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let detail = top
        .into_iter()
        .take(5)
        .map(|((name, id), n)| format!("{name} #{id} × {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let status = if total == 0 {
        Level::Ok
    } else if critical > 0 || actionable >= 20 {
        Level::Warning
    } else {
        Level::Info
    };
    let summary = crate::model::Finding::new(
        status,
        "Journal système · 7 jours",
        if total == 0 {
            "Aucune erreur ni alerte critique dans le journal consulté.".into()
        } else {
            format!(
                "{} · dont {critical} de niveau critique. {detail}",
                if total == 50 {
                    "50 derniers événements d’erreur".into()
                } else {
                    format!("Erreurs et alertes · {total}")
                }
            )
        },
    );
    out.findings.push(if total > 0 {
        summary.suggest(crate::model::FollowUp::Diagnostics)
    } else {
        summary
    });
    Ok(())
}
