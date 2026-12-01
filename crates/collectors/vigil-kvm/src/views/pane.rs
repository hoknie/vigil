use vigil_model::Snapshot;
use vigil_view::{Cell, Column, Notice, Pane, Piece, Room, RowKey, Showing, Width, every_field};

pub struct Machines;

impl Pane for Machines {
    fn name(&self) -> &str {
        "guests"
    }
    fn belongs_to(&self) -> Option<&'static str> {
        Some("kvm")
    }
    fn caption(&self) -> &str {
        "KVM GUESTS"
    }
    fn about(&self) -> &str {
        "KVM domains from the local system libvirt connection"
    }
    fn reads(&self) -> &str {
        "kvm"
    }
    fn columns(&self, _room: Room) -> Vec<Column> {
        vec![
            Column::new("NAME", Width::Share(1)),
            Column::new("STATE", Width::Fixed(16)),
            Column::new("UUID", Width::Fixed(36)),
        ]
    }
    fn rows(&self, reading: &Snapshot, showing: &Showing<'_>) -> Vec<RowKey> {
        let mut rows: Vec<_> = reading
            .items
            .iter()
            .filter(|(key, value)| key.starts_with("vm|") && showing.matches(key, value))
            .collect();
        let field = match showing.sorting.by {
            2 => "state",
            3 => "uuid",
            _ => "name",
        };
        rows.sort_by_key(|(key, value)| (value[field].as_str().unwrap_or(""), *key));
        if showing.sorting.descending {
            rows.reverse();
        }
        rows.into_iter()
            .map(|(key, _)| RowKey::of(key.clone()))
            .collect()
    }
    fn cells(&self, reading: &Snapshot, row: &RowKey, _room: Room) -> Vec<Cell> {
        let Some(value) = reading.items.get(&row.key) else {
            return Vec::new();
        };
        ["name", "state", "uuid"]
            .into_iter()
            .map(|field| Cell::plain(value[field].as_str().unwrap_or("?")))
            .collect()
    }
    fn detail(&self, reading: &Snapshot, row: &RowKey, _width: usize) -> Vec<Piece> {
        let Some(value) = reading.items.get(&row.key) else {
            return Vec::new();
        };
        every_field("guest", value["name"].as_str().unwrap_or("?"), &row.key, value, &[
            "Configuration includes live and persistent settings. Password values are never retained.".into(),
            "Console exposure checks listener settings only; read-only XML hides passwords and host SASL/TLS is unknown.".into(),
        ])
    }
    fn tally(&self, _reading: &Snapshot, _showing: &Showing<'_>, shown: usize) -> String {
        format!("{shown} guest(s)")
    }
    fn empty(&self, _showing: &Showing<'_>) -> Notice {
        Notice::plain("No matching KVM guests")
    }
}
