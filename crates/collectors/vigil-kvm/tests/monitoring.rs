use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use vigil_collect::{CollectError, Collector};
use vigil_kvm::{Dump, Kvm, KvmCollector, fixture, parse_domain};
use vigil_model::{Change, KnownKind, Snapshot};
use vigil_module::{Module, Settings};
use vigil_rules::RuleContext;

const AT: &str = "2026-12-01T12:00:00.000Z";
const UUID: &str = "11111111-2222-4333-8444-555555555555";

fn xml(devices: &str) -> String {
    format!("<domain type='kvm'><name>guest</name><uuid>{UUID}</uuid>{devices}</domain>")
}

fn row(devices: &str) -> serde_json::Value {
    serde_json::to_value(parse_domain(&xml(devices), "running").unwrap().unwrap()).unwrap()
}

fn judged(change: Change, baseline: bool) -> Vec<KnownKind> {
    let rules = Kvm.rules(&Settings::plain(|| AT.into()));
    let mut mint = || "0193a1c2-8b31-7c08-8a17-3d5b9c0e2f92".to_string();
    let mut context = RuleContext {
        now: AT.into(),
        mint_event_id: &mut mint,
    };
    let findings = if baseline {
        let Change::Added { key, after } = change else {
            panic!("baseline needs an addition")
        };
        rules.judge_baseline(&Snapshot::new("kvm", AT).with(key, after), &mut context)
    } else {
        rules.judge(&[change], &mut context)
    };
    findings
        .into_iter()
        .map(|f| KnownKind::parse(f.kind.as_str()).unwrap())
        .collect()
}

#[test]
fn xml_is_parsed_without_retaining_passwords_metadata_or_qemu_arguments() {
    let value = row(
        "<metadata><secret>metadata-secret</secret></metadata><devices><graphics type='vnc' listen='0.0.0.0' passwd='console-secret'/><disk><source file='/images/guest.qcow2'/><target dev='vda'/><auth><secret uuid='disk-secret'/></auth></disk></devices>",
    );
    let encoded = value.to_string();
    for secret in ["metadata-secret", "console-secret", "disk-secret"] {
        assert!(!encoded.contains(secret));
    }
    assert_eq!(
        value["configuration"]["consoles"][0]["password_configured"],
        true
    );
    assert_eq!(
        value["configuration"]["disks"][0]["source"],
        "/images/guest.qcow2"
    );
    assert!(parse_domain("<wrong/>", "running").is_err());
    assert!(
        parse_domain(
            "<!DOCTYPE domain [<!ENTITY secret 'x'>]><domain type='kvm'/>",
            "running"
        )
        .is_err()
    );
    assert!(
        parse_domain(&xml("").replace("type='kvm'", "type='qemu'"), "running")
            .unwrap()
            .is_none()
    );
}

#[test]
fn console_addresses_are_judged_by_ip_and_unix_listeners_are_local() {
    for graphics in [
        "<graphics type='vnc' listen='127.0.0.2'/>",
        "<graphics type='spice'><listen type='address' address='::1'/></graphics>",
        "<graphics type='vnc'><listen type='socket' socket='/tmp/vnc'/></graphics>",
        "<graphics type='vnc'><listen type='none'/></graphics>",
    ] {
        let after = row(&format!("<devices>{graphics}</devices>"));
        assert!(
            !judged(
                Change::Added {
                    key: format!("vm|{UUID}"),
                    after
                },
                true
            )
            .contains(&KnownKind::VmConsoleExposed)
        );
    }
    let kinds = judged(
        Change::Added {
            key: format!("vm|{UUID}"),
            after: row("<devices><graphics type='vnc' listen='0.0.0.0'/></devices>"),
        },
        true,
    );
    assert_eq!(kinds, vec![KnownKind::VmConsoleExposed]);
}

