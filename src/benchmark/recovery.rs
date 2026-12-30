//! A verified restore is not by itself evidence of a return to the settings of A.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ReturnState {
    Ready,
    Partial,
    Failed,
    Different,
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Return {
    pub when: Stamp,
    pub state: ReturnState,
    pub restored: [bool; 7],
    pub third: Option<Stamp>,
}

impl Journal {
    pub fn return_id(&self) -> Option<Stamp> {
        self.recovery.as_ref()?.third
    }

    pub fn awaiting_c(&self) -> bool {
        self.recovery
            .as_ref()
            .is_some_and(|r| r.state == ReturnState::Ready && r.third.is_none())
    }

    /// Checked on the interactive account both before starting WinSAT and
    /// before accepting the result. An old "Ready" alone is not sufficient.
    pub(super) fn return_matches(&self, when: Stamp, current: Option<&ProfileState>) -> bool {
        self.awaiting_c()
            && self.recovery_valid()
            && self.recovery.as_ref().is_some_and(|r| r.when < when)
            && current.is_some_and(|s| {
                s.restored && self.find(self.reference).and_then(|a| a.settings) == Some(s.key)
            })
    }

    fn verified_pair(&self) -> bool {
        let (Some(a), Some(b)) = (self.find(self.reference), self.find(self.after)) else {
            return false;
        };
        let Some(change) = self.changes.iter().rev().find(|c| c.when < b.report.when) else {
            return false;
        };
        change.when > a.report.when
            && change.profile != Profile::Restore
            && b.profile == Some(change.profile)
            && b.settings == Some(change.settings)
            && a.settings.is_some()
            && a.settings != b.settings
    }

    pub(super) fn recovery_valid(&self) -> bool {
        let Some(r) = &self.recovery else { return true };
        if !r.when.valid()
            || !self.after.is_some_and(|b| b < r.when)
            || self.changes.last().is_some_and(|c| c.when > r.when)
        {
            return false;
        }
        if r.state != ReturnState::Ready {
            return r.third.is_none();
        }
        let Some(a) = self.find(self.reference) else {
            return false;
        };
        if !self.verified_pair()
            || !self.changes.last().is_some_and(|c| {
                c.when == r.when
                    && c.profile == Profile::Restore
                    && Some(c.settings) == a.settings
                    && c.changed == r.restored
            })
        {
            return false;
        }
        if let Some(id) = r.third {
            return id > r.when
                && self.find(Some(id)).is_some_and(|c| {
                    c.profile == Some(Profile::Restore) && c.settings == a.settings
                });
        }
        self.runs
            .last()
            .is_some_and(|b| Some(b.report.when) == self.after)
    }

    pub(super) fn restoration(
        &mut self,
        when: Stamp,
        plan: &Plan,
        observed: Option<&Environment>,
        success: bool,
    ) -> bool {
        if plan.temporary
            || plan.profile != Profile::Restore
            || self.after.is_none()
            || !self
                .runs
                .last()
                .is_some_and(|b| Some(b.report.when) == self.after && b.report.when < when)
            || self.changes.last().is_some_and(|c| c.when >= when)
            || self.recovery.as_ref().is_some_and(|r| r.when >= when)
        {
            return false;
        }
        let pair = self.verified_pair()
            && self
                .changes
                .last()
                .is_some_and(|c| Some(c.when) < self.after)
            && self
                .find(self.after)
                .is_some_and(|b| b.settings == Some(settings_key(&plan.env.current)));
        let actual = observed.filter(|v| v.machine == plan.env.machine);
        let restored = std::array::from_fn(|i| {
            !plan.env.current.same_value(i, &plan.target)
                && actual.is_some_and(|e| e.current.same_value(i, &plan.target))
        });
        let done = success
            && plan.env.plan(Profile::Restore).as_ref().ok() == Some(plan)
            && self.changed(when, plan, actual);
        let state = if !done {
            if restored.contains(&true) {
                ReturnState::Partial
            } else {
                ReturnState::Failed
            }
        } else if !pair {
            ReturnState::Unknown
        } else if self.find(self.reference).and_then(|a| a.settings)
            == Some(settings_key(&plan.target))
        {
            ReturnState::Ready
        } else {
            ReturnState::Different
        };
        self.recovery = Some(Return {
            when,
            state,
            restored,
            third: None,
        });
        true
    }
}
