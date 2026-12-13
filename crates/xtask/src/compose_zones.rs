//! `cargo xtask compose-zones <config.json>` on
//! `docker compose --profile demo --profile v3 config --format json`: the
//! two zones of the single-host setup stay apart (SEC-02, SEC-03, Z5 and
//! Z11 in `okf/architecture/zones.md`).
//!
//! Every service, network and named volume carries the label `ulb.zone`
//! (`n` or `v3`). The findings:
//!
//! * a service, network or volume without a known zone;
//! * a service on a network, or with a volume, of the other zone, or with a
//!   `network_mode` other than `none` (host or another container's network
//!   would bypass the separation);
//! * `volumes_from`, `links`, `ipc` or `pid` that reach a service of the
//!   other zone or the host;
//! * a host directory or a Compose secret mounted in both zones;
//! * an image of our build (`build`) used by any service of the other zone,
//!   or a V3 build without `FEATURES=zone-v3`, or an N build with it;
//! * a published port on a service that is not a proxy (`ulb.role: proxy`);
//! * a proxy without a fixed `ipv4_address`, or with one inside the
//!   network's `ip_range`, where Docker may give it to another container;
//! * a V3 port published beyond the host's loopback while the V3 apps admit
//!   the network's gateway (Docker relays published ports from it);
//! * a networked service of our build (the root `Dockerfile`) whose
//!   `TRUSTED_PROXIES` is not exactly the addresses of the proxies that
//!   share a network with it, or that shares a network with a proxy that
//!   has no fixed address there. Per network, not per zone, since a second
//!   proxy of zone N (the BI platform's, #375) forwards only to its own
//!   services and never reaches the app.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;

use serde_json::Value;

/// The zone label.
pub const ZONE: &str = "ulb.zone";
/// The role label; `proxy` may publish ports.
pub const ROLE: &str = "ulb.role";
const ZONES: [&str; 2] = ["n", "v3"];
const V3_FEATURE: &str = "zone-v3";

fn label<'a>(item: &'a Value, name: &str) -> Option<&'a str> {
    item.pointer(&format!("/labels/{}", name.replace('/', "~1")))
        .and_then(Value::as_str)
}

fn zone_of(item: &Value) -> Option<&str> {
    label(item, ZONE).filter(|zone| ZONES.contains(zone))
}

fn sorted(map: Option<&Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<_> = map
        .and_then(Value::as_object)
        .map(|map| map.iter().collect())
        .unwrap_or_default();
    entries.sort_by_key(|(name, _)| name.as_str());
    entries
}

/// The zones of the top-level `networks` or `volumes`; findings for those
/// without one.
fn zones_of(config: &Value, kind: &str, problems: &mut Vec<String>) -> BTreeMap<String, String> {
    let mut zones = BTreeMap::new();
    for (name, item) in sorted(config.get(kind)) {
        match zone_of(item) {
            Some(zone) => {
                zones.insert(name.clone(), zone.to_owned());
            }
            None => problems.push(format!("{kind} `{name}` has no label `{ZONE}` (n or v3)")),
        }
    }
    zones
}

