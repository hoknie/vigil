use crate::helpers::{attribute, document, required};
use crate::types::Resource;
use serde_json::Value;
use serde_json::json;

pub fn parse_network(xml: &str) -> Result<Resource, String> {
    let doc = document(xml, "network")?;
    let root = doc.root_element();
    let uuid = required(root, "uuid")?;
    let addresses: Vec<Value> = root
        .children()
        .filter(|n| n.has_tag_name("ip"))
        .map(|node| {
            let ranges: Vec<Value> = node
                .children()
                .filter(|n| n.has_tag_name("dhcp"))
                .flat_map(|node| node.children())
                .filter(|n| n.has_tag_name("range"))
                .map(|node| json!({"start": node.attribute("start"), "end": node.attribute("end")}))
                .collect();
            json!({"address": node.attribute("address"), "prefix": node.attribute("prefix"),
            "netmask": node.attribute("netmask"), "dhcp_ranges": ranges})
        })
        .collect();
    Ok(Resource {
        key: format!("kvm-network|{uuid}"),
        properties: json!({
            "uuid": uuid, "name": required(root, "name")?, "bridge": attribute(root, "bridge", "name"),
            "forward": attribute(root, "forward", "mode").unwrap_or("isolated"), "addresses": addresses,
        }),
    })
}
