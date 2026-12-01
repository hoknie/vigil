use vigil_kvm::{Kvm, fixture, parse_network, parse_pool, parse_volume};
use vigil_module::Module;
use vigil_view::{Room, Showing};

#[test]
fn kvm_resources_are_nine_lists_in_the_virtualization_section() {
    let section = Kvm.section().unwrap();
    assert_eq!(section.name(), "virtualization");
    assert_eq!(section.groups(), vec!["kvm"]);
    let reading = fixture::kvm();
    let panes = section.panes();
    assert_eq!(panes.len(), 9);
    for pane in panes {
        assert_eq!(pane.belongs_to(), Some("kvm"));
        assert_eq!(pane.reads(), "kvm");
        let rows = pane.rows(&reading, &Showing::default());
        assert!(
            !rows.is_empty(),
            "{} has no reference resource",
            pane.name()
        );
        assert_eq!(pane.cells(&reading, &rows[0], Room::of(80)).len(), 3);
        assert!(!pane.detail(&reading, &rows[0], 80).is_empty());
    }
    let detached =
        &reading.items["kvm-volume|bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee|/images/unused.qcow2"];
    assert_eq!(detached["name"], "unused.qcow2");
    assert!(
        reading
            .items
            .values()
            .any(|row| row["owner"] == "guest" && row["target"] == "vda")
    );
}

#[test]
fn resource_xml_is_allowlisted_and_retains_network_and_storage_configuration() {
    let network = parse_network("<network><name>default</name><uuid>network-id</uuid><metadata>private-note</metadata><forward mode='nat'/><bridge name='virbr0'/><ip address='192.168.122.1' prefix='24'><dhcp><range start='192.168.122.2' end='192.168.122.254'/></dhcp></ip></network>").unwrap();
    assert_eq!(network.properties["forward"], "nat");
    assert_eq!(
        network.properties["addresses"][0]["dhcp_ranges"][0]["start"],
        "192.168.122.2"
    );
    assert!(!network.properties.to_string().contains("private-note"));
    let pool = parse_pool("<pool type='rbd'><name>images</name><uuid>pool-id</uuid><source><auth username='private-user'><secret uuid='private-secret'/></auth></source><capacity unit='bytes'>4096</capacity><target><path>/images</path></target></pool>").unwrap();
    assert_eq!(pool.properties["capacity"]["value"], "4096");
    assert!(!pool.properties.to_string().contains("private-"));
    let volume = parse_volume("<volume type='file'><name>disk.qcow2</name><key>/images/disk.qcow2</key><target><path>/images/disk.qcow2</path><format type='qcow2'/><encryption><secret uuid='private-secret'/></encryption></target><backingStore><path>/images/base.qcow2</path></backingStore></volume>", "pool-id").unwrap();
    assert_eq!(volume.properties["format"], "qcow2");
    assert_eq!(volume.properties["backing_path"], "/images/base.qcow2");
    assert!(!volume.properties.to_string().contains("private-secret"));
    assert!(parse_network("<wrong/>").is_err());
    assert!(parse_pool("<pool/>").is_err());
    assert!(parse_volume("<!DOCTYPE volume []><volume/>", "pool").is_err());
}
