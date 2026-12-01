use crate::helpers::{child, document, quantity, required, text};
use crate::types::Resource;
use serde_json::json;

pub fn parse_pool(xml: &str) -> Result<Resource, String> {
    let doc = document(xml, "pool")?;
    let root = doc.root_element();
    let uuid = required(root, "uuid")?;
    let target = child(root, "target");
    Ok(Resource {
        key: format!("kvm-pool|{uuid}"),
        properties: json!({
            "uuid": uuid, "name": required(root, "name")?, "type": root.attribute("type"),
            "path": target.and_then(|n| text(n, "path")),
            "capacity": quantity(root, "capacity"), "allocation": quantity(root, "allocation"),
            "available": quantity(root, "available"),
        }),
    })
}
