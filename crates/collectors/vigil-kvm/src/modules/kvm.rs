use vigil_collect::Collector;
use vigil_module::{Module, Settings};
use vigil_rules::RuleSet;
use vigil_view::Section;

pub struct Kvm;

impl Module for Kvm {
    fn name(&self) -> &'static str {
        crate::SOURCE
    }
    fn subject(&self) -> &'static str {
        "KVM virtual machines, their state and security configuration"
    }
    fn every_seconds(&self) -> u32 {
        120
    }
    fn unit(&self) -> Option<&'static str> {
        if cfg!(target_os = "linux") {
            Some("vigil-kvm.timer")
        } else {
            None
        }
    }
    fn collector(&self, settings: &Settings) -> Result<Box<dyn Collector>, String> {
        Ok(Box::new(crate::KvmCollector::new(settings.now())))
    }
    fn rules(&self, _settings: &Settings) -> RuleSet {
        crate::rules::rules()
    }
    fn families(&self) -> &[&'static str] {
        &["vm"]
    }
    fn section(&self) -> Option<Box<dyn Section>> {
        Some(Box::new(crate::views::VirtualMachines))
    }
    fn row_of(&self, key: &str) -> Option<String> {
        let (_, uuid) = key.strip_prefix("vm|")?.rsplit_once('|')?;
        Some(format!("vm|{uuid}"))
    }
}
