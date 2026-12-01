use std::path::Path;
use std::process::ExitCode;

use crate::helpers::{inventory, write};

const VIRSH_PLACES: &[&str] = &["/usr/bin/virsh", "/usr/local/bin/virsh", "/bin/virsh"];
const USAGE: &str = "usage: vigil-kvm-dump [--help | --version]";

pub fn start(arguments: impl Iterator<Item = String>) -> ExitCode {
    let args: Vec<_> = arguments.collect();
    match args.as_slice() {
        [flag] if flag == "--help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        [flag] if flag == "--version" => {
            println!("vigil-kvm-dump {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] => match run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("vigil-kvm-dump: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("KVM monitoring requires Linux".into());
    }
    let program = VIRSH_PLACES
        .iter()
        .map(Path::new)
        .find(|path| path.is_file());
    let dump = inventory(program)?;
    write(Path::new(vigil_kvm::DUMP_PATH), &dump)
}
