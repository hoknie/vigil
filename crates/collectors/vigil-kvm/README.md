# vigil-kvm

> KVM virtual machines, their state and security configuration.

## Why

The daemon reads a bounded, fresh JSON dump. A separate timer uses the read-only libvirt
connection through virsh; no libvirt client runs inside the daemon.

## What's inside

- Reads `/var/lib/vigil/kvm/domains.json` every 120 seconds; rejects dumps older than 240 seconds.
- The common `virtualization` section (key `7`) groups host, Docker, Podman and KVM.
- KVM lists guests, virtual networks, storage pools, storage volumes, guest disks, interfaces,
  shared filesystems, host devices and console listeners. Disconnected volumes are included.
- Captures guest UUID, name, state, memory/vCPUs and current/persistent attachments. Each attachment
  identifies its guest and configuration scope; each volume identifies its pool.
- Reads network bridge, forwarding mode, IP/DHCP ranges and active/autostart state; storage paths,
  volume format, backing path and capacity/allocation with units. Inactive pools carry
  `volumes_readable: false`; unavailable volume inventories are not presented as empty.
- Checks live and persistent configurations. Passwords, metadata and arbitrary QEMU arguments are discarded before writing.
- Reports new/removed machines, state/configuration changes, disabled security labels, host filesystem
  sharing, device passthrough and exposed VNC/SPICE listeners. Host SASL/TLS is not
  assessed, so a console finding requires review against host authentication policy.
- Linux system libvirt (`qemu:///system`) only. Session and unmanaged QEMU guests are outside this reading.
- Settings: `kvm` in `config/collectors/kvm.yaml`; helper: `vigil-kvm.timer`.
- Missing virsh, a failed read and an empty successful inventory are distinct outcomes.

Security checks also judge the initial baseline, so pre-existing exposure is visible.
Lifecycle rules are silent on the baseline. A standing risk is reported again only after it
disappears and subsequently returns.

## Depends on

`vigil-model`, `vigil-collect`, `vigil-rules`, `vigil-module`, `vigil-view`, serde,
serde_json and roxmltree (XML parsing, DTD disabled).

## Where it fits

`vigil-kvm-dump → JSON → vigil-kvm → vigild / vigil`

Cost on the development host (release build, 100 rounds, one disk and a local VNC listener):
XML parsing plus the actual snapshot builder and JSON encoding took 0.0005 ms for 0 guests,
0.0149 ms for 1, 0.6523 ms for 100 and 4.9924 ms for 1000. The 1000-guest snapshot was
1230064 bytes, including separate disk and console rows. The earlier VM-only snapshot took
3.2542 ms / 529064 bytes for 1000 guests before adding resource lists.
These measurements exclude virsh/libvirt latency. Reproduce with
`cargo run --release --example kvm -p vigil-kvm`.

The new external dependency, roxmltree 0.20, adds no transitive dependencies (`cargo tree -p roxmltree`).
Its clean standalone release build took 1.364 seconds on this host. The new statically linked
Linux x86_64 musl helper is 975168 bytes; before this feature there was no KVM helper binary.
