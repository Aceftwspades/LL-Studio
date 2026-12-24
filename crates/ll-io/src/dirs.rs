//! Where LL Studio keeps the user's files on each system: one rule for the
//! app and the command line.
//!
//! | | Windows | macOS | Linux and others |
//! |---|---|---|---|
//! | profiles | `%APPDATA%\LL Studio\profiles` | `~/Library/Application Support/LL Studio/profiles` | `$XDG_CONFIG_HOME/ll-studio/profiles` (`~/.config/…`) |
//! | recovery | `%APPDATA%\LL Studio\recovery` | `~/Library/Application Support/LL Studio/recovery` | `$XDG_DATA_HOME/ll-studio/recovery` (`~/.local/share/…`) |
//! | pictures | `%LOCALAPPDATA%\LL Studio\pictures` | `~/Library/Caches/LL Studio/pictures` | `$XDG_CACHE_HOME/ll-studio/pictures` (`~/.cache/…`) |
//!
//! The pictures ([`crate::shelf`]) can be thrown away at any time: they're
//! made again. They're where each system expects such files, so backups
//! leave them out.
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

/// The user's folder for `kind` (`profiles`, `recovery`, `pictures`, …) on
/// `sys`, from the environment `env` gives.
#[must_use]
pub fn user_dir(kind: &str, sys: System, env: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if kind == "profiles"
        && let Some(d) = env("LL_STUDIO_PROFILES")
    {
        return Some(d);
    }
    let spare = kind == "pictures";
    match sys {
        System::Windows => {
            let base = if spare { "LOCALAPPDATA" } else { "APPDATA" };
            env(base).map(|a| a.join("LL Studio").join(kind))
        }
        System::Mac => {
            let place = if spare {
                "Caches"
            } else {
                "Application Support"
            };
            env("HOME").map(|h| h.join("Library").join(place).join("LL Studio").join(kind))
        }
        System::Other => {
            let (var, rel) = match kind {
                "profiles" => ("XDG_CONFIG_HOME", ".config"),
                "pictures" => ("XDG_CACHE_HOME", ".cache"),
                _ => ("XDG_DATA_HOME", ".local/share"),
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
            "LOCALAPPDATA" => Some(PathBuf::from("C:/Users/maker/AppData/Local")),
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
        // What can be made again is kept where backups don't look.
        for (sys, dir) in [
            (
                System::Mac,
                "/Users/maker/Library/Caches/LL Studio/pictures",
            ),
            (
                System::Windows,
                "C:/Users/maker/AppData/Local/LL Studio/pictures",
            ),
            (System::Other, "/Users/maker/.cache/ll-studio/pictures"),
        ] {
            assert_eq!(user_dir("pictures", sys, &env), Some(PathBuf::from(dir)));
        }
        let over = |k: &str| (k == "LL_STUDIO_PROFILES").then(|| PathBuf::from("/tmp/p"));
        assert_eq!(
            user_dir("profiles", System::Mac, &over),
            Some(PathBuf::from("/tmp/p"))
        );
        assert_eq!(user_dir("profiles", System::Mac, &|_| None), None);
    }
}
