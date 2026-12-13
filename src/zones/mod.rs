//! The application side of the two zones N and V3 (SEC-02 to SEC-04,
//! `okf/architecture/zones.md`): the zone of this build, its checked
//! settings, the network filter and the second factor of zone V3, and the
//! props the shell shows (zone band, link to the other zone). The rules
//! are `ulb_core::zone`.

mod classes;
mod console;
mod factor;
mod middleware;
pub mod n_api;

use laravel::config::Section;
use ulb_core::Zone;
use ulb_core::zone::{self as rules, ZoneSettings};

pub use factor::{SESSION_KEY, WRONG, ZoneSecondFactor, enrol};
pub use middleware::{second_factor, zone_networks};

use crate::roles::PermissionEntry;

/// The zone of this build: V3 with the cargo feature `zone-v3`, else N.
/// Never a setting, so a configuration error cannot switch it.
pub const ZONE: Zone = if cfg!(feature = "zone-v3") { Zone::V3 } else { Zone::N };

/// The zone settings as read from the environment; checked by
/// [`settings`] (`ulb_core::zone::check_settings`).
#[derive(Debug, Clone, Section)]
pub struct Zones {
    /// Zone V3: networks admitted, such as `10.20.0.0/16, 192.0.2.7`.
    #[env("ZONE_V3_ALLOWED_IPS")]
    pub allowed_ips: Option<String>,
    /// Zone V3: browser address of zone N (links back; N's API unless
    /// `ZONE_N_API_URL` is set).
    #[env("ZONE_N_URL")]
    pub n_url: Option<String>,
    /// Zone V3: address of N's API for V3's server, when it differs from
    /// the browser address (#213).
    #[env("ZONE_N_API_URL")]
    pub n_api_url: Option<String>,
    /// Zone V3: file with the read-only token for N's API (#159).
    #[env("ZONE_N_API_TOKEN_FILE")]
    pub n_api_token_file: Option<String>,
    /// Zone N: browser address of zone V3 for the menu entry.
    #[env("ZONE_V3_URL")]
    pub v3_url: Option<String>,
    /// Both zones: addresses of the reverse proxies whose
    /// `X-Forwarded-For` counts, such as `172.30.230.10`.
    #[env("TRUSTED_PROXIES")]
    pub trusted_proxies: Option<String>,
}

impl Zones {
    fn value(&self, name: &str) -> Option<String> {
        match name {
            rules::ALLOWED_IPS => self.allowed_ips.clone(),
            rules::N_URL => self.n_url.clone(),
            rules::N_API_URL => self.n_api_url.clone(),
            rules::N_API_TOKEN_FILE => self.n_api_token_file.clone(),
            rules::V3_URL => self.v3_url.clone(),
            rules::TRUSTED_PROXIES => self.trusted_proxies.clone(),
            _ => None,
        }
    }

    /// The settings of `zone`, checked.
    ///
    /// # Errors
    ///
    /// Every problem, one per line.
    pub fn check(&self, zone: Zone) -> Result<ZoneSettings, String> {
        rules::check_settings(zone, |name| self.value(name))
            .map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))
    }
}

/// The checked settings of this build's zone. The start already stopped on
/// invalid settings (`src/app.rs`), so an error here is a server error.
///
/// # Errors
///
/// `500` with the problems.
pub fn settings() -> laravel::Result<ZoneSettings> {
    laravel::config()
        .section::<Zones>()
        .check(ZONE)
        .map_err(|problems| laravel::abort_with(500, problems))
}

/// The addresses for the framework's trusted proxies: exactly
/// `TRUSTED_PROXIES`, empty when not set. The app always passes this list,
/// so an empty one also overrides the framework's "trust every caller" on
/// Laravel Cloud (#160, Z11). Invalid settings already stopped the start in
/// `src/app.rs`; here they give an empty list.
#[must_use]
pub fn trusted_proxies(config: &laravel::config::Config) -> Vec<String> {
    config
        .section::<Zones>()
        .check(ZONE)
        .map(|settings| settings.proxies.iter().map(ToString::to_string).collect())
        .unwrap_or_default()
}

inventory::submit! {
    PermissionEntry {
        key: rules::ENTER_V3,
        root_only: true,
        description: "Enter zone V3 (personnel and other protected data); in zone N it shows the menu entry to zone V3.",
    }
}

// Data access by confidentiality class (#367, `okf/architecture/data-access.md`):
// the keys of the clearances; the rules are `ulb_core::zone::data_access`.
inventory::submit! {
    PermissionEntry {
        key: rules::data_access::READ_V2,
        root_only: false,
        description: "Read V2 data of the services of the unit and the units below it, such as their metrics (BI).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: rules::data_access::READ_V3,
        root_only: false,
        description: "Read V3 data of the services of the unit and the units below it; includes V2. Only zone V3 shows V3 data.",
    }
}

