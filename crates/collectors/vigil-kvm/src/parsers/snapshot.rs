use serde_json::{Value, json};
use vigil_model::Snapshot;

use crate::types::Dump;

const ATTACHMENTS: &[(&str, &str)] = &[
    ("disks", "kvm-disk"),
    ("interfaces", "kvm-interface"),
    ("filesystems", "kvm-filesystem"),
    ("host_devices", "kvm-device"),
    ("consoles", "kvm-console"),
];

pub fn snapshot(dump: Dump, at: &str) -> Result<Snapshot, String> {
    let mut snapshot = Snapshot::new(crate::SOURCE, at);
    for resource in dump.resources {
        let mut properties = resource.properties;
        properties["owner"] = properties
            .get("pool_name")
            .or_else(|| properties.get("pool"))
            .cloned()
            .unwrap_or(Value::Null);
        if snapshot.items.insert(resource.key, properties).is_some() {
            return Err("duplicate KVM resource".into());
        }
    }
    for domain in dump.domains {
        for (scope, configuration) in [
            ("current", Some(&domain.configuration)),
            ("persistent", domain.persistent_configuration.as_ref()),
        ] {
            let Some(configuration) = configuration else {
                continue;
            };
            for &(field, prefix) in ATTACHMENTS {
                for (index, attachment) in configuration[field]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let mut row = attachment.clone();
                    row["guest_uuid"] = json!(domain.uuid);
                    row["owner"] = json!(domain.name);
                    row["state"] = json!(scope);
                    row["name"] = ["target", "source", "mac", "type"]
                        .into_iter()
                        .filter_map(|field| row.get(field).filter(|v| v.is_string()))
                        .next()
                        .cloned()
                        .unwrap_or_else(|| json!(index.to_string()));
                    snapshot
                        .items
                        .insert(format!("{prefix}|{}|{scope}|{index}", domain.uuid), row);
                }
            }
        }
        snapshot.items.insert(
            format!("vm|{}", domain.uuid),
            serde_json::to_value(domain).map_err(|_| "invalid domain")?,
        );
    }
    Ok(snapshot)
}
