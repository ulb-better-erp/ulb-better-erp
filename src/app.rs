use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::identity::Identity;
use crate::http::middleware::{HandleInertiaRequests, security_headers, sign_out_refused_accounts};
use crate::identity::environments::check_sign_in_available;
use crate::identity::{OIDC, Oidc, check_local_accounts};
use crate::models::User;
use crate::routes;
use crate::zones::{self, Zones};

laravel::db::migrations!(pub(crate) fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            // An invalid sign-in setting stops the start.
            app.social().extend(OIDC, |config| {
                let identity = config.section::<Identity>();
                if let Err(error) = check_local_accounts(identity.local_accounts, config.app.env.as_str()) {
                    panic!("{error}");
                }
                // A public production start needs the identity provider (#270).
                if let Err(error) = check_sign_in_available(
                    config.app.env.as_str(),
                    &config.app.url,
                    identity.local_accounts,
                    identity.oidc_enabled(),
                ) {
                    panic!("{error}");
                }
                let endpoints = identity.oidc_endpoints();
                Oidc::new(endpoints.unwrap_or_else(|error| panic!("{error}")))
            });
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        // Wrong bundle or command declarations stop the start (#13).
        .booted(|_| async { crate::registry::check().map_err(|problems| laravel::abort_with(500, problems)) })
        // A database migrated by a newer version stops the start (#176, MIG-06).
        .booted(|_| async { crate::migrations::start_check().await })
        .with_middleware(|middleware, config| {
            // Wrong zone settings stop the start (#16): N holds no V3 setting,
            // V3 does not run without its networks.
            // Zone V3 also needs a readable token of zone N (#159).
            let checked = config.section::<Zones>().check(zones::ZONE);
            if let Err(problems) = checked.and_then(|settings| zones::n_api::check_token_file(&settings)) {
                panic!("{problems}");
            }
            // An invalid limit on write commands stops the start (#237).
            if let Err(problem) = config.section::<crate::registry::limit::WriteLimit>().check() {
                panic!("{problem}");
            }
            // A production session cookie must be Secure off loopback (#204).
            // Same rule as `laravel::cookie` 0.2: `SESSION_SECURE_COOKIE`, else an https `APP_URL`.
            let secure = config
                .session
                .secure
                .unwrap_or_else(|| config.app.url.starts_with("https://"));
            if let Err(problem) = ulb_core::secure_cookie::check(config.app.env.as_str(), secure, &config.app.url) {
                panic!("{problem}");
            }
            // A public production start needs the privacy notice and the imprint (#271).
            let legal = config.section::<crate::config::legal::Legal>();
            if let Err(problem) = crate::config::legal::check(config.app.env.as_str(), &config.app.url, legal, |path| {
                std::fs::read_to_string(path)
            }) {
                panic!("{problem}");
            }
            // APP_DEBUG renders backtraces and source paths: never outside development (#267).
            if let Err(problem) = crate::config::production::check_debug(config.app.env.as_str(), config.app.debug) {
                panic!("{problem}");
            }
            // Secret values are stored exactly as given (PIPE-16).
            let untrimmed = crate::bundles::bi_platform::pipelines::secrets::VALUE_FIELDS;
            middleware.replace(laravel::http::middleware::TrimStrings::except(untrimmed));
            middleware.replace(laravel::http::middleware::ConvertEmptyStringsToNull::except(untrimmed));
            // A pipeline draft keeps its spaces and empty texts (#422).
            middleware.prepend(crate::bundles::bi_platform::pipelines::drafts::wrap_spec);
            middleware.append(crate::bundles::bi_platform::pipelines::drafts::unwrap_spec);
            middleware.prepend(zones::zone_networks);
            // Policy violation reports, after the network check, before any session (#272).
            middleware.append(crate::http::handlers::csp_reports::csp_reports);
            // Webhooks of other systems, before any session (#20).
            middleware.append(crate::http::webhooks::webhooks_middleware);
            // First of all, so every response carries the headers, refusals included (#267).
            middleware.prepend(security_headers);
            // Every request counted for the metrics (#269), refusals included.
            middleware.prepend(crate::http::metrics::count_requests);
            // Exactly the proxies of TRUSTED_PROXIES, also when none (#160, Z11).
            if let Err(error) = middleware.try_trust_proxies(zones::trusted_proxies(config)) {
                panic!("{error}");
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(sign_out_refused_accounts)
                    .append(zones::second_factor);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
