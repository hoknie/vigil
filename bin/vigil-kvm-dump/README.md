# vigil-kvm-dump

> Read-only libvirt inventory for Vigil.

## Why

Keep external clients outside the monitoring daemon. This helper uses absolute virsh paths,
a fixed local `qemu:///system` connection and `--readonly` on every request.

## What's inside

Only listing and inspection commands: `list`, `domstate`, `dumpxml`, `net-list`, `net-info`,
`net-dumpxml`, `pool-list`, `pool-info`, `pool-dumpxml`, `vol-list` and `vol-dumpxml`. Each command has a ten second deadline and a 2 MiB
output limit, the inventory is limited to 1024 domains, and the service has a 120 second deadline.
Both active and persistent XML are reduced to an allowlist before the 0600 JSON is atomically
published. No passwords, raw XML, metadata, disk credentials or QEMU arguments reach disk.
A failed request leaves the previous dump in place; the collector reports it as stale after 240 seconds.
When virsh is missing, a successful dump explicitly records its absence.

## Depends on

`vigil-kvm`, `serde_json`; runtime: libvirt's virsh client (usually libvirt-clients or libvirt-client).

## Where it fits

`vigil-kvm.timer → vigil-kvm-dump → /var/lib/vigil/kvm/domains.json → vigild`
