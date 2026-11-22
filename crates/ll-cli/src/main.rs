//! LL Studio command-line interface.
//!
//! M0 commands write the LightBurn spike sheet and the mini test cut. Every
//! file is checked by the contract linter before it is written (ARCHITECTURE §4).

mod out;
mod shapes;
mod testfiles;

use ll_export::svg::lint::lint;
use ll_export::svg::write::{Document, write};
use std::process::ExitCode;

const HELP: &str = "\
ll-cli — LL Studio command line

USAGE:
    ll-cli spike sheet [--out FILE]     3-part LightBurn test sheet on layers 00–03
    ll-cli test-cut mini [--out FILE]   mini calibration test cut (kerf, bridges, walls, holes, …)
    ll-cli --version | --help

In LightBurn: turn optimisation off and set kerf offset 0 on every layer.
";

fn write_checked(doc: &Document, path: &str) -> ExitCode {
    let svg = write(doc);
    let problems = lint(&svg);
    if !problems.is_empty() {
        for p in &problems {
            out::err_line(&format!("internal error, file not written: {p}"));
        }
        return ExitCode::FAILURE;
    }
    match out::write_file(path, &svg) {
        Ok(()) => out::line(&format!("wrote {path}")),
        Err(e) => {
            out::err_line(&format!("couldn't write {path}: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn out_path(args: &[String], default: &str) -> Result<String, String> {
    match args {
        [] => Ok(default.to_owned()),
        [flag, path] if flag == "--out" => Ok(path.clone()),
        _ => Err("expected `--out FILE` or nothing".to_owned()),
    }
}

fn run(args: &[String]) -> ExitCode {
    let usage = |msg: &str| {
        out::err_line(&format!("{msg}; try --help"));
        ExitCode::from(2)
    };
    match args {
        [] => out::line(HELP.trim_end()),
        [a] if a == "--help" || a == "-h" => out::line(HELP.trim_end()),
        [a] if a == "--version" || a == "-V" => {
            out::line(&format!("ll-cli {}", env!("CARGO_PKG_VERSION")))
        }
        [a, b, rest @ ..] if a == "spike" && b == "sheet" => {
            match out_path(rest, "ll-spike-sheet.svg") {
                Ok(path) => write_checked(&testfiles::spike_sheet(), &path),
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && b == "mini" => {
            match out_path(rest, "ll-test-cut-mini.svg") {
                Ok(path) => {
                    let (doc, key) = testfiles::test_cut_mini();
                    let code = write_checked(&doc, &path);
                    if code == ExitCode::SUCCESS {
                        out::line(
                            "Cut it twice: piece A with the grain left ↔ right, piece B turned 90°.",
                        );
                        out::line("What to measure:");
                        for k in key {
                            out::line(&format!("  {} — {}", k.what, k.measure));
                        }
                    }
                    code
                }
                Err(e) => usage(&e),
            }
        }
        [other, ..] => usage(&format!("unknown command `{other}`")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = out::args().skip(1).collect();
    run(&args)
}
