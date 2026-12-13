//! The two zones N and V3 (SEC-02 to SEC-04, `okf/architecture/zones.md`),
//! free of the web framework:
//!
//! * [`IpRanges`]: the networks zone V3 admits (SEC-03);
//! * [`check_settings`]: which setting belongs to which zone; a setting of
//!   the other zone, or a missing one, stops the start, so zone N holds no
//!   V3 credential and zone V3 never runs open; the trusted proxies of both
//!   zones are single addresses, never networks (Z11);
//! * [`Secret`], [`verify`]: the second factor, a time-based one-time
//!   password (RFC 6238) asked once per session in zone V3;
//! * [`access`]: what a request gets in a zone, from these facts;
//! * [`reader`]: zone V3's read-only account on zone N's API (#159);
//! * [`data_access`]: the data class of a service decides connections and
//!   BI display (#367).
//!
//! The zone itself comes from the build (cargo feature `zone-v3` of the
//! application), never from a setting.

use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;

use crate::class::Zone;
use crate::org::OrgTree;
use crate::org::roles::Actor;

#[path = "zone_reader.rs"]
pub mod reader;

#[path = "data_access.rs"]
pub mod data_access;

// ---------------------------------------------------------------------------
// IP ranges

/// One network in CIDR form, such as `10.20.0.0/16`; a bare address is one
/// host (`/32`, `/128`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpRange {
    network: IpAddr,
    prefix: u8,
}

/// Why a range is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RangeError {
    /// Not an address, or not `address/prefix`.
    #[error("`{0}` is not an IP address or network")]
    Invalid(String),
    /// The prefix is longer than the address.
    #[error("`{0}` has a prefix longer than its address")]
    PrefixTooLong(String),
    /// Bits after the prefix are set, as in `10.0.0.1/8`: likely a typo.
    #[error("`{0}` has host bits after its prefix; write the network address")]
    HostBits(String),
}

/// An address as 128 bits; IPv4 addresses mapped into IPv6 count as IPv4.
fn bits(address: IpAddr) -> (bool, u128) {
    match address {
        IpAddr::V4(v4) => (true, u128::from(u32::from(v4))),
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map_or((false, u128::from(v6)), |v4| (true, u128::from(u32::from(v4)))),
    }
}

/// The mask of the first `prefix` bits of an address `width` bits long.
fn mask(prefix: u8, width: u8) -> u128 {
    if prefix == 0 {
        0
    } else {
        (u128::MAX << (128 - u32::from(prefix))) >> (128 - u32::from(width))
    }
}

const fn width(v4: bool) -> u8 {
    if v4 { 32 } else { 128 }
}

impl FromStr for IpRange {
    type Err = RangeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || RangeError::Invalid(text.to_owned());
        let (address, prefix) = match text.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text, None),
        };
        let network: IpAddr = address.parse().map_err(|_| invalid())?;
        let (v4, value) = bits(network);
        let width = width(v4);
        let prefix = match prefix {
            Some(prefix) if !prefix.is_empty() && prefix.bytes().all(|byte| byte.is_ascii_digit()) => prefix
                .parse::<u8>()
                .map_err(|_| RangeError::PrefixTooLong(text.to_owned()))?,
            Some(_) => return Err(invalid()),
            None => width,
        };
        if prefix > width {
            return Err(RangeError::PrefixTooLong(text.to_owned()));
        }
        if value & !mask(prefix, width) != 0 {
            return Err(RangeError::HostBits(text.to_owned()));
        }
        Ok(Self { network, prefix })
    }
}

impl IpRange {
    /// Whether `address` lies in this network. IPv4 and IPv6 never match
    /// each other, except IPv4 addresses mapped into IPv6.
    #[must_use]
    pub fn contains(self, address: IpAddr) -> bool {
        let (v4, value) = bits(self.network);
        let (other_v4, other) = bits(address);
        let mask = mask(self.prefix, width(v4));
        v4 == other_v4 && value & mask == other & mask
    }

    /// Whether the range admits every address (`/0`).
    #[must_use]
    pub const fn is_everything(self) -> bool {
        self.prefix == 0
    }
}

impl fmt::Display for IpRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (v4, _) = bits(self.network);
        write!(
            formatter,
            "{}/{}",
            self.network,
            if v4 { self.prefix.min(32) } else { self.prefix }
        )
    }
}

/// A list of networks, written separated by commas or spaces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpRanges(Vec<IpRange>);

