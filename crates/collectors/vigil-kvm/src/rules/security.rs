use serde_json::Value;
use vigil_model::{Change, Finding, KnownKind};
use vigil_rules::{Rule, RuleContext};

use super::finding::build;

pub struct Security(pub KnownKind);

impl Security {
    fn present(&self, row: &Value) -> bool {
        [&row["configuration"], &row["persistent_configuration"]]
            .into_iter()
            .any(|config| match self.0 {
                KnownKind::VmIsolationDisabled => config["isolation_disabled"] == true,
                KnownKind::VmHostFilesystem => config["filesystems"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty()),
                KnownKind::VmHostDevice => config["host_devices"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty()),
                KnownKind::VmConsoleExposed => config["consoles"]
                    .as_array()
                    .is_some_and(|values| values.iter().any(|console| console["exposed"] == true)),
                _ => false,
            })
    }
}

impl Rule for Security {
    fn name(&self) -> &'static str {
        self.0.as_str()
    }
    fn judges_the_baseline(&self) -> bool {
        true
    }
    fn apply(&self, change: &Change, ctx: &mut RuleContext<'_>) -> Option<Finding> {
        if !change.key().starts_with("vm|") {
            return None;
        }
        let after = match change {
            Change::Added { after, .. } => after,
            Change::Changed { before, after, .. } => {
                if self.present(before) {
                    return None;
                }
                after
            }
            Change::Removed { .. } => return None,
        };
        self.present(after).then(|| build(change, self.0, ctx))
    }
}
