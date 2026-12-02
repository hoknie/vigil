use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Component, Path};

pub fn collect(socket: &Path) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    match fs::symlink_metadata(socket) {
        Ok(metadata) => {
            fields.insert(
                "socket.type".into(),
                if metadata.file_type().is_socket() {
                    "socket"
                } else if metadata.file_type().is_symlink() {
                    "symlink"
                } else {
                    "not a socket"
                }
                .into(),
            );
            fields.insert(
                "socket.permissions".into(),
                format!(
                    "{:04o} uid={} gid={}",
                    metadata.mode() & 0o7777,
                    metadata.uid(),
                    metadata.gid()
                ),
            );
            if let Ok(resolved) = fs::canonicalize(socket) {
                fields.insert("socket.resolved".into(), resolved.display().to_string());
            }
        }
        Err(error) => {
            fields.insert("socket.metadata".into(), error.to_string());
        }
    }
    if let Some(parent) = socket.parent()
        && let Ok(metadata) = fs::metadata(parent)
    {
        fields.insert(
            "socket.parent_permissions".into(),
            format!(
                "{:04o} uid={} gid={}",
                metadata.mode() & 0o7777,
                metadata.uid(),
                metadata.gid()
            ),
        );
    }
    if cfg!(target_os = "linux") {
        if let Ok(release) = read(Path::new("/etc/os-release")) {
            for line in release
                .lines()
                .filter(|line| line.starts_with("PRETTY_NAME=") || line.starts_with("VERSION_ID="))
            {
                if let Some((key, value)) = line.split_once('=') {
                    fields.insert(format!("os.{key}"), value.trim_matches('"').into());
                }
            }
        }
        capture(
            &mut fields,
            "kernel",
            Path::new("/proc/sys/kernel/osrelease"),
        );
        capture(
            &mut fields,
            "memory.pressure",
            Path::new("/proc/pressure/memory"),
        );
        capture(
            &mut fields,
            "selinux.enforce",
            Path::new("/sys/fs/selinux/enforce"),
        );
        if let Ok(unix) = read(Path::new("/proc/net/unix")) {
            for (index, line) in unix
                .lines()
                .filter(|line| line.split_whitespace().last() == socket.to_str())
                .take(4)
                .enumerate()
            {
                fields.insert(format!("socket.kernel.{index}"), line.trim().into());
            }
        }
    }
    fields
}

pub fn process(pid: u32, fields: &mut BTreeMap<String, String>) {
    if !cfg!(target_os = "linux") {
        return;
    }
    fields.insert("process.pid".into(), pid.to_string());
    let root = Path::new("/proc").join(pid.to_string());
    match read(&root.join("status")) {
        Ok(status) => {
            for line in status.lines().filter(|line| {
                [
                    "Name:", "State:", "Uid:", "Gid:", "Threads:", "VmRSS:", "VmSize:", "FDSize:",
                ]
                .iter()
                .any(|prefix| line.starts_with(prefix))
            }) {
                if let Some((key, value)) = line.split_once(':') {
                    fields.insert(format!("process.{key}"), value.trim().into());
                }
            }
        }
        Err(error) => {
            fields.insert("process.status".into(), error);
        }
    }
    if let Ok(executable) = fs::read_link(root.join("exe")) {
        fields.insert(
            "process.executable".into(),
            executable.display().to_string(),
        );
    }
    if let Ok(limits) = read(&root.join("limits")) {
        for (index, line) in limits
            .lines()
            .filter(|line| {
                line.starts_with("Max open files")
                    || line.starts_with("Max processes")
                    || line.starts_with("Max address space")
            })
            .enumerate()
        {
            fields.insert(format!("process.limits.{index}"), line.trim().into());
        }
    }
    if let Ok(fds) = fs::read_dir(root.join("fd")) {
        fields.insert("process.open_fds".into(), fds.count().to_string());
    }
    if let Ok(cgroup) = read(&root.join("cgroup")) {
        collect_cgroup(&cgroup, fields);
    }
}

fn collect_cgroup(text: &str, fields: &mut BTreeMap<String, String>) {
    let Some(path) = text.lines().find_map(|line| line.strip_prefix("0::")) else {
        fields.insert(
            "cgroup".into(),
            "cgroup v2 membership is unavailable".into(),
        );
        return;
    };
    let relative = Path::new(path.trim_start_matches('/'));
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return;
    }
    let root = Path::new("/sys/fs/cgroup").join(relative);
    for name in [
        "pids.current",
        "pids.max",
        "pids.events",
        "memory.current",
        "memory.high",
        "memory.max",
        "memory.events",
        "memory.pressure",
        "cpu.stat",
    ] {
        capture(fields, &format!("cgroup.{name}"), &root.join(name));
    }
}

fn capture(fields: &mut BTreeMap<String, String>, key: &str, path: &Path) {
    let value = read(path)
        .map(|value| value.trim().replace('\n', "; "))
        .unwrap_or_else(|error| format!("unavailable: {error}"));
    fields.insert(key.into(), value);
}

fn read(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(16 * 1024).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
