use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use super::{inventory, write};

const UUID: &str = "11111111-2222-4333-8444-555555555555";

fn workspace(name: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("vigil-kvm-helper-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn program(directory: &std::path::Path, body: &str) -> PathBuf {
    let path = directory.join("virsh");
    fs::write(&path, format!("#!/bin/sh\n[ \"$1\" = --readonly ] && [ \"$2\" = --connect ] && [ \"$3\" = qemu:///system ] || exit 3\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

#[test]
fn read_only_inventory_round_trips_to_the_collector_without_secrets() {
    use vigil_collect::Collector;
    let directory = workspace("roundtrip");
    let executable = program(
        &directory,
        &format!(
            "case \"$4\" in\nnet-list|pool-list) :;;\nlist) echo {UUID};;\ndomstate) echo running;;\ndumpxml) printf '%s' \"<domain type='kvm'><name>guest</name><uuid>{UUID}</uuid><metadata>hidden-secret</metadata><devices><graphics type='vnc' listen='127.0.0.1' passwd='password-secret'/></devices></domain>\";;\n*) exit 2;;\nesac"
        ),
    );
    let dump = inventory(Some(&executable)).unwrap();
    assert_eq!(dump.domains.len(), 1);
    assert!(dump.domains[0].persistent_configuration.is_some());
    let path = directory.join("domains.json");
    write(&path, &dump).unwrap();
    let bytes = fs::read_to_string(&path).unwrap();
    assert!(!bytes.contains("hidden-secret"));
    assert!(!bytes.contains("password-secret"));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let reading = vigil_kvm::KvmCollector::with_path(|| "2026-12-01T12:00:00.000Z".into(), &path)
        .collect()
        .unwrap();
    assert_eq!(reading.items[&format!("vm|{UUID}")]["state"], "running");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn absent_client_and_failed_request_do_not_become_successful_empty_inventories() {
    let absent = inventory(None).unwrap();
    assert_eq!(absent.state, "absent");
    assert!(absent.domains.is_empty());
    let directory = workspace("refused");
    let executable = program(&directory, "exit 1");
    assert!(inventory(Some(&executable)).is_err());
    let executable = program(&directory, "echo --malicious-option");
    assert!(inventory(Some(&executable)).is_err());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn disappearing_guest_aborts_the_whole_reading() {
    let directory = workspace("disappeared");
    let executable = program(
        &directory,
        &format!(
            "case \"$4\" in\nnet-list|pool-list) :;;\nlist) echo {UUID};;\ndomstate) echo running;;\n*) exit 1;;\nesac"
        ),
    );
    assert!(inventory(Some(&executable)).is_err());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn unassigned_networks_pools_and_volumes_are_read_without_a_guest() {
    let directory = workspace("resources");
    let executable = program(
        &directory,
        r#"
case "$4" in
list) :;;
net-list) echo aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee;;
net-info) printf 'Active: yes\nPersistent: yes\nAutostart: yes\n';;
net-dumpxml) echo '<network><name>default</name><uuid>aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee</uuid><forward mode="nat"/></network>';;
pool-list) echo bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee;;
pool-info) echo 'State: running';;
pool-dumpxml) echo '<pool type="dir"><name>images</name><uuid>bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee</uuid><target><path>/images</path></target></pool>';;
vol-list) printf '%-20s %s\n' Name Path; echo '--------------------------------'; printf '%-20s %s\n' 'unused disk.qcow2' '/images/unused disk.qcow2';;
vol-dumpxml) [ "$7" = --vol ] && [ "$8" = 'unused disk.qcow2' ] || exit 9
 echo '<volume type="file"><name>unused disk.qcow2</name><key>/images/unused disk.qcow2</key><target><path>/images/unused disk.qcow2</path><format type="qcow2"/></target></volume>';;
*) exit 2;;
esac
"#,
    );
    let dump = inventory(Some(&executable)).unwrap();
    assert!(dump.domains.is_empty());
    assert_eq!(dump.resources.len(), 3);
    assert!(
        dump.resources
            .iter()
            .any(|r| r.properties["name"] == "unused disk.qcow2")
    );
    let network = dump
        .resources
        .iter()
        .find(|r| r.key.starts_with("kvm-network|"))
        .unwrap();
    assert_eq!(network.properties["state"], "active");
    assert!(network.properties["persistent_configuration"].is_object());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn inactive_pools_say_their_volumes_are_unknown() {
    let directory = workspace("inactive-pool");
    let executable = program(
        &directory,
        r#"
case "$4" in
list|net-list) :;;
pool-list) echo bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee;;
pool-info) echo 'State: inactive';;
pool-dumpxml) echo '<pool type="dir"><name>images</name><uuid>bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee</uuid></pool>';;
*) exit 2;;
esac
"#,
    );
    let dump = inventory(Some(&executable)).unwrap();
    assert_eq!(dump.resources.len(), 1);
    assert_eq!(dump.resources[0].properties["volumes_readable"], false);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn malformed_or_duplicated_volume_tables_are_refused() {
    use super::resources::volume_names;
    assert!(volume_names("unexpected output").is_err());
    assert!(volume_names(" Name  Path\n ---------\n a     /a\n a     /a\n").is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn a_client_open_for_writing_is_started_after_the_writer_closes_it() {
    let directory = workspace("busy-client");
    let executable = program(&directory, "echo ready");
    let writer = fs::OpenOptions::new()
        .write(true)
        .open(&executable)
        .unwrap();
    let error = std::process::Command::new(&executable).spawn().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::ExecutableFileBusy);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(writer);
    });
    let result = super::command::ask(&executable, &[]);
    release.join().unwrap();
    assert_eq!(result.unwrap().trim(), "ready");
    fs::remove_dir_all(directory).unwrap();
}
