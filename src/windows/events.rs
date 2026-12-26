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
    query_recent(channel.path(), filter, limit)
}

#[cfg(not(feature = "store"))]
pub(crate) fn timeline_events() -> crate::timeline::Events {
    crate::timeline::Events::collect(time::OffsetDateTime::now_utc(), |log| {
        query_recent(log.path(), log.filter(), crate::timeline::LIMIT + 1).ok()
    })
}

#[cfg(all(test, not(feature = "store")))]
#[test]
#[ignore = "Read-only event log metadata on the Windows runner"]
fn live_timeline() {
    use crate::timeline::{LIMIT, Log};
    let b = timeline_events();
    assert!(!b.missing.contains(&Log::System));
    assert!(!b.missing.contains(&Log::Apps));
    for log in Log::ALL {
        assert!(b.records.iter().filter(|e| e.log == log).count() <= LIMIT);
    }
    println!(
        "Timeline: {} observations, {} missing sources, {} limited sources.",
        b.records.len(),
        b.missing.len(),
        b.truncated.len()
    );
}

fn query_recent(path: &str, filter: &str, limit: usize) -> Result<Vec<Record>, String> {
    let selector = format!(
        "*[System[({filter}) and TimeCreated[timediff(@SystemTime) >= 0 and timediff(@SystemTime) <= 604800000]]]"
    );
    let query = Event(
        unsafe {
            EvtQuery(
                None,
                &HSTRING::from(path),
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

/// Event 101 is a Windows-reported slowdown, not a census of all started
/// programs. Match the last measured duration by full path, never by name.
pub(super) fn startup_times(
    measures: &mut std::collections::HashMap<String, crate::startup::Metrics>,
) -> Result<(), String> {
    use ::windows::core::w;
    let paths = [
        w!("Event/EventData/Data[@Name='Path']"),
        w!("Event/EventData/Data[@Name='TotalTime']"),
    ];
    // SAFETY: event handles have RAII ownership; values are interpreted
    // only after checking their tags and while the render buffer is alive.
    unsafe {
        let query=Event(EvtQuery(None,
            w!("Microsoft-Windows-Diagnostics-Performance/Operational"),
            w!("*[System[Provider[@Name='Microsoft-Windows-Diagnostics-Performance'] and EventID=101 and TimeCreated[timediff(@SystemTime) >= 0 and timediff(@SystemTime) <= 604800000]]]"),
            EvtQueryChannelPath.0|EvtQueryReverseDirection.0).map_err(err)?);
        let context =
            Event(EvtCreateRenderContext(Some(&paths), EvtRenderContextValues.0).map_err(err)?);
        let mut buffer = vec![EVT_VARIANT::default(); 1024];
        for _ in 0..128 {
            let mut slot = [0; 1];
            let mut count = 0;
            match EvtNext(query.0, &mut slot, 1500, 0, &mut count) {
                Err(e) if e.code() == ERROR_NO_MORE_ITEMS.to_hresult() => break,
                Ok(()) if count == 1 && slot[0] != 0 => (),
                _ => return Err("Relevé de démarrage incomplet.".into()),
            }
            let event = Event(EVT_HANDLE(slot[0]));
            let mut used = 0;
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
            if count != 2
                || buffer[0].Type != EvtVarTypeString.0 as u32
                || buffer[0].Anonymous.StringVal.is_null()
                || buffer[1].Type != EvtVarTypeUInt32.0 as u32
            {
                continue;
            }
            let ms = buffer[1].Anonymous.UInt32Val;
            if ms > 0
                && let Ok(path) = buffer[0].Anonymous.StringVal.to_string()
                && let Some(key) = crate::startup::metric_key(&path)
            {
                measures.entry(key).or_default().boot_ms.get_or_insert(ms);
            }
        }
    }
    Ok(())
}
