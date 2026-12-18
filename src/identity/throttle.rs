//! Limits on failed password sign-ins (I3 in okf/architecture/identity.md).

use crate::identity::account::normalize_email;
use laravel::rate_limit::Limit;

/// The window of a [`Throttle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// One minute.
    Minute,
    /// One hour.
    Hour,
}

/// One limit on failed password sign-ins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Throttle {
    /// The counter's key.
    pub key: String,
    /// Failed attempts allowed in the window.
    pub max_failures: u32,
    /// The window.
    pub window: Window,
}

/// The limits on failed password sign-ins for one address and client IP.
///
/// * address and IP: 5 a minute, against guessing one password;
/// * IP: 50 a minute, against trying many addresses from one client;
/// * address: 20 an hour, against guessing from many clients.
///
/// The address is compared without case and surrounding spaces, so
/// `A@x` and ` a@x` share their counters.
#[must_use]
pub fn sign_in_throttles(email: &str, ip: &str) -> [Throttle; 3] {
    let email = normalize_email(email);
    [
        Throttle {
            key: format!("login:pair:{email}|{ip}"),
            max_failures: 5,
            window: Window::Minute,
        },
        Throttle {
            key: format!("login:ip:{ip}"),
            max_failures: 50,
            window: Window::Minute,
        },
        Throttle {
            key: format!("login:email:{email}"),
            max_failures: 20,
            window: Window::Hour,
        },
    ]
}

impl Throttle {
    /// The limit in the form of Laravel's rate limiter.
    pub const fn limit(&self) -> Limit {
        match self.window {
            Window::Minute => Limit::per_minute(self.max_failures),
            Window::Hour => Limit::per_hour(self.max_failures),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttles_cover_the_pair_the_ip_and_the_address() {
        let [pair, ip, email] = sign_in_throttles(" A@Example.test ", "10.0.0.1");
        assert_eq!(
            pair,
            Throttle {
                key: "login:pair:a@example.test|10.0.0.1".into(),
                max_failures: 5,
                window: Window::Minute
            }
        );
        assert_eq!(
            ip,
            Throttle {
                key: "login:ip:10.0.0.1".into(),
                max_failures: 50,
                window: Window::Minute
            }
        );
        assert_eq!(
            email,
            Throttle {
                key: "login:email:a@example.test".into(),
                max_failures: 20,
                window: Window::Hour
            }
        );
    }

    #[test]
    fn limits_follow_the_window() {
        let [pair, _, email] = sign_in_throttles("a@example.test", "10.0.0.1");
        assert_eq!(pair.limit(), Limit::per_minute(5));
        assert_eq!(email.limit(), Limit::per_hour(20));
    }

    /// Rust files of the workspace's own code: `src/` and `crates/`.
    fn workspace_sources() -> Vec<std::path::PathBuf> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut pending = vec![root.join("src"), root.join("crates")];
        let mut files = Vec::new();
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).expect("readable source directory").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_none_or(|name| name != "target") {
                        pending.push(path);
                    }
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    files.push(path);
                }
            }
        }
        files
    }

    /// The places in `code` that use the rate limiter's read-only check or
    /// its unconditional count, by path or by import.
    fn split_limit_uses(code: &str) -> Vec<String> {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let module = concat!("rate", "_limit::");
        let mut found = Vec::new();
        for (at, _) in code.match_indices(module) {
            let rest = &code[at + module.len()..];
            for name in ["check", "hit"] {
                if rest
                    .strip_prefix(name)
                    .is_some_and(|after| after.starts_with(['(', ';', ',', '}', ':']))
                {
                    found.push(format!("{module}{name}"));
                }
            }
            if let Some(group) = rest.strip_prefix('{').and_then(|group| group.split('}').next()) {
                for name in group.split(',') {
                    if matches!(name, "check" | "hit") || name.starts_with("checkas") || name.starts_with("hitas") {
                        found.push(format!("{module}{{{name}}}"));
                    }
                }
            }
        }
        found
    }

    #[test]
    fn the_class_check_finds_every_spelling() {
        let calls = concat!("rate", "_limit::check(&k, l); rate", "_limit :: hit (&k, l);");
        assert_eq!(split_limit_uses(calls).len(), 2);
        let import = concat!("use laravel::rate", "_limit::{self, Limit, check as c, hit};");
        assert_eq!(split_limit_uses(import).len(), 2);
        let atomic = concat!(
            "rate",
            "_limit::attempt(&k, l); rate",
            "_limit::clear(&k); rate",
            "_limit::checked_key"
        );
        assert!(split_limit_uses(atomic).is_empty());
    }

    /// No limit in the workspace is read first and counted after (#599,
    /// the class of #659): N parallel requests all pass a read-only check
    /// before any of them counts. Count with `limits::reserve` (or
    /// `rate_limit::attempt`) before the work and give back or clear on success.
    #[test]
    fn no_limit_is_checked_and_counted_apart() {
        let found: Vec<String> = workspace_sources()
            .into_iter()
            .flat_map(|path| {
                let code = std::fs::read_to_string(&path).expect("readable source file");
                split_limit_uses(&code)
                    .into_iter()
                    .map(move |hit| format!("{}: {hit}", path.display()))
            })
            .collect();
        assert!(
            found.is_empty(),
            "count before the work with crate::http::limits::reserve or rate_limit::attempt instead of:\n{}",
            found.join("\n")
        );
    }
}