impl IpRanges {
    /// Reads `10.0.0.0/8, 192.0.2.7 2001:db8::/32`.
    ///
    /// # Errors
    ///
    /// Every refused entry.
    pub fn parse(text: &str) -> Result<Self, Vec<RangeError>> {
        let mut ranges = Vec::new();
        let mut errors = Vec::new();
        for entry in text.split([',', ' ', '\t', '\n']).filter(|entry| !entry.is_empty()) {
            match entry.parse() {
                Ok(range) => ranges.push(range),
                Err(error) => errors.push(error),
            }
        }
        if errors.is_empty() {
            Ok(Self(ranges))
        } else {
            Err(errors)
        }
    }

    /// Whether any range contains `address`. An empty list contains nothing.
    #[must_use]
    pub fn contains(&self, address: IpAddr) -> bool {
        self.0.iter().any(|range| range.contains(address))
    }

    /// The ranges.
    #[must_use]
    pub fn ranges(&self) -> &[IpRange] {
        &self.0
    }
}

// ---------------------------------------------------------------------------
// Settings

/// IP networks admitted to zone V3; required there (SEC-03).
pub const ALLOWED_IPS: &str = "ZONE_V3_ALLOWED_IPS";
/// Browser address of zone N in zone V3: the link back, and N's API unless
/// [`N_API_URL`] is set.
pub const N_URL: &str = "ZONE_N_URL";
/// Address at which zone V3's server reaches N's API, when it differs from
/// the browser address [`N_URL`] (#213): in Compose the gateway of the V3
/// network, in production an internal name. Optional; default `ZONE_N_URL`.
pub const N_API_URL: &str = "ZONE_N_API_URL";
/// File with zone V3's read-only token for N's API ([`reader`], #159).
pub const N_API_TOKEN_FILE: &str = "ZONE_N_API_TOKEN_FILE";
/// Browser address of zone V3 for the menu entry in zone N; N never calls it.
pub const V3_URL: &str = "ZONE_V3_URL";

/// The reverse proxies whose `X-Forwarded-For` the application believes,
/// in both zones: exactly their addresses, never a network or `*` (Z11).
/// Not set: no proxy is trusted, the client is the connected peer.
pub const TRUSTED_PROXIES: &str = "TRUSTED_PROXIES";

/// Every zone setting, the zone it belongs to, and whether that zone needs it.
pub const SETTINGS: [(&str, Zone, bool); 5] = [
    (ALLOWED_IPS, Zone::V3, true),
    (N_URL, Zone::V3, true),
    (N_API_URL, Zone::V3, false),
    (N_API_TOKEN_FILE, Zone::V3, true),
    (V3_URL, Zone::N, false),
];

/// Why the zone settings stop the start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingError {
    /// A setting the zone needs is missing or empty.
    #[error("zone {zone} needs `{name}`")]
    Missing {
        /// The setting.
        name: &'static str,
        /// The zone.
        zone: Zone,
    },
    /// A setting of the other zone is set: N holds no V3 setting, V3 no
    /// N setting, so one environment file cannot serve both.
    #[error("`{name}` belongs to zone {belongs_to}, not to zone {zone}")]
    OtherZone {
        /// The setting.
        name: &'static str,
        /// The zone it belongs to.
        belongs_to: Zone,
        /// The zone of this build.
        zone: Zone,
    },
    /// An entry of the allowed networks is refused.
    #[error("`{ALLOWED_IPS}`: {0}")]
    Range(RangeError),
    /// The allowed networks admit everyone.
    #[error("`{ALLOWED_IPS}` admits every address (`{0}`); name the networks of zone V3")]
    Everything(String),
    /// An address is neither `https://` nor plain `http://` on the own host,
    /// or carries a user, a query or a fragment.
    #[error("`{0}` must be an https:// address (http:// only for localhost) without user, query or fragment")]
    Url(&'static str),
    /// The server-side address of N's API is neither `https://` nor plain
    /// `http://` on the own host or a private address, or carries a user, a
    /// query or a fragment.
    #[error(
        "`{0}` must be an https:// address (http:// only for localhost or a private IP address) without user, query or fragment"
    )]
    InternalUrl(&'static str),
    /// A trusted proxy is not one single address: a network, `*` or an
    /// unspecified address would let any client in it forge its address.
    #[error("`{TRUSTED_PROXIES}`: `{0}` is not one address; name exactly the proxy, no network and no `*`")]
    Proxy(String),
    /// A trusted proxy lies in the allowed networks of zone V3. A request
    /// that reaches the application without `X-Forwarded-For` counts as
    /// coming from the proxy, so a proxy that drops the header would admit
    /// everyone; outside the networks it fails closed.
    #[error("`{TRUSTED_PROXIES}`: the proxy `{0}` lies in `{ALLOWED_IPS}`; admit the clients' networks, not the proxy")]
    ProxyAdmitted(IpAddr),
}

