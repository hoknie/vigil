use crate::{Domain, parse_domain};

pub fn domain() -> Domain {
    parse_domain("<domain type='kvm'><name>guest</name><uuid>11111111-2222-4333-8444-555555555555</uuid><devices/></domain>", "running")
        .expect("valid XML").expect("KVM domain")
}

pub fn kvm() -> vigil_model::Snapshot {
    let xml = "<domain type='kvm'><name>guest</name><uuid>11111111-2222-4333-8444-555555555555</uuid><devices><disk><source file='/images/guest.qcow2'/><target dev='vda'/></disk><interface type='network'><source network='default'/><mac address='52:54:00:11:22:33'/></interface><filesystem><source dir='/srv/shared'/><target dir='shared'/><readonly/></filesystem><hostdev type='pci' mode='subsystem'/><graphics type='vnc' listen='127.0.0.1'/></devices></domain>";
    let domain = parse_domain(xml, "running")
        .expect("valid fixture")
        .expect("KVM");
    let mut network = crate::parse_network("<network><name>default</name><uuid>aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee</uuid><bridge name='virbr0'/><forward mode='nat'/><ip address='192.168.122.1' netmask='255.255.255.0'/></network>").expect("network");
    network.properties["state"] = "active".into();
    let mut pool = crate::parse_pool("<pool type='dir'><name>images</name><uuid>bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee</uuid><target><path>/images</path></target></pool>").expect("pool");
    pool.properties["state"] = "running".into();
    let volume = crate::parse_volume("<volume type='file'><name>unused.qcow2</name><key>/images/unused.qcow2</key><capacity unit='bytes'>1073741824</capacity><target><path>/images/unused.qcow2</path><format type='qcow2'/></target></volume>", "bbbbbbbb-bbbb-4ccc-8ddd-eeeeeeeeeeee").expect("volume");
    crate::parsers::snapshot(
        crate::Dump {
            version: 1,
            collected_at: 0,
            state: "ok".into(),
            domains: vec![domain],
            resources: vec![network, pool, volume],
        },
        "2026-12-01T12:00:00.000Z",
    )
    .expect("snapshot")
}
