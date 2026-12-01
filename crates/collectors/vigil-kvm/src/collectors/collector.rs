use std::collections::BTreeSet;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use vigil_collect::{CollectError, Collector, Health};
use vigil_model::{Rfc3339, Snapshot};

use crate::types::{DUMP_PATH, Dump, SOURCE};

const MAXIMUM_BYTES: u64 = 8 * 1024 * 1024;
const STALE_SECONDS: u64 = 240;

pub struct KvmCollector {
    now: Box<dyn Fn() -> Rfc3339 + Send + Sync>,
    path: PathBuf,
}

impl KvmCollector {
    pub fn new(now: impl Fn() -> Rfc3339 + Send + Sync + 'static) -> Self {
        Self::with_path(now, DUMP_PATH)
    }

    pub fn with_path(
        now: impl Fn() -> Rfc3339 + Send + Sync + 'static,
        path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            now: Box::new(now),
            path: path.into(),
        }
    }

    fn read(&self) -> Result<Dump, CollectError> {
        let path = self.path.display().to_string();
        let file = File::open(&self.path).map_err(|error| match error.kind() {
            ErrorKind::NotFound => CollectError::Absent(format!("{path}; enable vigil-kvm.timer")),
            ErrorKind::PermissionDenied => CollectError::Denied(path.clone()),
            _ => CollectError::Unreadable(path.clone()),
        })?;
        let mut bytes = Vec::new();
        file.take(MAXIMUM_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CollectError::Unreadable(path.clone()))?;
        if bytes.len() as u64 > MAXIMUM_BYTES {
            return Err(CollectError::Budget(path));
        }
        let dump: Dump = serde_json::from_slice(&bytes)
            .map_err(|_| CollectError::Unreadable(format!("{path}: invalid KVM dump")))?;
        if dump.version != 1
            || !matches!(dump.state.as_str(), "ok" | "absent")
            || (dump.state == "absent" && (!dump.domains.is_empty() || !dump.resources.is_empty()))
        {
            return Err(CollectError::Unreadable(format!(
                "{path}: unsupported dump"
            )));
        }
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| CollectError::Unreadable("host clock is before the epoch".into()))?
            .as_secs();
        if dump.collected_at > seconds + 5
            || seconds.saturating_sub(dump.collected_at) > STALE_SECONDS
        {
            return Err(CollectError::Unreadable(format!(
                "{path}: stale or future KVM reading"
            )));
        }
        let mut seen = BTreeSet::new();
        if dump
            .domains
            .iter()
            .any(|domain| domain.uuid.is_empty() || !seen.insert(&domain.uuid))
        {
            return Err(CollectError::Unreadable(format!(
                "{path}: duplicate or empty domain UUID"
            )));
        }
        Ok(dump)
    }
}

impl Collector for KvmCollector {
    fn name(&self) -> &'static str {
        SOURCE
    }

    fn available(&self) -> Health {
        if !cfg!(target_os = "linux") {
            return Health::Unavailable("KVM monitoring requires a Linux libvirt host".into());
        }
        match self.read() {
            Ok(dump) if dump.state == "absent" => {
                Health::Unavailable("virsh is not installed".into())
            }
            Ok(_) => Health::Ok,
            Err(error) => Health::Degraded(error.to_string()),
        }
    }

    fn collect(&self) -> Result<Snapshot, CollectError> {
        let dump = self.read()?;
        if dump.state == "absent" {
            return Err(CollectError::Absent("virsh is not installed".into()));
        }
        crate::parsers::snapshot(dump, &(self.now)()).map_err(CollectError::Unreadable)
    }
}