/// The checked settings of one zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneSettings {
    /// The zone of this build.
    pub zone: Zone,
    /// Networks admitted to zone V3; empty in zone N, which admits all.
    pub allowed: IpRanges,
    /// Zone V3: browser address of zone N.
    pub n_url: Option<String>,
    /// Zone V3: base of the calls to N's API: `ZONE_N_API_URL`, else
    /// `ZONE_N_URL` (#213).
    pub n_api_url: Option<String>,
    /// Zone V3: file with the read-only token for N's API.
    pub n_api_token_file: Option<String>,
    /// Zone N: browser address of zone V3 for the menu entry.
    pub v3_url: Option<String>,
    /// Both zones: the addresses of the trusted reverse proxies.
    pub proxies: Vec<IpAddr>,
}

/// Reads [`TRUSTED_PROXIES`]: single addresses separated by commas or
/// spaces. An IPv4 address written as IPv6 (`::ffff:192.0.2.1`) counts as
/// IPv4, as the framework compares it.
///
/// # Errors
///
/// Every entry that is not one specified address.
pub fn parse_proxies(text: &str) -> Result<Vec<IpAddr>, Vec<SettingError>> {
    let mut proxies = Vec::new();
    let mut errors = Vec::new();
    for entry in text.split([',', ' ', '\t', '\n']).filter(|entry| !entry.is_empty()) {
        match IpAddr::from_str(entry).map(|address| address.to_canonical()) {
            Ok(address) if !address.is_unspecified() => proxies.push(address),
            _ => errors.push(SettingError::Proxy(entry.to_owned())),
        }
    }
    if errors.is_empty() { Ok(proxies) } else { Err(errors) }
}

/// The allowed networks of `text`, none when not set; problems go to `errors`.
fn checked_ranges(text: Option<&str>, errors: &mut Vec<SettingError>) -> IpRanges {
    match text.map(IpRanges::parse) {
        None => IpRanges::default(),
        Some(Err(refused)) => {
            errors.extend(refused.into_iter().map(SettingError::Range));
            IpRanges::default()
        }
        Some(Ok(ranges)) => {
            if let Some(everything) = ranges.ranges().iter().find(|range| range.is_everything()) {
                errors.push(SettingError::Everything(everything.to_string()));
            }
            ranges
        }
    }
}

/// The trusted proxies of `text`, none when not set; problems go to `errors`.
fn checked_proxies(text: Option<&str>, allowed: &IpRanges, errors: &mut Vec<SettingError>) -> Vec<IpAddr> {
    let proxies = text.map_or_else(Vec::new, |text| {
        parse_proxies(text).unwrap_or_else(|refused| {
            errors.extend(refused);
            Vec::new()
        })
    });
    errors.extend(
        proxies
            .iter()
            .filter(|proxy| allowed.contains(**proxy))
            .map(|proxy| SettingError::ProxyAdmitted(*proxy)),
    );
    proxies
}

/// Whether `url` is `https://` (or `http://` on localhost) without a user,
/// a query or a fragment.
#[must_use]
pub fn is_plain_url(url: &str) -> bool {
    checked_url(url, is_local_host)
}

/// Whether `url` is `https://`, or `http://` on localhost or a private IP
/// address (IPv4 RFC 1918, IPv6 unique local `fc00::/7`), without a user,
/// a query or a fragment: the address a server reaches inside its own
/// network, never one a browser is sent to (#213).
#[must_use]
pub fn is_internal_url(url: &str) -> bool {
    checked_url(url, |host| is_local_host(host) || is_private_address(host))
}

fn is_local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Whether `host` is a private IP address literal; a name never is.
fn is_private_address(host: &str) -> bool {
    match host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        Some(v6) => v6
            .parse::<std::net::Ipv6Addr>()
            .is_ok_and(|address| address.segments()[0] & 0xfe00 == 0xfc00),
        None => host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|address| address.is_private()),
    }
}