#[test]
fn baseline_security_is_reported_once_and_persistent_configuration_is_checked() {
    let mut after = row(
        "<seclabel type='none'/><devices><filesystem><source dir='/srv/shared'/></filesystem><hostdev type='pci'/></devices>",
    );
    let kinds = judged(
        Change::Added {
            key: format!("vm|{UUID}"),
            after: after.clone(),
        },
        true,
    );
    assert_eq!(
        kinds,
        vec![
            KnownKind::VmIsolationDisabled,
            KnownKind::VmHostFilesystem,
            KnownKind::VmHostDevice
        ]
    );
    let mut running = after.clone();
    running["state"] = "paused".into();
    assert_eq!(
        judged(
            Change::Changed {
                key: format!("vm|{UUID}"),
                before: after.clone(),
                after: running
            },
            false
        ),
        vec![KnownKind::VmStateChanged]
    );
    after["persistent_configuration"] = after["configuration"].clone();
    after["configuration"] = row("<devices/>")["configuration"].clone();
    assert_eq!(
        judged(
            Change::Added {
                key: format!("vm|{UUID}"),
                after
            },
            true
        )
        .len(),
        3
    );
}

#[test]
fn configuration_changes_and_lifecycle_use_the_domain_uuid() {
    let before = row("<devices/>");
    let after =
        row("<devices><interface type='bridge'><source bridge='br0'/></interface></devices>");
    assert_eq!(
        judged(
            Change::Changed {
                key: format!("vm|{UUID}"),
                before: before.clone(),
                after
            },
            false
        ),
        vec![KnownKind::VmConfigurationChanged]
    );
    assert_eq!(
        judged(
            Change::Added {
                key: format!("vm|{UUID}"),
                after: before.clone()
            },
            false
        ),
        vec![KnownKind::VmNew]
    );
    assert_eq!(
        judged(
            Change::Removed {
                key: format!("vm|{UUID}"),
                before
            },
            false
        ),
        vec![KnownKind::VmRemoved]
    );
    assert_eq!(
        Kvm.row_of(&format!("vm|vm.console_exposed|{UUID}")),
        Some(format!("vm|{UUID}"))
    );
}

#[test]
fn stale_missing_failed_and_empty_inventories_are_distinct() {
    let directory = std::env::temp_dir().join(format!("vigil-kvm-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("domains.json");
    let _ = fs::remove_file(&path);
    let collector = KvmCollector::with_path(|| AT.into(), &path);
    assert!(matches!(collector.collect(), Err(CollectError::Absent(_))));
    let mut dump = Dump {
        version: 1,
        collected_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs(),
        state: "ok".into(),
        domains: vec![],
        resources: vec![],
    };
    fs::write(&path, serde_json::to_vec(&dump).unwrap()).unwrap();
    assert!(collector.collect().unwrap().items.is_empty());
    dump.domains = vec![fixture::domain()];
    fs::write(&path, serde_json::to_vec(&dump).unwrap()).unwrap();
    assert!(
        collector
            .collect()
            .unwrap()
            .items
            .contains_key(&format!("vm|{UUID}"))
    );
    dump.collected_at -= 241;
    fs::write(&path, serde_json::to_vec(&dump).unwrap()).unwrap();
    assert!(matches!(
        collector.collect(),
        Err(CollectError::Unreadable(_))
    ));
    fs::write(&path, b"{}").unwrap();
    assert!(matches!(
        collector.collect(),
        Err(CollectError::Unreadable(_))
    ));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn section_obeys_the_console_contract() {
    let section = Kvm.section().unwrap();
    vigil_view::conformance::run_all_of_the_section(section.as_ref());
    let snapshot = Snapshot::new("kvm", AT).with(format!("vm|{UUID}"), row("<devices/>"));
    let pane = section.panes().remove(0);
    let keys = pane.rows(&snapshot, &vigil_view::Showing::default());
    assert_eq!(keys.len(), 1);
    assert_eq!(
        pane.cells(&snapshot, &keys[0], vigil_view::Room::of(80))
            .len(),
        3
    );
    assert!(!pane.detail(&snapshot, &keys[0], 80).is_empty());
}

#[test]
fn the_snapshot_shape_is_published_for_consumers() {
    let snapshot = fixture::kvm();
    vigil_model::Golden::snapshot("kvm")
        .write_or_check(&vigil_model::Shape::of(&snapshot).written())
        .unwrap();
}

#[test]
fn hidden_password_and_omitted_listener_are_unknown_instead_of_false() {
    let value = row("<devices><graphics type='vnc'/></devices>");
    assert!(value["configuration"]["consoles"][0]["password_configured"].is_null());
    assert!(value["configuration"]["consoles"][0]["exposed"].is_null());
    assert!(
        judged(
            Change::Added {
                key: format!("vm|{UUID}"),
                after: value
            },
            true
        )
        .is_empty()
    );
}