/// The addresses in `TRUSTED_PROXIES`, as written.
fn trusted(service: &Value) -> Option<BTreeSet<String>> {
    let text = service.pointer("/environment/TRUSTED_PROXIES")?.as_str()?;
    Some(
        text.split([',', ' '])
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

fn features(service: &Value) -> String {
    service
        .pointer("/build/args/FEATURES")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Whether `address` lies in the IPv4 network `cidr` (`a.b.c.d/n`).
fn in_range(address: &str, cidr: &str) -> bool {
    let Some((network, prefix)) = cidr.split_once('/') else {
        return false;
    };
    let (Ok(address), Ok(network), Ok(prefix)) = (
        address.parse::<Ipv4Addr>(),
        network.parse::<Ipv4Addr>(),
        prefix.parse::<u32>(),
    ) else {
        return false;
    };
    let mask = u32::MAX.checked_shl(32_u32.saturating_sub(prefix)).unwrap_or(0);
    u32::from(address) & mask == u32::from(network) & mask
}

/// Findings for links to other services or the host: `volumes_from`,
/// `links`, `ipc`, `pid`.
fn check_links(name: &str, service: &Value, zone: &str, zones: &BTreeMap<String, String>, problems: &mut Vec<String>) {
    let mut targets: Vec<String> = Vec::new();
    for key in ["volumes_from", "links"] {
        for entry in service.get(key).and_then(Value::as_array).into_iter().flatten() {
            let text = entry.as_str().unwrap_or_default();
            let target = text.strip_prefix("service:").unwrap_or(text);
            targets.push(target.split([':', ',']).next().unwrap_or_default().to_owned());
        }
    }
    for key in ["ipc", "pid"] {
        match service.get(key).and_then(Value::as_str) {
            Some("host") => problems.push(format!("service `{name}` shares `{key}` with the host")),
            Some(mode) if mode.starts_with("service:") || mode.starts_with("container:") => {
                targets.push(
                    mode.split_once(':')
                        .map(|(_, target)| target.to_owned())
                        .unwrap_or_default(),
                );
            }
            _ => {}
        }
    }
    for target in targets {
        if zones.get(&target).is_none_or(|other| other != zone) {
            problems.push(format!(
                "service `{name}` (zone {zone}) is linked to `{target}` outside its zone"
            ));
        }
    }
}

/// Findings on one service against the zones of networks and volumes.
fn check_service(
    name: &str,
    service: &Value,
    zone: &str,
    networks: &BTreeMap<String, String>,
    volumes: &BTreeMap<String, String>,
    problems: &mut Vec<String>,
) {
    for (network, _) in sorted(service.get("networks")) {
        if networks.get(network).is_some_and(|other| other != zone) {
            problems.push(format!(
                "service `{name}` (zone {zone}) is on network `{network}` of another zone"
            ));
        }
    }
    if let Some(mode) = service.get("network_mode").and_then(Value::as_str)
        && mode != "none"
    {
        problems.push(format!(
            "service `{name}` uses network_mode `{mode}`; only `none` keeps the zones apart"
        ));
    }
    for mount in service.get("volumes").and_then(Value::as_array).into_iter().flatten() {
        let source = mount.get("source").and_then(Value::as_str).unwrap_or_default();
        if mount.get("type").and_then(Value::as_str) == Some("volume")
            && volumes.get(source).is_some_and(|other| other != zone)
        {
            problems.push(format!(
                "service `{name}` (zone {zone}) mounts volume `{source}` of another zone"
            ));
        }
    }
    if service.get("build").is_some() {
        let v3 = features(service).split([',', ' ']).any(|feature| feature == V3_FEATURE);
        if v3 != (zone == "v3") {
            problems.push(format!(
                "service `{name}` (zone {zone}) is built {} `FEATURES={V3_FEATURE}`",
                if v3 { "with" } else { "without" }
            ));
        }
    }
    let ports = service
        .get("ports")
        .and_then(Value::as_array)
        .is_some_and(|ports| !ports.is_empty());
    if ports && label(service, ROLE) != Some("proxy") {
        problems.push(format!(
            "service `{name}` publishes a port; only a proxy (`{ROLE}: proxy`) does"
        ));
    }
}

/// Findings for a proxy without a fixed address, or with one Docker may
/// hand to another container.
fn check_proxies(config: &Value, services: &[(&String, &Value)], problems: &mut Vec<String>) {
    for (name, service) in services {
        if label(service, ROLE) != Some("proxy") {
            continue;
        }
        let mut fixed = Vec::new();
        for (network, settings) in sorted(service.get("networks")) {
            let Some(address) = settings.get("ipv4_address").and_then(Value::as_str) else {
                continue;
            };
            let ranges = config
                .pointer(&format!("/networks/{network}/ipam/config"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|pool| pool.get("ip_range").and_then(Value::as_str));
            let mut has_range = false;
            for range in ranges {
                has_range = true;
                if in_range(address, range) {
                    problems.push(format!(
                        "proxy `{name}`: {address} lies in `ip_range` {range} of `{network}`, so Docker may give it to another container"
                    ));
                }
            }
            if !has_range {
                problems.push(format!(
                    "network `{network}` of proxy `{name}` has no `ip_range`, so Docker may give {address} to another container"
                ));
            }
            fixed.push(address.to_owned());
        }
        if fixed.is_empty() {
            problems.push(format!(
                "proxy `{name}` has no fixed `ipv4_address`, so no app can trust exactly it"
            ));
        }
    }
}

/// A V3 proxy publishing beyond loopback while a V3 app admits the gateway
/// of the proxy's network, from which Docker relays published ports.
fn check_v3_bind(
    config: &Value,
    name: &str,
    proxy: &Value,
    services: &[(&String, &Value)],
    problems: &mut Vec<String>,
) {
    let gateways: Vec<&str> = sorted(proxy.get("networks"))
        .into_iter()
        .filter_map(|(network, _)| config.pointer(&format!("/networks/{network}/ipam/config")))
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|pool| pool.get("gateway").and_then(Value::as_str))
        .collect();
    let admitted = services.iter().any(|(_, service)| {
        zone_of(service) == Some("v3")
            && service
                .pointer("/environment/ZONE_V3_ALLOWED_IPS")
                .and_then(Value::as_str)
                .is_some_and(|allowed| {
                    allowed.split([',', ' ']).any(|entry| {
                        gateways
                            .iter()
                            .any(|gateway| entry == *gateway || in_range(gateway, entry))
                    })
                })
    });
    if !admitted {
        return;
    }
    for port in proxy.get("ports").and_then(Value::as_array).into_iter().flatten() {
        let host = port.get("host_ip").and_then(Value::as_str).unwrap_or("0.0.0.0");
        if !matches!(host, "127.0.0.1" | "::1") {
            problems.push(format!(
                "proxy `{name}` publishes on {host} while zone V3 admits its gateway {gateways:?}; bind to 127.0.0.1 or admit the clients' networks instead"
            ));
        }
    }
}

type Zones = BTreeMap<String, BTreeSet<String>>;

/// Images of our build (services with `build`) and the zones building them.
fn built_images(services: &[(&String, &Value)]) -> Zones {
    let mut built = Zones::new();
    for (_, service) in services {
        if let (Some(zone), Some(image), true) = (
            zone_of(service),
            service.get("image").and_then(Value::as_str),
            service.get("build").is_some(),
        ) {
            built.entry(image.to_owned()).or_default().insert(zone.to_owned());
        }
    }
    built
}

/// Records the zones that use each built image and each host directory.
fn record_shared(service: &Value, zone: &str, built: &Zones, images: &mut Zones, binds: &mut Zones) {
    if let Some(image) = service.get("image").and_then(Value::as_str)
        && let Some(zones) = built.get(image)
    {
        let entry = images.entry(image.to_owned()).or_default();
        entry.extend(zones.iter().cloned());
        entry.insert(zone.to_owned());
    }
    for mount in service.get("volumes").and_then(Value::as_array).into_iter().flatten() {
        if mount.get("type").and_then(Value::as_str) == Some("bind")
            && let Some(source) = mount.get("source").and_then(Value::as_str)
        {
            binds.entry(source.to_owned()).or_default().insert(zone.to_owned());
        }
    }
    for secret in service.get("secrets").and_then(Value::as_array).into_iter().flatten() {
        if let Some(source) = secret.get("source").and_then(Value::as_str) {
            binds
                .entry(format!("secret {source}"))
                .or_default()
                .insert(zone.to_owned());
        }
    }
}

/// Whether `service` runs our binary: built from the root `Dockerfile`.
/// Another image built here (Superset with its driver, #375) is not.
fn ours(service: &Value) -> bool {
    service.get("build").is_some_and(|build| {
        build
            .get("dockerfile")
            .and_then(Value::as_str)
            .is_none_or(|file| file == "Dockerfile")
    })
}

/// The networks a service is on.
fn networks_of(service: &Value) -> BTreeSet<String> {
    sorted(service.get("networks"))
        .into_iter()
        .map(|(network, _)| network.clone())
        .collect()
}

/// A networked service of our build trusts exactly the proxies that share
/// a network with it, each at its fixed address on that network.
fn check_trusted(name: &str, service: &Value, services: &[(&String, &Value)], problems: &mut Vec<String>) {
    let networked = service.get("network_mode").and_then(Value::as_str) != Some("none");
    if !ours(service) || !networked {
        return;
    }
    let networks = networks_of(service);
    let mut expected = BTreeSet::new();
    for (proxy, settings) in services.iter().filter(|(_, other)| label(other, ROLE) == Some("proxy")) {
        for (network, attached) in sorted(settings.get("networks")) {
            if !networks.contains(network) {
                continue;
            }
            match attached.get("ipv4_address").and_then(Value::as_str) {
                Some(address) => {
                    expected.insert(address.to_owned());
                }
                None => problems.push(format!(
                    "proxy `{proxy}` reaches `{name}` on network `{network}` without a fixed address there, so `{name}` cannot trust exactly it"
                )),
            }
        }
    }
    let actual = trusted(service).unwrap_or_default();
    if actual != expected {
        problems.push(format!(
            "service `{name}` trusts proxies {actual:?}; the proxies on its networks are {expected:?} (TRUSTED_PROXIES)"
        ));
    }
}

/// Every finding; empty when the zones stay apart.
#[must_use]
pub fn check(config: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let services = sorted(config.get("services"));
    if services.is_empty() {
        return vec!["config has no `services`".to_owned()];
    }
    let networks = zones_of(config, "networks", &mut problems);
    let volumes = zones_of(config, "volumes", &mut problems);
    check_proxies(config, &services, &mut problems);
    let service_zones: BTreeMap<String, String> = services
        .iter()
        .filter_map(|(name, service)| zone_of(service).map(|zone| ((*name).clone(), zone.to_owned())))
        .collect();
    let built = built_images(&services);
    let (mut images, mut binds) = (Zones::new(), Zones::new());
    for (name, service) in &services {
        let Some(zone) = zone_of(service) else {
            problems.push(format!("service `{name}` has no label `{ZONE}` (n or v3)"));
            continue;
        };
        check_service(name, service, zone, &networks, &volumes, &mut problems);
        check_links(name, service, zone, &service_zones, &mut problems);
        record_shared(service, zone, &built, &mut images, &mut binds);
        if zone == "v3" && label(service, ROLE) == Some("proxy") {
            check_v3_bind(config, name, service, &services, &mut problems);
        }
        check_trusted(name, service, &services, &mut problems);
    }
    for (image, zones) in images.iter().filter(|(_, zones)| zones.len() > 1) {
        problems.push(format!(
            "image `{image}` is built for both zones {zones:?}; give zone V3 its own"
        ));
    }
    for (source, _) in binds.iter().filter(|(_, zones)| zones.len() > 1) {
        problems.push(match source.strip_prefix("secret ") {
            Some(secret) => format!("secret `{secret}` is mounted in both zones"),
            None => format!("host directory `{source}` is mounted in both zones"),
        });
    }
    problems
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A trimmed `docker compose config --format json` of both zones.
    fn config() -> Value {
        let app = |zone: &str, image: &str, features: &str, network: &str, volume: &str, proxy: &str| {
            json!({
                "image": image,
                "build": { "context": ".", "args": { "FEATURES": features } },
                "labels": { "ulb.zone": zone },
                "environment": { "TRUSTED_PROXIES": proxy, "ZONE_V3_ALLOWED_IPS": if zone == "v3" { "172.30.231.1" } else { "" } },
                "networks": { network: null },
                "volumes": [{ "type": "volume", "source": volume, "target": "/run/ulb-secrets" }]
            })
        };
        let proxy = |zone: &str, network: &str, address: &str| {
            json!({
                "image": "caddy",
                "labels": { "ulb.zone": zone, "ulb.role": "proxy" },
                "ports": [{ "target": 8080, "published": "8000", "host_ip": "127.0.0.1" }],
                "networks": { network: { "ipv4_address": address } }
            })
        };
        json!({
            "services": {
                "app": app("n", "ulb:local", "", "default", "secrets", "172.30.230.10"),
                "app-v3": app("v3", "ulb-v3:local", "zone-v3", "zone-v3", "secrets-v3", "172.30.231.10"),
                "secrets-v3": {
                    "image": "ulb-v3:local", "build": { "args": { "FEATURES": "zone-v3" } },
                    "labels": { "ulb.zone": "v3" }, "network_mode": "none",
                    "volumes": [{ "type": "volume", "source": "secrets-v3", "target": "/run" }]
                },
                "db-v3": {
                    "image": "postgres", "labels": { "ulb.zone": "v3" }, "networks": { "zone-v3": null },
                    "volumes": [{ "type": "volume", "source": "db-v3", "target": "/var/lib/postgresql" }]
                },
                "proxy": proxy("n", "default", "172.30.230.10"),
                "proxy-v3": proxy("v3", "zone-v3", "172.30.231.10")
            },
            "networks": {
                "default": { "labels": { "ulb.zone": "n" },
                    "ipam": { "config": [{ "subnet": "172.30.230.0/24", "gateway": "172.30.230.1", "ip_range": "172.30.230.128/25" }] } },
                "zone-v3": { "labels": { "ulb.zone": "v3" },
                    "ipam": { "config": [{ "subnet": "172.30.231.0/24", "gateway": "172.30.231.1", "ip_range": "172.30.231.128/25" }] } }
            },
            "volumes": {
                "secrets": { "labels": { "ulb.zone": "n" } },
                "secrets-v3": { "labels": { "ulb.zone": "v3" } },
                "db-v3": { "labels": { "ulb.zone": "v3" } }
            }
        })
    }

    #[test]
    fn separated_zones_pass() {
        assert_eq!(check(&config()), Vec::<String>::new());
    }

    fn with(change: impl FnOnce(&mut Value)) -> Vec<String> {
        let mut config = config();
        change(&mut config);
        check(&config)
    }

    #[test]
    fn a_v3_service_on_the_n_network_or_volume_fails() {
        assert_eq!(
            with(|c| c["services"]["db-v3"]["networks"] = json!({ "default": null, "zone-v3": null })),
            vec!["service `db-v3` (zone v3) is on network `default` of another zone"]
        );
        assert_eq!(
            with(|c| c["services"]["db-v3"]["volumes"][0]["source"] = json!("secrets")),
            vec!["service `db-v3` (zone v3) mounts volume `secrets` of another zone"]
        );
    }

    #[test]
    fn host_networking_and_shared_host_directories_fail() {
        assert_eq!(
            with(|c| c["services"]["db-v3"]["network_mode"] = json!("host")),
            vec!["service `db-v3` uses network_mode `host`; only `none` keeps the zones apart"]
        );
        let bind = json!({ "type": "bind", "source": "/srv/files", "target": "/files" });
        assert_eq!(
            with(|c| {
                c["services"]["db-v3"]["volumes"] = json!([bind.clone()]);
                c["services"]["proxy"]["volumes"] = json!([bind]);
            }),
            vec!["host directory `/srv/files` is mounted in both zones"]
        );
        let secret = json!([{ "source": "n_api_token", "target": "/run/secrets/n_api_token" }]);
        assert_eq!(
            with(|c| {
                c["services"]["app-v3"]["secrets"] = secret.clone();
                c["services"]["app"]["secrets"] = secret;
            }),
            vec!["secret `n_api_token` is mounted in both zones"]
        );
        assert_eq!(
            with(|c| c["services"]["app-v3"]["secrets"] = json!([{ "source": "n_api_token" }])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn missing_or_unknown_zone_labels_fail() {
        assert_eq!(
            with(|c| {
                c["services"]["db-v3"]["labels"] = json!({ "ulb.zone": "v2" });
                c["networks"]["zone-v3"]["labels"] = json!({});
                c["volumes"]["db-v3"] = json!({});
            }),
            vec![
                "networks `zone-v3` has no label `ulb.zone` (n or v3)",
                "volumes `db-v3` has no label `ulb.zone` (n or v3)",
                "service `db-v3` has no label `ulb.zone` (n or v3)",
            ]
        );
    }

    #[test]
    fn builds_and_images_belong_to_one_zone() {
        assert_eq!(
            with(|c| c["services"]["app-v3"]["build"]["args"]["FEATURES"] = json!("")),
            vec!["service `app-v3` (zone v3) is built without `FEATURES=zone-v3`"]
        );
        assert_eq!(
            with(|c| c["services"]["app"]["build"]["args"]["FEATURES"] = json!("zone-v3")),
            vec!["service `app` (zone n) is built with `FEATURES=zone-v3`"]
        );
        assert_eq!(
            with(|c| c["services"]["app-v3"]["image"] = json!("ulb:local")),
            vec!["image `ulb:local` is built for both zones {\"n\", \"v3\"}; give zone V3 its own"]
        );
    }

    #[test]
    fn only_proxies_publish_ports_and_each_has_a_fixed_address() {
        assert_eq!(
            with(|c| c["services"]["db-v3"]["ports"] = json!([{ "target": 5432 }])),
            vec!["service `db-v3` publishes a port; only a proxy (`ulb.role: proxy`) does"]
        );
        let problems = with(|c| c["services"]["proxy-v3"]["networks"]["zone-v3"] = json!(null));
        assert_eq!(
            problems,
            vec![
                "proxy `proxy-v3` has no fixed `ipv4_address`, so no app can trust exactly it",
                "proxy `proxy-v3` reaches `app-v3` on network `zone-v3` without a fixed address there, so `app-v3` cannot trust exactly it",
                "service `app-v3` trusts proxies {\"172.30.231.10\"}; the proxies on its networks are {} (TRUSTED_PROXIES)",
            ]
        );
    }

    /// A second proxy of zone N (the BI platform's, #375) on its own
    /// network; the app's proxy joins that network too.
    fn with_bi_proxy(change: impl FnOnce(&mut Value)) -> Vec<String> {
        with(|c| {
            c["networks"]["bi"] = json!({ "labels": { "ulb.zone": "n" },
                "ipam": { "config": [{ "subnet": "172.30.232.0/24", "gateway": "172.30.232.1", "ip_range": "172.30.232.128/25" }] } });
            c["services"]["proxy-bi"] = json!({
                "image": "caddy",
                "labels": { "ulb.zone": "n", "ulb.role": "proxy" },
                "ports": [{ "target": 8088, "published": "8088" }],
                "networks": { "bi": { "ipv4_address": "172.30.232.10" } }
            });
            c["services"]["proxy"]["networks"]["bi"] = json!(null);
            c["services"]["superset"] = json!({
                "image": "ulb-superset", "build": { "context": "docker/bi", "dockerfile": "superset.Dockerfile" },
                "labels": { "ulb.zone": "n" }, "networks": { "bi": null }
            });
            change(c);
        })
    }

    #[test]
    fn trust_is_per_network_and_only_for_our_binary() {
        // The app shares no network with the BI proxy, so it trusts only its own.
        assert_eq!(with_bi_proxy(|_| {}), Vec::<String>::new());
        // An image built from another Dockerfile is not our binary and sets no TRUSTED_PROXIES.
        assert_eq!(
            with_bi_proxy(|c| c["services"]["superset"]["build"]["dockerfile"] = json!("Dockerfile")),
            vec![
                "proxy `proxy` reaches `superset` on network `bi` without a fixed address there, so `superset` cannot trust exactly it",
                "service `superset` trusts proxies {}; the proxies on its networks are {\"172.30.232.10\"} (TRUSTED_PROXIES)",
            ]
        );
        // The app on the BI network as well: both proxies reach it, both must be trusted exactly.
        assert_eq!(
            with_bi_proxy(|c| {
                c["services"]["app"]["networks"]["bi"] = json!(null);
                c["services"]["proxy"]["networks"]["bi"] = json!({ "ipv4_address": "172.30.232.11" });
            }),
            vec![
                "service `app` trusts proxies {\"172.30.230.10\"}; the proxies on its networks are {\"172.30.230.10\", \"172.30.232.10\", \"172.30.232.11\"} (TRUSTED_PROXIES)"
            ]
        );
    }

    #[test]
    fn apps_trust_exactly_their_zones_proxy() {
        for wrong in ["172.30.231.0/24", "172.30.230.10", "*", "172.30.231.10 172.30.231.11"] {
            let problems = with(|c| c["services"]["app-v3"]["environment"]["TRUSTED_PROXIES"] = json!(wrong));
            assert_eq!(problems.len(), 1, "{wrong}: {problems:?}");
            assert!(
                problems[0].starts_with("service `app-v3` trusts proxies"),
                "{problems:?}"
            );
        }
        let missing = with(|c| c["services"]["app"]["environment"] = json!({}));
        assert_eq!(
            missing,
            vec![
                "service `app` trusts proxies {}; the proxies on its networks are {\"172.30.230.10\"} (TRUSTED_PROXIES)"
            ]
        );
        // A job without network needs no proxy setting.
        assert_eq!(
            with(|c| c["services"]["secrets-v3"]["environment"] = json!({})),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_v3_service_on_an_n_image_without_build_fails() {
        assert_eq!(
            with(|c| c["services"]["db-v3"] = json!({
                "image": "ulb:local", "labels": { "ulb.zone": "v3" }, "networks": { "zone-v3": null }
            })),
            vec!["image `ulb:local` is built for both zones {\"n\", \"v3\"}; give zone V3 its own"]
        );
    }

    #[test]
    fn links_across_zones_or_to_the_host_fail() {
        assert_eq!(
            with(|c| c["services"]["db-v3"]["volumes_from"] = json!(["app:ro"])),
            vec!["service `db-v3` (zone v3) is linked to `app` outside its zone"]
        );
        assert_eq!(
            with(|c| c["services"]["db-v3"]["pid"] = json!("service:app")),
            vec!["service `db-v3` (zone v3) is linked to `app` outside its zone"]
        );
        assert_eq!(
            with(|c| c["services"]["db-v3"]["ipc"] = json!("host")),
            vec!["service `db-v3` shares `ipc` with the host"]
        );
        assert_eq!(
            with(|c| c["services"]["db-v3"]["links"] = json!(["app-v3"])),
            Vec::<String>::new()
        );
        assert_eq!(
            with(|c| c["services"]["db-v3"]["ipc"] = json!("private")),
            Vec::<String>::new(),
            "a private namespace links to nothing"
        );
    }

    #[test]
    fn a_proxy_address_docker_may_hand_out_fails() {
        assert_eq!(
            with(|c| c["services"]["proxy-v3"]["networks"]["zone-v3"]["ipv4_address"] = json!("172.30.231.200")),
            vec![
                "proxy `proxy-v3`: 172.30.231.200 lies in `ip_range` 172.30.231.128/25 of `zone-v3`, so Docker may give it to another container",
                "service `app-v3` trusts proxies {\"172.30.231.10\"}; the proxies on its networks are {\"172.30.231.200\"} (TRUSTED_PROXIES)",
            ]
        );
        assert_eq!(
            with(|c| c["networks"]["zone-v3"]["ipam"]["config"][0]["ip_range"] = json!(null)),
            vec![
                "network `zone-v3` of proxy `proxy-v3` has no `ip_range`, so Docker may give 172.30.231.10 to another container"
            ]
        );
    }

    #[test]
    fn zone_v3_open_beyond_loopback_while_admitting_the_gateway_fails() {
        let open = |c: &mut Value| c["services"]["proxy-v3"]["ports"][0]["host_ip"] = json!("0.0.0.0");
        assert_eq!(
            with(open),
            vec![
                "proxy `proxy-v3` publishes on 0.0.0.0 while zone V3 admits its gateway [\"172.30.231.1\"]; bind to 127.0.0.1 or admit the clients' networks instead"
            ]
        );
        let as_network = with(|c| {
            open(c);
            c["services"]["app-v3"]["environment"]["ZONE_V3_ALLOWED_IPS"] = json!("10.0.0.0/8, 172.30.231.0/24");
        });
        assert_eq!(as_network.len(), 1, "{as_network:?}");
        // Admitting only the clients' networks makes a public bind fine.
        let clients = with(|c| {
            open(c);
            c["services"]["app-v3"]["environment"]["ZONE_V3_ALLOWED_IPS"] = json!("10.20.0.0/16");
        });
        assert_eq!(clients, Vec::<String>::new());
    }

    #[test]
    fn in_range_reads_ipv4_networks() {
        assert!(in_range("172.30.231.200", "172.30.231.128/25"));
        assert!(!in_range("172.30.231.10", "172.30.231.128/25"));
        assert!(in_range("10.1.2.3", "0.0.0.0/0"));
        assert!(in_range("10.1.2.3", "10.1.2.3/32"));
        assert!(!in_range("10.1.2.3", "10.1.2.3"));
        assert!(!in_range("::1", "0.0.0.0/0"));
    }

    #[test]
    fn config_without_services_fails() {
        assert_eq!(check(&json!({})), vec!["config has no `services`"]);
    }
}
