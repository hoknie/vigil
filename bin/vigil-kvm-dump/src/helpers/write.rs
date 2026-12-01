use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use vigil_kvm::Dump;

const MAXIMUM_BYTES: usize = 8 * 1024 * 1024;

pub fn write(path: &Path, dump: &Dump) -> Result<(), String> {
    let bytes = serde_json::to_vec(dump).map_err(|_| "could not encode KVM dump")?;
    if bytes.len() > MAXIMUM_BYTES {
        return Err("KVM dump exceeds 8 MiB".into());
    }
    let parent = path.parent().ok_or("dump path has no parent")?;
    fs::create_dir_all(parent).map_err(|_| "could not create KVM dump directory")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| "could not protect KVM dump directory")?;
    }
    let temporary = path.with_extension(format!("writing-{}", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options
            .open(&temporary)
            .map_err(|_| "could not create KVM dump temporary file")?;
        file.write_all(&bytes)
            .map_err(|_| "could not write KVM dump")?;
        file.sync_all().map_err(|_| "could not flush KVM dump")?;
        fs::rename(&temporary, path).map_err(|_| "could not publish KVM dump")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}
