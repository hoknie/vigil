use vigil_model::KnownKind;
use vigil_rules::RuleSet;

use super::{lifecycle::Lifecycle, security::Security};

pub fn rules() -> RuleSet {
    RuleSet::of(vec![
        Box::new(Lifecycle(KnownKind::VmNew)),
        Box::new(Lifecycle(KnownKind::VmRemoved)),
        Box::new(Lifecycle(KnownKind::VmStateChanged)),
        Box::new(Lifecycle(KnownKind::VmConfigurationChanged)),
        Box::new(Security(KnownKind::VmIsolationDisabled)),
        Box::new(Security(KnownKind::VmHostFilesystem)),
        Box::new(Security(KnownKind::VmConsoleExposed)),
        Box::new(Security(KnownKind::VmHostDevice)),
    ])
}
