use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Domain {
    pub uuid: String,
    pub name: String,
    pub state: String,
    pub configuration: Value,
    pub persistent_configuration: Option<Value>,
}
