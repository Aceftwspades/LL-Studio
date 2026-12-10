//! Where LL Studio keeps the user's files on each system: one rule for the
//! app and the command line.
//!
//! | | Windows | macOS | Linux and others |
//! |---|---|---|---|
//! | profiles | `%APPDATA%\LL Studio\profiles` | `~/Library/Application Support/LL Studio/profiles` | `$XDG_CONFIG_HOME/ll-studio/profiles` (`~/.config/…`) |
//! | recovery | `%APPDATA%\LL Studio\recovery` | `~/Library/Application Support/LL Studio/recovery` | `$XDG_DATA_HOME/ll-studio/recovery` (`~/.local/share/…`) |
//!
//! `LL_STUDIO_PROFILES` overrides the profile folder anywhere.

use std::path::PathBuf;

/// A system, for the folder rules (the running one by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Windows.
    Windows,
    /// macOS.
    Mac,
    /// Linux and other Unix.
    Other,
}

impl System {
    /// The system this was built for.
    #[must_use]
    pub const fn this() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// The user's folder for `kind` (`profiles` or `recovery`) on `sys`, from
/// the environment `env` gives.
#[must_use]
pub fn user_dir(kind: &str, sys: System, env: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if kind == "profiles"
        && let Some(d) = env("LL_STUDIO_PROFILES")
    {
        return Some(d);
    }
    match sys {
        System::Windows => env("APPDATA").map(|a| a.join("LL Studio").join(kind)),
        System::Mac => env("HOME").map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("LL Studio")
                .join(kind)
        }),
        System::Other => {
            let (var, rel) = if kind == "profiles" {
                ("XDG_CONFIG_HOME", ".config")
            } else {
                ("XDG_DATA_HOME", ".local/share")
            };
            let base = env(var).or_else(|| env("HOME").map(|h| h.join(rel)))?;
            Some(base.join("ll-studio").join(kind))
        }
    }
}

/// [`user_dir`] on this system, from this process's environment.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "ll-io may read the environment (ARCHITECTURE §1): the user's home and config folders"
)]
pub fn this_user_dir(kind: &str) -> Option<PathBuf> {
    user_dir(kind, System::this(), &|k| {
        std::env::var_os(k).map(PathBuf::from)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_keeps_profiles_where_its_users_look() {
        let env = |k: &str| match k {
            "HOME" => Some(PathBuf::from("/Users/maker")),
            "APPDATA" => Some(PathBuf::from("C:/Users/maker/AppData/Roaming")),
            _ => None,
        };
        assert_eq!(
            user_dir("profiles", System::Mac, &env),
            Some(PathBuf::from(
                "/Users/maker/Library/Application Support/LL Studio/profiles"
            ))
        );
        assert_eq!(
            user_dir("recovery", System::Windows, &env),
            Some(PathBuf::from(
                "C:/Users/maker/AppData/Roaming/LL Studio/recovery"
            ))
        );
        assert_eq!(
            user_dir("recovery", System::Other, &env),
            Some(PathBuf::from(
                "/Users/maker/.local/share/ll-studio/recovery"
            ))
        );
        let over = |k: &str| (k == "LL_STUDIO_PROFILES").then(|| PathBuf::from("/tmp/p"));
        assert_eq!(
            user_dir("profiles", System::Mac, &over),
            Some(PathBuf::from("/tmp/p"))
        );
        assert_eq!(user_dir("profiles", System::Mac, &|_| None), None);
    }
}
