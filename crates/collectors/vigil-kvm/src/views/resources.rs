use vigil_model::Snapshot;
use vigil_view::{Cell, Column, Notice, Pane, Piece, Room, RowKey, Showing, Width, every_field};

pub struct Resources {
    name: &'static str,
    caption: &'static str,
    prefix: &'static str,
}

impl Resources {
    pub fn new(name: &'static str, caption: &'static str, prefix: &'static str) -> Self {
        Self {
            name,
            caption,
            prefix,
        }
    }
}

impl Pane for Resources {
    fn name(&self) -> &str {
        self.name
    }
    fn caption(&self) -> &str {
        self.caption
    }
    fn belongs_to(&self) -> Option<&'static str> {
        Some("kvm")
    }
    fn about(&self) -> &str {
        "libvirt resources and guest attachments; live and saved configurations are labelled"
    }
    fn reads(&self) -> &str {
        "kvm"
    }
    fn columns(&self, _room: Room) -> Vec<Column> {
        vec![
            Column::new("NAME / TARGET", Width::Share(1)),
            Column::new("GUEST / POOL", Width::Share(1)),
            Column::new("STATE / SCOPE", Width::Fixed(16)),
        ]
    }
    fn rows(&self, reading: &Snapshot, showing: &Showing<'_>) -> Vec<RowKey> {
        let mut rows: Vec<_> = reading
            .items
            .iter()
            .filter(|(key, value)| key.starts_with(self.prefix) && showing.matches(key, value))
            .collect();
        let field = match showing.sorting.by {
            2 => "owner",
            3 => "state",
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
        ["name", "owner", "state"]
            .into_iter()
            .map(|field| Cell::plain(value[field].as_str().unwrap_or("—")))
            .collect()
    }
    fn detail(&self, reading: &Snapshot, row: &RowKey, _width: usize) -> Vec<Piece> {
        let Some(value) = reading.items.get(&row.key) else {
            return Vec::new();
        };
        every_field(
            self.name,
            value["name"].as_str().unwrap_or("resource"),
            &row.key,
            value,
            &if value["volumes_readable"] == false {
                vec!["This pool is inactive: its volumes were not read, so their inventory is unknown.".into()]
            } else {
                Vec::new()
            },
        )
    }
    fn tally(&self, _reading: &Snapshot, _showing: &Showing<'_>, shown: usize) -> String {
        format!("{shown} {}", self.name)
    }
    fn why_nothing_is_listed(&self, reading: &Snapshot, _showing: &Showing<'_>) -> Option<Notice> {
        if self.name == "volumes"
            && reading
                .items
                .iter()
                .any(|(key, row)| key.starts_with("kvm-pool|") && row["volumes_readable"] == false)
        {
            Some(
                Notice::plain("Volumes of inactive pools are unknown").saying(
                    "Only active storage pools can enumerate their volumes through libvirt.",
                ),
            )
        } else {
            None
        }
    }
    fn empty(&self, _showing: &Showing<'_>) -> Notice {
        Notice::plain(format!("No matching {}", self.name))
    }
}