/// `url` is `https://`, or `http://` with a host `http_host` accepts, and
/// has no user, query, fragment or blank.
fn checked_url(url: &str, http_host: impl Fn(&str) -> bool) -> bool {
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else if let Some(rest) = url.strip_prefix("http://") {
        let host_end = if rest.starts_with('[') {
            rest.find(']').map_or(rest.len(), |end| end + 1)
        } else {
            rest.find([':', '/']).unwrap_or(rest.len())
        };
        if !http_host(&rest[..host_end]) {
            return false;
        }
        rest
    } else {
        return false;
    };
    let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
    !authority.is_empty()
        && !authority.contains('@')
        && !rest.contains(['?', '#'])
        && !url.contains(char::is_whitespace)
}

/// Checks the zone settings of a build for `zone`. `value` returns a
/// setting; an empty or blank value counts as not set.
///
/// # Errors
///
/// Every problem; the application stops the start on any.
pub fn check_settings(zone: Zone, value: impl Fn(&str) -> Option<String>) -> Result<ZoneSettings, Vec<SettingError>> {
    let mut errors = Vec::new();
    let mut get = |name: &'static str| -> Option<String> {
        let found = value(name)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
        let (_, belongs_to, required) = SETTINGS.iter().copied().find(|(setting, ..)| *setting == name)?;
        if belongs_to != zone {
            if found.is_some() {
                errors.push(SettingError::OtherZone { name, belongs_to, zone });
            }
            return None;
        }
        if required && found.is_none() {
            errors.push(SettingError::Missing { name, zone });
        }
        found
    };
    let allowed = get(ALLOWED_IPS);
    let n_url = get(N_URL);
    let n_api_url = get(N_API_URL);
    let n_api_token_file = get(N_API_TOKEN_FILE);
    let v3_url = get(V3_URL);
    for (name, url) in [(N_URL, &n_url), (V3_URL, &v3_url)] {
        if url.as_deref().is_some_and(|url| !is_plain_url(url)) {
            errors.push(SettingError::Url(name));
        }
    }
    if n_api_url.as_deref().is_some_and(|url| !is_internal_url(url)) {
        errors.push(SettingError::InternalUrl(N_API_URL));
    }
    let allowed = checked_ranges(allowed.as_deref(), &mut errors);
    let proxies = checked_proxies(value(TRUSTED_PROXIES).as_deref(), &allowed, &mut errors);
    if errors.is_empty() {
        Ok(ZoneSettings {
            zone,
            allowed,
            n_api_url: n_api_url.or_else(|| n_url.clone()),
            n_url,
            n_api_token_file,
            v3_url,
            proxies,
        })
    } else {
        Err(errors)
    }
}

// ---------------------------------------------------------------------------
// Second factor: time-based one-time passwords (RFC 6238 over RFC 4226)

/// Digits of a code.
pub const DIGITS: u32 = 6;
/// Seconds per time step.
pub const PERIOD: u64 = 30;
/// Time steps accepted before and after the current one (clock drift).
pub const DRIFT: u64 = 1;
/// Shortest secret, in bytes (RFC 4226: at least 128 bits).
pub const MIN_SECRET: usize = 16;

/// A shared secret of the second factor. `Debug` does not show it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Vec<u8>);

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(..)")
    }
}

/// Why a secret or a code is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FactorError {
    /// The secret is shorter than [`MIN_SECRET`] bytes.
    #[error("the secret is shorter than 128 bits")]
    ShortSecret,
    /// The secret is not Base32 (RFC 4648, letters A to Z and digits 2 to 7).
    #[error("the secret is not Base32")]
    NotBase32,
    /// The code is not six digits.
    #[error("the code is not six digits")]
    Malformed,
    /// The code fits no time step near now.
    #[error("the code is wrong or expired")]
    Wrong,
    /// The code fits a time step that was already used.
    #[error("the code was already used")]
    Replayed,
}

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

