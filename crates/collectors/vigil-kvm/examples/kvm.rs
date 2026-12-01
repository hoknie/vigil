use std::hint::black_box;
use std::time::Instant;

use vigil_kvm::{Dump, kvm_snapshot, parse_domain};

const ROUNDS: u32 = 100;
const COUNTS: &[usize] = &[0, 1, 100, 1000];

fn main() {
    println!("KVM XML parsing and redacted snapshot projection; 100 rounds");
    println!("guests  bytes  ms per round");
    for &count in COUNTS {
        let xml = "<domain type='kvm'><name>guest</name><uuid>11111111-2222-4333-8444-555555555555</uuid><devices><disk><source file='/images/guest.qcow2'/><target dev='vda'/></disk><graphics type='vnc' listen='127.0.0.1'/></devices></domain>";
        let started = Instant::now();
        let mut bytes = 0;
        for _ in 0..ROUNDS {
            let mut domains = Vec::new();
            for i in 0..count {
                let mut domain = parse_domain(black_box(xml), "running").unwrap().unwrap();
                domain.uuid = format!("{i:08x}-2222-4333-8444-555555555555");
                domains.push(domain);
            }
            let snapshot = kvm_snapshot(
                Dump {
                    version: 1,
                    collected_at: 0,
                    state: "ok".into(),
                    domains,
                    resources: Vec::new(),
                },
                "2026-12-01T12:00:00.000Z",
            )
            .unwrap();
            bytes = serde_json::to_vec(black_box(&snapshot)).unwrap().len();
        }
        println!(
            "{count:>6} {bytes:>7} {:>12.4}",
            started.elapsed().as_secs_f64() * 1000.0 / f64::from(ROUNDS)
        );
    }
}
