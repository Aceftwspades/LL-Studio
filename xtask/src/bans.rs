//! The single source of `clippy.toml` (ENGINEERING §3).
//!
//! Clippy takes exact, fully qualified paths with no globs, so every banned path
//! is listed here, one by one. `cargo xtask lint-canary` proves each still fires.
use crate::util;

/// One banned path.
pub(crate) struct Ban {
    /// Fully qualified path as clippy resolves it.
    pub(crate) path: &'static str,
    /// Why it is banned; shown in the diagnostic.
    pub(crate) reason: &'static str,
    /// Optional dependency: don't warn if the path can't be resolved.
    pub(crate) allow_invalid: bool,
}

const TRIG: &str = "non-deterministic across platforms: use libm (ENGINEERING §8)";
const CLOCK: &str = "pure crates have no clock: time arrives as Tick (ARCHITECTURE §5)";
const ENV: &str = "only ll-io, ll-app and ll-cli touch the environment (ARCHITECTURE §1)";
const FS: &str = "only ll-io, ll-app and ll-cli touch the filesystem (ARCHITECTURE §1)";
const STDIO: &str = "only the shells touch stdio or the process";
const NET: &str = "no networking outside ll-io";
const HASH: &str = "hash order is non-deterministic: use BTreeMap/BTreeSet (ENGINEERING §8)";

const MATH_FNS: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sin_cos", "sinh", "cosh", "tanh",
    "asinh", "acosh", "atanh", "exp", "exp2", "exp_m1", "ln", "log", "log2", "log10", "ln_1p",
    "powf", "powi", "cbrt", "hypot", "mul_add",
];

const IO_METHODS: &[(&str, &str)] = &[
    ("std::time::Instant::now", CLOCK),
    ("std::time::Instant::elapsed", CLOCK),
    ("std::time::SystemTime::now", CLOCK),
    ("std::time::SystemTime::elapsed", CLOCK),
    ("std::env::var", ENV),
    ("std::env::var_os", ENV),
    ("std::env::vars", ENV),
    ("std::env::vars_os", ENV),
    ("std::env::args", ENV),
    ("std::env::args_os", ENV),
    ("std::env::current_dir", ENV),
    ("std::env::set_current_dir", ENV),
    ("std::env::temp_dir", ENV),
    ("std::env::current_exe", ENV),
    ("std::env::set_var", ENV),
    ("std::env::remove_var", ENV),
    ("std::fs::read", FS),
    ("std::fs::read_to_string", FS),
    ("std::fs::read_dir", FS),
    ("std::fs::write", FS),
    ("std::fs::copy", FS),
    ("std::fs::rename", FS),
    ("std::fs::remove_file", FS),
    ("std::fs::remove_dir", FS),
    ("std::fs::remove_dir_all", FS),
    ("std::fs::create_dir", FS),
    ("std::fs::create_dir_all", FS),
    ("std::fs::metadata", FS),
    ("std::fs::symlink_metadata", FS),
    ("std::fs::canonicalize", FS),
    ("std::fs::read_link", FS),
    ("std::fs::hard_link", FS),
    ("std::fs::set_permissions", FS),
    ("std::fs::exists", FS),
    ("std::fs::OpenOptions::new", FS),
    ("std::fs::File::open", FS),
    ("std::fs::File::create", FS),
    ("std::fs::File::create_new", FS),
    ("std::fs::File::options", FS),
    ("std::path::Path::exists", FS),
    ("std::path::Path::try_exists", FS),
    ("std::path::Path::is_file", FS),
    ("std::path::Path::is_dir", FS),
    ("std::path::Path::is_symlink", FS),
    ("std::path::Path::metadata", FS),
    ("std::path::Path::symlink_metadata", FS),
    ("std::path::Path::read_dir", FS),
    ("std::path::Path::read_link", FS),
    ("std::path::Path::canonicalize", FS),
    ("std::io::stdin", STDIO),
    ("std::io::stdout", STDIO),
    ("std::io::stderr", STDIO),
    ("std::process::exit", STDIO),
    ("std::process::abort", STDIO),
    ("std::process::Command::new", STDIO),
    ("std::net::TcpStream::connect", NET),
    ("std::net::TcpListener::bind", NET),
    ("std::net::UdpSocket::bind", NET),
];

/// All banned methods.
pub(crate) fn methods() -> Vec<Ban> {
    let mut out = Vec::new();
    for ty in ["f32", "f64"] {
        for f in MATH_FNS {
            let path: &'static str = Box::leak(format!("{ty}::{f}").into_boxed_str());
            out.push(Ban {
                path,
                reason: TRIG,
                allow_invalid: false,
            });
        }
    }
    out.extend(IO_METHODS.iter().map(|&(path, reason)| Ban {
        path,
        reason,
        allow_invalid: false,
    }));
    out
}

/// All banned types.
pub(crate) fn types() -> Vec<Ban> {
    vec![
        Ban {
            path: "std::collections::HashMap",
            reason: HASH,
            allow_invalid: false,
        },
        Ban {
            path: "std::collections::HashSet",
            reason: HASH,
            allow_invalid: false,
        },
        Ban {
            path: "std::collections::hash_map::RandomState",
            reason: HASH,
            allow_invalid: false,
        },
        Ban {
            path: "hashbrown::HashMap",
            reason: HASH,
            allow_invalid: true,
        },
        Ban {
            path: "hashbrown::HashSet",
            reason: HASH,
            allow_invalid: true,
        },
        Ban {
            path: "ahash::RandomState",
            reason: HASH,
            allow_invalid: true,
        },
        Ban {
            path: "std::fs::File",
            reason: FS,
            allow_invalid: false,
        },
        Ban {
            path: "std::fs::OpenOptions",
            reason: FS,
            allow_invalid: false,
        },
    ]
}

fn entry(b: &Ban) -> String {
    if b.allow_invalid {
        format!(
            "  {{ path = \"{}\", reason = \"{}\", allow-invalid = true }},\n",
            b.path, b.reason
        )
    } else {
        format!(
            "  {{ path = \"{}\", reason = \"{}\" }},\n",
            b.path, b.reason
        )
    }
}

/// Renders the full `clippy.toml`.
pub(crate) fn render() -> String {
    let mut s = String::from(
        "# GENERATED by `cargo xtask gen-clippy-toml` from xtask/src/bans.rs. Do not edit.\n\
         # A crate-local clippy.toml would replace this file, so there is only this one.\n\n\
         allow-unwrap-in-tests = true\nallow-expect-in-tests = true\nallow-panic-in-tests = true\n\n\
         disallowed-methods = [\n",
    );
    for b in methods() {
        s.push_str(&entry(&b));
    }
    s.push_str("]\n\ndisallowed-types = [\n");
    for b in types() {
        s.push_str(&entry(&b));
    }
    s.push_str("]\n");
    s
}

/// Writes `clippy.toml`, or with `check` fails if it differs.
pub(crate) fn gen_clippy_toml(check: bool) -> Result<(), String> {
    let path = util::root().join("clippy.toml");
    let want = render();
    if check {
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        if have != want {
            return Err("clippy.toml is out of date: run `cargo xtask gen-clippy-toml`".into());
        }
        util::print("clippy.toml is up to date");
        return Ok(());
    }
    std::fs::write(&path, want).map_err(|e| format!("writing {}: {e}", path.display()))?;
    util::print(&format!("wrote {}", path.display()));
    Ok(())
}
