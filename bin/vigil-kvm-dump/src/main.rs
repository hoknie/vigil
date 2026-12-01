use std::process::ExitCode;

fn main() -> ExitCode {
    vigil_kvm_dump::start(std::env::args().skip(1))
}
