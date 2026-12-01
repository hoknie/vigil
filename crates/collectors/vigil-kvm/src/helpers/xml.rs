use roxmltree::{Document, Node, ParsingOptions};
use serde_json::{Value, json};

const MAXIMUM_NODES: u32 = 65_536;

pub(crate) fn document<'a>(xml: &'a str, root: &str) -> Result<Document<'a>, String> {
    let doc = Document::parse_with_options(
        xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAXIMUM_NODES,
        },
    )
    .map_err(|_| format!("invalid libvirt {root} XML"))?;
    if !doc.root_element().has_tag_name(root) {
        return Err(format!("expected libvirt {root}"));
    }
    Ok(doc)
}

pub(crate) fn child<'a>(node: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    node.children().find(|n| n.has_tag_name(tag))
}

pub(crate) fn text<'a>(node: Node<'a, 'a>, tag: &str) -> Option<&'a str> {
    child(node, tag)?.text().filter(|s| !s.is_empty())
}

pub(crate) fn required<'a>(node: Node<'a, 'a>, tag: &str) -> Result<&'a str, String> {
    text(node, tag).ok_or_else(|| format!("libvirt resource has no {tag}"))
}

pub(crate) fn attribute<'a>(node: Node<'a, 'a>, tag: &str, key: &str) -> Option<&'a str> {
    child(node, tag)?.attribute(key)
}

pub(crate) fn quantity(node: Node<'_, '_>, tag: &str) -> Value {
    child(node, tag).map_or(
        Value::Null,
        |n| json!({"value": n.text(), "unit": n.attribute("unit").unwrap_or("bytes")}),
    )
}
