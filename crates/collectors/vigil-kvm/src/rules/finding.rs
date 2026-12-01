use serde_json::json;
use vigil_model::{Change, Finding, Kind, KnownKind, Severity, State, Subject};
use vigil_rules::RuleContext;

pub fn build(change: &Change, kind: KnownKind, ctx: &mut RuleContext<'_>) -> Finding {
    let (before, after) = match change {
        Change::Added { after, .. } => (None, Some(after.clone())),
        Change::Removed { before, .. } => (Some(before.clone()), None),
        Change::Changed { before, after, .. } => (Some(before.clone()), Some(after.clone())),
    };
    let domain = after
        .as_ref()
        .or(before.as_ref())
        .expect("a change has a row");
    let uuid = domain["uuid"].as_str().unwrap_or(change.key());
    let name = domain["name"].as_str().unwrap_or(uuid);
    let severity = match kind {
        KnownKind::VmIsolationDisabled => Severity::High,
        KnownKind::VmHostFilesystem | KnownKind::VmHostDevice | KnownKind::VmConsoleExposed => {
            Severity::Medium
        }
        _ => Severity::Low,
    };
    Finding {
        event_id: (ctx.mint_event_id)(),
        finding_key: format!("vm|{}|{uuid}", kind.as_str()),
        kind: Kind::Known(kind),
        severity,
        state: State::Open,
        observed_at: ctx.now.clone(),
        first_seen_at: ctx.now.clone(),
        occurrences: 1,
        title: format!("KVM {name}: {}", kind.as_str()),
        subject: Subject {
            object: "virtual-machine".into(),
            key: json!({"uuid": uuid, "name": name}),
        },
        before,
        after,
        evidence: Vec::new(),
        redacted: Vec::new(),
        rule: Some(kind.as_str().into()),
        labels: Default::default(),
    }
}