impl Secret {
    /// A secret from random bytes.
    ///
    /// # Errors
    ///
    /// [`FactorError::ShortSecret`] below [`MIN_SECRET`] bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FactorError> {
        if bytes.len() < MIN_SECRET {
            return Err(FactorError::ShortSecret);
        }
        Ok(Self(bytes.to_vec()))
    }

    /// A secret from Base32 without padding; case, spaces and `=` are ignored.
    ///
    /// # Errors
    ///
    /// [`FactorError::NotBase32`] or [`FactorError::ShortSecret`].
    pub fn from_base32(text: &str) -> Result<Self, FactorError> {
        let mut bytes = Vec::new();
        let (mut buffer, mut count) = (0u32, 0u32);
        for byte in text.bytes().filter(|byte| !matches!(byte, b' ' | b'=')) {
            let value = BASE32
                .iter()
                .position(|letter| *letter == byte.to_ascii_uppercase())
                .ok_or(FactorError::NotBase32)?;
            // The low bits are zero after the shift, so `+` is an exact `|`.
            buffer = (buffer << 5) + u32::try_from(value).map_err(|_| FactorError::NotBase32)?;
            count += 5;
            if count >= 8 {
                count -= 8;
                bytes.push(u8::try_from((buffer >> count) & 0xff).map_err(|_| FactorError::NotBase32)?);
            }
        }
        Self::from_bytes(&bytes)
    }

    /// The secret in Base32 without padding, as authenticator apps read it.
    #[must_use]
    pub fn to_base32(&self) -> String {
        let mut text = String::new();
        let (mut buffer, mut count) = (0u32, 0u32);
        for byte in &self.0 {
            buffer = (buffer << 8) + u32::from(*byte);
            count += 8;
            while count >= 5 {
                count -= 5;
                text.push(char::from(BASE32[((buffer >> count) & 31) as usize]));
            }
        }
        if count > 0 {
            text.push(char::from(BASE32[((buffer << (5 - count)) & 31) as usize]));
        }
        text
    }

    /// The code of time step `step` (HOTP, RFC 4226 section 5.3).
    #[must_use]
    pub fn code(&self, step: u64) -> u32 {
        let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(&self.0)
            .unwrap_or_else(|_| unreachable!("HMAC takes any key length"));
        mac.update(&step.to_be_bytes());
        let digest = mac.finalize().into_bytes();
        let offset = usize::from(digest[digest.len() - 1] & 0x0f);
        let value = u32::from_be_bytes([
            digest[offset],
            digest[offset + 1],
            digest[offset + 2],
            digest[offset + 3],
        ]) & 0x7fff_ffff;
        value % 10u32.pow(DIGITS)
    }

    /// The `otpauth://` address an authenticator app reads (as a QR code or
    /// typed in); `issuer` and `account` are percent-encoded.
    #[must_use]
    pub fn otpauth_uri(&self, issuer: &str, account: &str) -> String {
        let issuer = percent_encode(issuer);
        format!(
            "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm=SHA1&digits={DIGITS}&period={PERIOD}",
            account = percent_encode(account),
            secret = self.to_base32(),
        )
    }
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'@') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The time step of a Unix time in seconds.
#[must_use]
pub const fn step_at(unix_seconds: u64) -> u64 {
    unix_seconds / PERIOD
}

/// Checks `input` against the steps around `unix_seconds`. A step at or
/// before `last_used` is refused, so a code works once (RFC 6238 section 5.2).
/// Spaces in the input are ignored.
///
/// # Errors
///
/// [`FactorError::Malformed`], [`FactorError::Wrong`] or
/// [`FactorError::Replayed`].
///
/// Returns the matched step, which the caller stores as `last_used`.
pub fn verify(secret: &Secret, input: &str, unix_seconds: u64, last_used: Option<u64>) -> Result<u64, FactorError> {
    let digits: String = input.chars().filter(|character| !character.is_whitespace()).collect();
    if digits.len() != DIGITS as usize || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(FactorError::Malformed);
    }
    let code: u32 = digits.parse().map_err(|_| FactorError::Malformed)?;
    let now = step_at(unix_seconds);
    let matched = (now.saturating_sub(DRIFT)..=now + DRIFT).find(|step| secret.code(*step) == code);
    match (matched, last_used) {
        (None, _) => Err(FactorError::Wrong),
        (Some(step), Some(last)) if step <= last => Err(FactorError::Replayed),
        (Some(step), _) => Ok(step),
    }
}

// ---------------------------------------------------------------------------
// Access per request

/// What kind of path a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    /// The health check `/up`: answers without data, for the orchestrator,
    /// whose probe comes from the host or the container itself.
    Health,
    /// Sign-in and sign-out, the built assets their pages need and the
    /// policy violation reports of those pages.
    SignIn,
    /// The second factor's own page.
    Factor,
    /// `/api/` and `/mcp`: machines get a status, not a page.
    Api,
    /// Every other page.
    Page,
}

