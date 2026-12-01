use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use vigil_kvm::{Dump, parse_domain};

use super::command::ask;

const MAXIMUM_DOMAINS: usize = 1024;

pub fn inventory(program: Option<&Path>) -> Result<Dump, String> {
    let mut dump = Dump {
        version: 1,
        collected_at: 0,
        state: if program.is_some() { "ok" } else { "absent" }.into(),
        domains: Vec::new(),
        resources: Vec::new(),
    };
    if let Some(program) = program {
        let persistent = uuids(&ask(program, &["list", "--all", "--persistent", "--uuid"])?)?;
        let listed = uuids(&ask(program, &["list", "--all", "--uuid"])?)?;
        for uuid in &listed {
            let state = ask(program, &["domstate", uuid])?.trim().to_string();
            if !matches!(
                state.as_str(),
                "running"
                    | "blocked"
                    | "paused"
                    | "in shutdown"
                    | "shut off"
                    | "crashed"
                    | "pmsuspended"
                    | "no state"
            ) {
                return Err("virsh returned an unknown domain state".into());
            }
            let xml = ask(program, &["dumpxml", uuid])?;
            let Some(mut domain) = parse_domain(&xml, &state)? else {
                continue;
            };
            if &domain.uuid != uuid {
                return Err("domain UUID changed during reading".into());
            }
            if persistent.contains(uuid) {
                let xml = ask(program, &["dumpxml", uuid, "--inactive"])?;
                let saved =
                    parse_domain(&xml, &state)?.ok_or("persistent domain is no longer KVM")?;
                if saved.uuid != domain.uuid {
                    return Err("persistent domain UUID mismatch".into());
                }
                domain.persistent_configuration = Some(saved.configuration);
            }
            dump.domains.push(domain);
        }
        dump.resources = super::resources::resources(program)?;
        if listed != uuids(&ask(program, &["list", "--all", "--uuid"])?)? {
            return Err("libvirt inventory changed during reading; retry on the next tick".into());
        }
    }
    dump.collected_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "host clock is before the epoch")?
        .as_secs();
    Ok(dump)
}

pub(super) fn uuids(text: &str) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.len() != 36
            || !line.chars().enumerate().all(|(i, c)| {
                if [8, 13, 18, 23].contains(&i) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
        {
            return Err("virsh returned an invalid UUID".into());
        }
        if found.len() >= MAXIMUM_DOMAINS {
            return Err("KVM inventory exceeds 1024 domains".into());
        }
        if !found.insert(line.to_ascii_lowercase()) {
            return Err("virsh returned a duplicate UUID".into());
        }
    }
    Ok(found)
}
