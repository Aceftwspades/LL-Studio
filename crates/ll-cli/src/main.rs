//! LL Studio command-line interface.
//!
//! M0 ships `--version` and `--help`; the spike and test-cut commands arrive in T4.

mod out;

use std::process::ExitCode;

const HELP: &str = "\
ll-cli — LL Studio command line

USAGE:
    ll-cli [--version | --help]
";

fn main() -> ExitCode {
    let mut args = out::args().skip(1);
    match args.next().as_deref() {
        None | Some("--help" | "-h") => out::line(HELP.trim_end()),
        Some("--version" | "-V") => out::line(&format!("ll-cli {}", env!("CARGO_PKG_VERSION"))),
        Some(other) => {
            out::err_line(&format!("unknown argument `{other}`; try --help"));
            ExitCode::from(2)
        }
    }
}
