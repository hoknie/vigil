use roxmltree::{Document, Node, ParsingOptions};
use serde_json::{Value, json};

use crate::types::Domain;

const MAXIMUM_NODES: u32 = 65_536;

pub fn parse_domain(xml: &str, state: &str) -> Result<Option<Domain>, String> {
    let document = Document::parse_with_options(
        xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAXIMUM_NODES,
        },
    )
    .map_err(|_| "invalid domain XML".to_string())?;
    let root = document.root_element();
    if !root.has_tag_name("domain") {
        return Err("expected a libvirt domain".into());
    }
    if root.attribute("type") != Some("kvm") {
        return Ok(None);
    }
    let uuid = text(root, "uuid").ok_or("domain UUID is missing")?;
    if uuid.len() != 36
        || !uuid.chars().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
    {
        return Err("invalid domain UUID".into());
    }
    let name = text(root, "name").ok_or("domain name is missing")?;
    let devices = root.children().find(|node| node.has_tag_name("devices"));
    let mut disks = Vec::new();
    let mut interfaces = Vec::new();
    let mut filesystems = Vec::new();
    let mut consoles = Vec::new();
    let mut host_devices = Vec::new();
    for node in devices
        .into_iter()
        .flat_map(|node| node.children())
        .filter(Node::is_element)
    {
        match node.tag_name().name() {
            "disk" => disks.push(json!({
                "device": node.attribute("device"),
                "source": child_attribute(node, "source", "file")
                    .or_else(|| child_attribute(node, "source", "dev"))
                    .or_else(|| child_attribute(node, "source", "name")),
                "pool": child_attribute(node, "source", "pool"),
                "volume": child_attribute(node, "source", "volume"),
                "format": child_attribute(node, "driver", "type"),
                "target": child_attribute(node, "target", "dev"),
                "readonly": node.children().any(|n| n.has_tag_name("readonly")),
            })),
            "interface" => interfaces.push(json!({
                "type": node.attribute("type"),
                "source": child_attribute(node, "source", "network")
                    .or_else(|| child_attribute(node, "source", "bridge"))
                    .or_else(|| child_attribute(node, "source", "dev")),
                "mac": child_attribute(node, "mac", "address"),
                "filter": child_attribute(node, "filterref", "filter"),
            })),
            "filesystem" => filesystems.push(json!({
                "source": child_attribute(node, "source", "dir"),
                "target": child_attribute(node, "target", "dir"),
                "readonly": node.children().any(|n| n.has_tag_name("readonly")),
            })),
            "graphics" => consoles.push(console(node)),
            "hostdev" => host_devices.push(json!({
                "type": node.attribute("type"),
                "mode": node.attribute("mode"),
                "addresses": node.children().filter(|n| n.has_tag_name("source"))
                    .flat_map(|n| n.children()).filter(|n| n.has_tag_name("address"))
                    .map(|n| json!({"domain": n.attribute("domain"), "bus": n.attribute("bus"),
                        "slot": n.attribute("slot"), "function": n.attribute("function"),
                        "device": n.attribute("device")})).collect::<Vec<Value>>(),
            })),
            _ => {}
        }
    }
    for values in [
        &mut disks,
        &mut interfaces,
        &mut filesystems,
        &mut consoles,
        &mut host_devices,
    ] {
        values.sort_by_key(Value::to_string);
        values.dedup();
    }
    let isolation_disabled = root
        .children()
        .any(|node| node.has_tag_name("seclabel") && node.attribute("type") == Some("none"));
    Ok(Some(Domain {
        uuid: uuid.to_ascii_lowercase(),
        name: name.to_string(),
        state: state.to_string(),
        configuration: json!({
            "vcpus": text(root, "vcpu"),
            "memory": {"value": text(root, "memory"), "unit": child_attribute(root, "memory", "unit")},
            "disks": disks, "interfaces": interfaces, "filesystems": filesystems,
            "consoles": consoles, "host_devices": host_devices,
            "isolation_disabled": isolation_disabled,
        }),
        persistent_configuration: None,
    }))
}

fn text<'a>(node: Node<'a, 'a>, tag: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.has_tag_name(tag))?
        .text()
        .filter(|s| !s.is_empty())
}

fn child_attribute<'a>(node: Node<'a, 'a>, tag: &str, attribute: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.has_tag_name(tag))?
        .attribute(attribute)
}

fn console(node: Node<'_, '_>) -> Value {
    let kind = node.attribute("type").unwrap_or("unknown");
    let listeners: Vec<_> = node
        .children()
        .filter(|n| n.has_tag_name("listen"))
        .collect();
    let mut addresses: Vec<&str> = listeners
        .iter()
        .filter(|n| n.attribute("type") == Some("address"))
        .filter_map(|n| n.attribute("address"))
        .collect();
    if let Some(address) = node.attribute("listen") {
        addresses.push(address);
    }
    let local_only = !listeners.is_empty()
        && listeners
            .iter()
            .all(|n| matches!(n.attribute("type"), Some("socket" | "none")));
    let exposed = if !matches!(kind, "vnc" | "spice") || local_only {
        Some(false)
    } else if addresses.is_empty() {
        None
    } else {
        Some(addresses.iter().any(|address| {
            address
                .parse::<std::net::IpAddr>()
                .map_or(true, |ip| !ip.is_loopback())
        }))
    };
    let authentication = node
        .attribute("passwd")
        .filter(|s| !s.is_empty())
        .map(|_| true);
    addresses.sort_unstable();
    addresses.dedup();
    json!({ "type": kind, "listeners": addresses, "exposed": exposed,
        "password_configured": authentication,
        "authentication_scope": "read-only XML hides passwords; host SASL/TLS settings are not read" })
}
