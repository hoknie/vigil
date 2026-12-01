use vigil_view::{Pane, Section};

use super::pane::Machines;
use super::resources::Resources;

pub struct VirtualMachines;

impl Section for VirtualMachines {
    fn name(&self) -> &'static str {
        "virtualization"
    }
    fn title(&self) -> &'static str {
        "Virtualization"
    }
    fn holds(&self) -> &'static str {
        "containers and guests"
    }
    fn groups(&self) -> Vec<&'static str> {
        vec!["kvm"]
    }
    fn panes(&self) -> Vec<Box<dyn Pane>> {
        vec![
            Box::new(Machines),
            Box::new(Resources::new("networks", "NETWORKS", "kvm-network|")),
            Box::new(Resources::new("pools", "STORAGE POOLS", "kvm-pool|")),
            Box::new(Resources::new("volumes", "STORAGE VOLUMES", "kvm-volume|")),
            Box::new(Resources::new("disks", "GUEST DISKS", "kvm-disk|")),
            Box::new(Resources::new(
                "interfaces",
                "GUEST INTERFACES",
                "kvm-interface|",
            )),
            Box::new(Resources::new(
                "filesystems",
                "SHARED FILESYSTEMS",
                "kvm-filesystem|",
            )),
            Box::new(Resources::new("devices", "HOST DEVICES", "kvm-device|")),
            Box::new(Resources::new("consoles", "CONSOLES", "kvm-console|")),
        ]
    }
}
