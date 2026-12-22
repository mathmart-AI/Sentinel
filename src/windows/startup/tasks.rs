//! Only enumerate tasks and read trigger types and executable paths.
//! Do not request arguments, principals or the full task XML.
use super::{LIMIT, MAX_ENTRIES, Report, Source, State, expand, item};
use ::windows::{
    Win32::System::{
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        TaskScheduler::*,
        Variant::VARIANT,
    },
    core::{BSTR, Interface, Result},
};

const PARTIAL: &str = "Certaines tâches ou certains dossiers ne sont pas accessibles.";

fn read(task: IRegisteredTask, report: &mut Report) -> Result<()> {
    // All interfaces and BSTRs stay in the thread's COM apartment.
    unsafe {
        let def = task.Definition()?;
        let triggers = def.Triggers()?;
        let mut count = 0;
        triggers.Count(&mut count)?;
        let mut startup = false;
        let mut active = false;
        for i in 1..=count.min(48) {
            let t = triggers.get_Item(i)?;
            let mut kind = TASK_TRIGGER_TYPE2::default();
            t.Type(&mut kind)?;
            if matches!(kind, TASK_TRIGGER_BOOT | TASK_TRIGGER_LOGON) {
                startup = true;
                let mut enabled = Default::default();
                t.Enabled(&mut enabled)?;
                active |= enabled.as_bool();
            }
        }
        if !startup {
            return Ok(());
        }
        let state = if active && task.Enabled()?.as_bool() {
            State::Enabled
        } else {
            State::Disabled
        };
        let name = task.Path()?.to_string();
        let mut hidden = Default::default();
        def.Settings()?.Hidden(&mut hidden)?;
        let actions = def.Actions()?;
        actions.Count(&mut count)?;
        if count > 8 {
            report.partial(LIMIT);
        }
        for i in 1..=count.min(8) {
            if report.items.len() >= MAX_ENTRIES {
                report.partial(LIMIT);
                break;
            }
            let mut path = BSTR::new();
            if let Ok(exec) = actions.get_Item(i)?.cast::<IExecAction>() {
                exec.Path(&mut path)?;
            }
            let target = expand(path.to_string().trim_matches('"'));
            let mut row = item(&name, Source::Task, target, state);
            if hidden.as_bool() {
                row.detail = Some("Tâche masquée dans le planificateur");
            }
            report.items.push(row);
        }
        Ok(())
    }
}

pub(super) fn collect(report: &mut Report) -> Result<()> {
    // Empty variants connect to the local machine and current account only.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty)?;
        let mut stack = vec![service.GetFolder(&BSTR::from("\\"))?];
        let mut folders = 1;
        let mut budget = 1200;
        while let Some(folder) = stack.pop() {
            if let Ok(list) = folder.GetTasks(TASK_ENUM_HIDDEN.0) {
                for i in 1..=list.Count()? {
                    if budget == 0 || report.items.len() >= MAX_ENTRIES {
                        report.partial(LIMIT);
                        return Ok(());
                    }
                    budget -= 1;
                    if list
                        .get_Item(&VARIANT::from(i))
                        .and_then(|task| read(task, report))
                        .is_err()
                    {
                        report.partial(PARTIAL);
                    }
                }
            } else {
                report.partial(PARTIAL);
            }
            if let Ok(children) = folder.GetFolders(0) {
                for i in 1..=children.Count()? {
                    if folders >= 256 {
                        report.partial(LIMIT);
                        break;
                    }
                    folders += 1;
                    match children.get_Item(&VARIANT::from(i)) {
                        Ok(child) => stack.push(child),
                        Err(_) => report.partial(PARTIAL),
                    }
                }
            } else {
                report.partial(PARTIAL);
            }
        }
    }
    Ok(())
}