inventory::submit! {
    PermissionEntry {
        key: rules::data_access::CONNECTIONS_CLEAR,
        root_only: true,
        description: "Set the class an external connection is cleared for; raising it also needs a second person.",
    }
}

/// Whether `user_id` may enter zone V3 by the role assignments of this
/// zone's own database (`ulb_core::zone::may_enter_v3`). In zone N it
/// decides who sees the menu entry; zone V3 checks it on every request.
///
/// # Errors
///
/// A database error.
pub async fn may_enter(user_id: u64) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    Ok(rules::may_enter_v3(&actor, &tree))
}

/// The shell's props: `zone` (`"n"` or `"v3"`; V3 shows the band) and
/// `zoneLink`, the address of the other zone: in zone N for a signed-in
/// person who `may_enter` zone V3, in zone V3 for every signed-in person;
/// `null` otherwise.
#[must_use]
pub fn props(settings: &ZoneSettings, signed_in: bool, may_enter: bool) -> serde_json::Value {
    let link = match settings.zone {
        Zone::N => settings.v3_url.as_ref().filter(|_| signed_in && may_enter),
        Zone::V3 => settings.n_url.as_ref().filter(|_| signed_in),
    };
    serde_json::json!({
        "zone": settings.zone.to_string().to_lowercase(),
        "zoneLink": link,
    })
}

/// Whether the shell needs [`may_enter`] for a signed-in person: only zone
/// N with a configured link asks, so other pages cost no query.
#[must_use]
pub fn link_needs_right(settings: &ZoneSettings) -> bool {
    settings.zone == Zone::N && settings.v3_url.is_some()
}

#[cfg(test)]
mod tests {
    use ulb_core::Zone;

    use super::{Zones, link_needs_right, props};

    fn zones() -> Zones {
        Zones {
            allowed_ips: Some("10.0.0.0/8".into()),
            n_url: Some("https://n.example.test".into()),
            n_api_url: None,
            n_api_token_file: Some("/run/secrets/n".into()),
            v3_url: None,
            trusted_proxies: None,
        }
    }

    #[test]
    fn every_setting_is_read_from_its_variable() {
        let settings = zones().check(Zone::V3).unwrap_or_else(|problems| panic!("{problems}"));
        assert_eq!(settings.n_url.as_deref(), Some("https://n.example.test"));
        let own_api = Zones {
            n_api_url: Some("http://10.0.0.1:8000".into()),
            ..zones()
        };
        let own_api = own_api.check(Zone::V3).unwrap_or_else(|problems| panic!("{problems}"));
        assert_eq!(own_api.n_api_url.as_deref(), Some("http://10.0.0.1:8000"));
        assert_eq!(settings.n_api_token_file.as_deref(), Some("/run/secrets/n"));
        let n = Zones {
            allowed_ips: None,
            n_url: None,
            n_api_url: None,
            n_api_token_file: None,
            v3_url: Some("https://v3.example.test".into()),
            trusted_proxies: Some("192.0.2.9".into()),
        };
        let n = n.check(Zone::N).unwrap_or_else(|problems| panic!("{problems}"));
        assert_eq!(n.v3_url.as_deref(), Some("https://v3.example.test"));
        assert_eq!(n.proxies, vec![std::net::IpAddr::from([192, 0, 2, 9])]);
        assert_eq!(
            zones().check(Zone::N).err().unwrap_or_default().lines().count(),
            3,
            "three V3 settings in zone N"
        );
    }

    #[test]
    fn props_name_the_zone_and_the_link_for_the_user() {
        let n = Zones {
            allowed_ips: None,
            n_url: None,
            n_api_url: None,
            n_api_token_file: None,
            v3_url: Some("https://v3.example.test".into()),
            trusted_proxies: None,
        }
        .check(Zone::N)
        .unwrap_or_else(|problems| panic!("{problems}"));
        assert_eq!(
            props(&n, true, true),
            serde_json::json!({ "zone": "n", "zoneLink": "https://v3.example.test" })
        );
        assert_eq!(props(&n, true, false)["zoneLink"], serde_json::Value::Null);
        assert_eq!(props(&n, false, true)["zoneLink"], serde_json::Value::Null);
        assert!(link_needs_right(&n));
        let v3 = zones().check(Zone::V3).unwrap_or_else(|problems| panic!("{problems}"));
        assert_eq!(
            props(&v3, true, false),
            serde_json::json!({ "zone": "v3", "zoneLink": "https://n.example.test" })
        );
        assert_eq!(props(&v3, false, true)["zoneLink"], serde_json::Value::Null);
        assert!(!link_needs_right(&v3));
        let n_without_link = Zones {
            allowed_ips: None,
            n_url: None,
            n_api_url: None,
            n_api_token_file: None,
            v3_url: None,
            trusted_proxies: None,
        }
        .check(Zone::N)
        .unwrap_or_else(|problems| panic!("{problems}"));
        assert!(!link_needs_right(&n_without_link));
    }
}
