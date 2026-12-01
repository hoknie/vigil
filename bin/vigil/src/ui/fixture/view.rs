use vigil_model::Severity;

use super::agent::{agent, collector};
use super::findings::finding;
use super::host::host;
use super::{Reading, Status, View};

pub fn view() -> View {
    let mut view = View {
        socket_path: "/run/vigil/vigil.sock".into(),
        status: Some(Status {
            host: host(),
            agent: agent(),
            sent_at: "2026-09-09T09:00:01.000Z".into(),
        }),
        readings: Default::default(),
        found: Default::default(),
        trouble: None,
    };
    view.readings
        .put("network", Reading::Taken(vigil_network::fixture::network()));
    view.readings
        .put("users", Reading::Taken(vigil_users::fixture::users()));
    view.readings.put(
        "processes",
        Reading::Taken(vigil_processes::fixture::processes()),
    );
    view.readings.put(
        "persistence",
        Reading::Taken(vigil_persistence::fixture::persistence()),
    );
    view.readings.put(
        "firewall",
        Reading::Taken(vigil_firewall::fixture::firewall()),
    );
    view.readings.put(
        "resources",
        Reading::Taken(vigil_resources::fixture::resources()),
    );
    view.readings.put(
        "containers",
        Reading::Taken(vigil_containers::fixture::containers()),
    );
    view.readings.put(
        "containers-engines",
        Reading::Taken(vigil_engines::fixture::engines()),
    );
    view.readings
        .put("files", Reading::Taken(vigil_files::fixture::files()));
    view.readings
        .put("kvm", Reading::Taken(vigil_kvm::fixture::kvm()));
    view.found.findings = vec![
        finding("A new listening port on 0.0.0.0:4444", Severity::Critical),
        finding("A user logged in from a new address", Severity::Low),
        finding("A listening port closed", Severity::Low),
    ];
    view.found.capacity = 500;
    view
}

pub fn view_with_trouble() -> View {
    let mut view = view();
    if let Some(status) = view.status.as_mut() {
        status.agent = super::answers::watching();
    }
    view
}

pub fn view_with_launches() -> View {
    let mut view = view();
    if let Some(status) = view.status.as_mut() {
        status.agent.collectors.pop();
        status
            .agent
            .collectors
            .push(collector("launches", 15, 2, 0));
    }
    view.readings.put(
        "launches",
        Reading::Taken(vigil_launches::fixture::launches()),
    );
    view
}
