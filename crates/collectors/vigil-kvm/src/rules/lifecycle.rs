use vigil_model::{Change, Finding, KnownKind};
use vigil_rules::{Rule, RuleContext};

use super::finding::build;

pub struct Lifecycle(pub KnownKind);

impl Rule for Lifecycle {
    fn name(&self) -> &'static str {
        self.0.as_str()
    }
    fn apply(&self, change: &Change, ctx: &mut RuleContext<'_>) -> Option<Finding> {
        if !change.key().starts_with("vm|") {
            return None;
        }
        let kind = match change {
            Change::Added { .. } => KnownKind::VmNew,
            Change::Removed { .. } => KnownKind::VmRemoved,
            Change::Changed { before, after, .. } if self.0 == KnownKind::VmStateChanged => {
                if before["state"] == after["state"] {
                    return None;
                }
                KnownKind::VmStateChanged
            }
            Change::Changed { before, after, .. } => {
                if before["configuration"] == after["configuration"]
                    && before["persistent_configuration"] == after["persistent_configuration"]
                    && before["name"] == after["name"]
                {
                    return None;
                }
                KnownKind::VmConfigurationChanged
            }
        };
        (kind == self.0).then(|| build(change, kind, ctx))
    }
}
