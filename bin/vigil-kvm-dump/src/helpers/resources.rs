use std::collections::BTreeSet;
use std::path::Path;

use vigil_kvm::{Resource, parse_network, parse_pool, parse_volume};

use super::command::ask;
use super::inventory::uuids;

const MAXIMUM_RESOURCES: usize = 4096;

pub fn resources(program: &Path) -> Result<Vec<Resource>, String> {
    let mut found = Vec::new();
    let networks = uuids(&ask(program, &["net-list", "--all", "--uuid"])?)?;
    for uuid in &networks {
        let info = ask(program, &["net-info", uuid])?;
        let mut network = parse_network(&ask(program, &["net-dumpxml", uuid])?)?;
        if network.properties["uuid"] != uuid.as_str() {
            return Err("network UUID mismatch".into());
        }
        let persistent = yes(&info, "Persistent")?;
        network.properties["state"] = if yes(&info, "Active")? {
            "active"
        } else {
            "inactive"
        }
        .into();
        network.properties["autostart"] = yes(&info, "Autostart")?.into();
        network.properties["persistent"] = persistent.into();
        if persistent {
            let saved = parse_network(&ask(program, &["net-dumpxml", uuid, "--inactive"])?)?;
            if saved.properties["uuid"] != uuid.as_str() {
                return Err("saved network UUID mismatch".into());
            }
            network.properties["persistent_configuration"] = saved.properties;
        }
        found.push(network);
    }
    let pools = uuids(&ask(program, &["pool-list", "--all", "--uuid"])?)?;
    for uuid in &pools {
        let info = ask(program, &["pool-info", uuid])?;
        let state = field(&info, "State")?;
        let active = matches!(state, "running" | "degraded");
        let mut pool = parse_pool(&ask(program, &["pool-dumpxml", uuid])?)?;
        if pool.properties["uuid"] != uuid.as_str() {
            return Err("storage pool UUID mismatch".into());
        }
        pool.properties["state"] = state.into();
        pool.properties["volumes_readable"] = active.into();
        if active {
            let volumes = volume_names(&ask(program, &["vol-list", "--pool", uuid])?)?;
            for name in &volumes {
                if found.len() >= MAXIMUM_RESOURCES {
                    return Err("libvirt resources exceed their budget".into());
                }
                let mut volume = parse_volume(
                    &ask(program, &["vol-dumpxml", "--pool", uuid, "--vol", name])?,
                    uuid,
                )?;
                if volume.properties["name"] != name.as_str() {
                    return Err("storage volume name mismatch".into());
                }
                volume.properties["pool_name"] = pool.properties["name"].clone();
                volume.properties["state"] = "available".into();
                found.push(volume);
            }
            if volumes != volume_names(&ask(program, &["vol-list", "--pool", uuid])?)? {
                return Err("storage volumes changed during reading".into());
            }
        }
        found.push(pool);
    }
    if networks != uuids(&ask(program, &["net-list", "--all", "--uuid"])?)?
        || pools != uuids(&ask(program, &["pool-list", "--all", "--uuid"])?)?
    {
        return Err("libvirt resources changed during reading".into());
    }
    if found.len() > MAXIMUM_RESOURCES {
        return Err("libvirt resources exceed their budget".into());
    }
    Ok(found)
}

fn field<'a>(info: &'a str, name: &str) -> Result<&'a str, String> {
    info.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim())
        .ok_or_else(|| format!("libvirt info has no {name}"))
}

fn yes(info: &str, name: &str) -> Result<bool, String> {
    match field(info, name)? {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(format!("invalid libvirt {name}")),
    }
}

pub(super) fn volume_names(table: &str) -> Result<BTreeSet<String>, String> {
    let mut lines = table.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next().ok_or("volume table has no header")?;
    let path_column = header
        .find("Path")
        .ok_or("volume table has no path column")?;
    if header[..path_column].trim() != "Name" || path_column == 0 {
        return Err("invalid volume table header".into());
    }
    if !lines
        .next()
        .is_some_and(|line| line.trim().chars().all(|c| c == '-'))
    {
        return Err("volume table has no separator".into());
    }
    let mut names = BTreeSet::new();
    for line in lines {
        let name = line
            .get(..path_column)
            .ok_or("truncated volume table")?
            .trim();
        if name.is_empty() || names.len() >= MAXIMUM_RESOURCES || !names.insert(name.to_string()) {
            return Err("invalid or excessive volume list".into());
        }
    }
    Ok(names)
}
