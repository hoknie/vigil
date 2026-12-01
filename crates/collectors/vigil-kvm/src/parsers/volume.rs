use crate::helpers::{attribute, child, document, quantity, required, text};
use crate::types::Resource;
use serde_json::json;

pub fn parse_volume(xml: &str, pool: &str) -> Result<Resource, String> {
    let doc = document(xml, "volume")?;
    let root = doc.root_element();
    let key = required(root, "key")?;
    let target = child(root, "target");
    Ok(Resource {
        key: format!("kvm-volume|{pool}|{key}"),
        properties: json!({
            "key": key, "pool": pool, "name": required(root, "name")?, "type": root.attribute("type"),
            "path": target.and_then(|n| text(n, "path")),
            "format": target.and_then(|n| attribute(n, "format", "type")),
            "capacity": quantity(root, "capacity"), "allocation": quantity(root, "allocation"),
            "backing_path": child(root, "backingStore").and_then(|n| text(n, "path")),
        }),
    })
}