/// Path of the second factor's page.
pub const FACTOR_PATH: &str = "/zone/second-factor";

impl PathKind {
    /// The kind of `path` (without query).
    #[must_use]
    pub fn of(path: &str) -> Self {
        let under = |prefix: &str| path == prefix || path.starts_with(&format!("{prefix}/"));
        if path == "/up" {
            Self::Health
        } else if under("/login")
            || under("/logout")
            || under("/auth/oidc")
            || under("/build")
            || path == "/favicon.ico"
            // The browser reports policy violations of the sign-in page too
            // (#272, `app::http::csp::REPORT_PATH`).
            || under("/csp-reports")
        {
            Self::SignIn
        } else if under(FACTOR_PATH) {
            Self::Factor
        } else if under("/api") || under("/mcp") {
            Self::Api
        } else {
            Self::Page
        }
    }
}

/// What a request gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// It goes on.
    Pass,
    /// `403`: outside the zone's networks, or a machine without the second factor.
    Refuse,
    /// Redirect to the second factor's page.
    AskFactor,
}

/// Who sends a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visitor {
    /// Nobody is signed in.
    Guest,
    /// A signed-in person without [`ENTER_V3`] ([`may_enter_v3`]).
    WithoutRight,
    /// A signed-in person holding [`ENTER_V3`].
    Admitted,
}

/// The facts about one request that [`access`] decides on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visit {
    /// The client address lies in the zone's networks.
    pub ip_allowed: bool,
    /// Who asks.
    pub visitor: Visitor,
    /// The signed-in person passed the second factor in this session.
    pub factor_passed: bool,
    /// The kind of path.
    pub path: PathKind,
}

/// Zone N lets every request pass (its own sign-in applies). Zone V3
/// answers the health check to everyone, refuses every other request from
/// outside its networks, and sends a signed-in person without the second
/// factor to the factor page (machines get `403`). A signed-in person who
/// may not enter (no [`ENTER_V3`]) gets only sign-in, sign-out and the
/// factor page, which then offers nothing but signing out; a factor passed
/// earlier in the session no longer counts once the right is gone.
#[must_use]
pub const fn access(zone: Zone, visit: Visit) -> Access {
    match zone {
        Zone::N => Access::Pass,
        Zone::V3 if matches!(visit.path, PathKind::Health) => Access::Pass,
        Zone::V3 if !visit.ip_allowed => Access::Refuse,
        Zone::V3 => match (visit.visitor, visit.factor_passed) {
            (Visitor::Guest, _) | (Visitor::Admitted, true) => Access::Pass,
            (Visitor::WithoutRight | Visitor::Admitted, _) => match visit.path {
                PathKind::Health | PathKind::SignIn | PathKind::Factor => Access::Pass,
                PathKind::Api => Access::Refuse,
                PathKind::Page => Access::AskFactor,
            },
        },
    }
}
/// Permission key: enter zone V3 (SEC-03, SEC-04, #158). Root-only, so
/// only roles of the whole organisation carry it and the role "Leitung" of
/// a unit never does. In zone N it shows the menu entry to zone V3; zone V3
/// checks it in its own role assignments on every request.
pub const ENTER_V3: &str = "zones.v3.enter";

/// Whether `actor` may enter zone V3: some assignment of theirs, of a role
/// owned by the root, grants [`ENTER_V3`] for its own scope by the rules of
/// [`Actor::holds`](crate::org::roles::Actor::holds). The scope does not
/// matter: admission is a property of the person; which data they see in
/// zone V3 stays a question of the other keys and their scopes. The owner
/// check repeats the root-only rule, so a stored role that slipped past it
/// still admits nobody.
#[must_use]
pub fn may_enter_v3(actor: &Actor, tree: &OrgTree) -> bool {
    let Some(root) = tree.root() else {
        return false;
    };
    // Only root-owned roles count, also inside `holds`, which looks at every
    // grant it is given.
    let rooted = Actor {
        units: actor.units.clone(),
        grants: actor
            .grants
            .iter()
            .filter(|grant| grant.owner == root)
            .cloned()
            .collect(),
    };
    rooted
        .grants
        .iter()
        .any(|grant| rooted.holds(tree, ENTER_V3, grant.scope))
}

#[cfg(test)]
#[path = "zone_tests.rs"]
mod tests;
