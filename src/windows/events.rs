//! Read a bounded set of Windows System events. Never persist full messages,
//! computer names, user SIDs or the application-specific event payload.
use super::err;
use crate::model::{Level, ResultSet};
use ::windows::{
    Win32::{Foundation::ERROR_NO_MORE_ITEMS, System::EventLog::*},
    core::w,
};
use std::collections::BTreeMap;

struct Event(EVT_HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { EvtClose(self.0) };
    }
}

fn summary(context: &Event, event: &Event) -> Result<(String, u16, bool), String> {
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
        if count <= EvtSystemLevel.0 as u32
            || id.Type != EvtVarTypeUInt16.0 as u32
            || name.Type != EvtVarTypeString.0 as u32
            || level.Type != EvtVarTypeByte.0 as u32
            || name.Anonymous.StringVal.is_null()
        {
            return Err("En-tête d’événement incomplet.".into());
        }
        // StringVal is owned by buffer. Copy it before releasing the buffer.
        let provider = name.Anonymous.StringVal.to_string().map_err(err)?;
        Ok((
            provider.chars().take(80).collect(),
            id.Anonymous.UInt16Val,
            level.Anonymous.ByteVal == 1,
        ))
    }
}

pub(super) fn recent(out: &mut ResultSet) -> Result<(), String> {
    let query=Event(unsafe {EvtQuery(None,w!("System"),
        w!("*[System[(Level=1 or Level=2) and TimeCreated[timediff(@SystemTime) <= 604800000]]]"),
        EvtQueryChannelPath.0|EvtQueryReverseDirection.0)}.map_err(err)?);
    let context =
        Event(unsafe { EvtCreateRenderContext(None, EvtRenderContextSystem.0) }.map_err(err)?);
    let mut grouped = BTreeMap::<(String, u16), usize>::new();
    let mut total = 0;
    let mut critical = 0;
    while total < 50 {
        let mut handles = [0; 1];
        let mut count = 0;
        match unsafe { EvtNext(query.0, &mut handles, 2000, 0, &mut count) } {
            Err(e) if e.code() == ERROR_NO_MORE_ITEMS.to_hresult() => break,
            Err(e) => return Err(err(e)),
            Ok(()) if count == 1 && handles[0] != 0 => (),
            _ => return Err("Énumération des événements incomplète.".into()),
        }
        let event = Event(EVT_HANDLE(handles[0]));
        let (name, id, urgent) = summary(&context, &event)?;
        total += 1;
        critical += usize::from(urgent);
        *grouped.entry((name, id)).or_default() += 1;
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
    } else if critical > 0 || total >= 20 {
        Level::Warning
    } else {
        Level::Info
    };
    out.push(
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
    Ok(())
}
