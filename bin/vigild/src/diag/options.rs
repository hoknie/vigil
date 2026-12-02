use std::path::PathBuf;

use clap::Args;

#[derive(Debug, Args)]
pub struct Options {
    #[arg(
        long,
        value_name = "PATH",
        help = "Configuration to read the socket path from"
    )]
    pub config: Option<String>,

    #[arg(
        long,
        value_name = "PATH",
        help = "Socket to test; overrides the configuration"
    )]
    pub socket: Option<String>,

    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u16).range(1..=20), help = "Number of diagnostic rounds (1-20)")]
    pub repeat: u16,

    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u16).range(1..=30), help = "Deadline in seconds for each I/O stage (1-30)")]
    pub timeout: u16,

    #[arg(long, help = "Print the report as JSON")]
    pub json: bool,

    #[arg(long, help = "Disable colored diagnostic output")]
    pub no_color: bool,

    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u16).range(1..=1000), help = "Recent vigild journal entries to collect on Linux (1-1000)")]
    pub journal_lines: u16,

    #[arg(long, help = "Skip collecting the service journal")]
    pub no_journal: bool,

    #[arg(
        long,
        value_name = "PATH",
        help = "Save the report in a new 0600 file instead of stdout"
    )]
    pub output: Option<PathBuf>,
}
