use serde::{Deserialize, Serialize};

use super::{Domain, Resource};

pub const SOURCE: &str = "kvm";
pub const DUMP_PATH: &str = "/var/lib/vigil/kvm/domains.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dump {
    pub version: u32,
    pub collected_at: u64,
    pub state: String,
    pub domains: Vec<Domain>,
    pub resources: Vec<Resource>,
}
