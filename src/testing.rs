use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .with_envs(ZONE_ENVS.iter().copied())
        .refresh_database()
}

/// Zone settings of the test application: none in zone N; in the V3 build
/// (`--features zone-v3`) the loopback address of test requests, an
/// address of zone N and a reader token of zone N (#159).
const ZONE_ENVS: &[(&str, &str)] = if cfg!(feature = "zone-v3") {
    &[
        ("ZONE_V3_ALLOWED_IPS", "127.0.0.1, ::1"),
        ("ZONE_N_URL", "http://localhost:8000"),
        ("ZONE_N_API_TOKEN_FILE", "tests/fixtures/zone-n-api-token"),
    ]
} else {
    &[]
};

/// The link query of the references, unfiltered by visibility, for the test
/// that pins it down (`tests/references.rs`).
pub use crate::references::links::links_touching;

/// Runs `requests` at once on one task and returns their results in order
/// (#599): each is polled in turn, so they interleave at every await, as
/// parallel requests from an attacker do. A limit or a one-time value
/// written as read, compare, then write lets more than one through.
pub async fn at_once<F: Future>(requests: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut pending: Vec<_> = requests.into_iter().map(|request| Some(Box::pin(request))).collect();
    let mut done: Vec<Option<F::Output>> = pending.iter().map(|_| None).collect();
    std::future::poll_fn(|context| {
        for (slot, request) in done.iter_mut().zip(&mut pending) {
            if let Some(future) = request
                && let std::task::Poll::Ready(value) = future.as_mut().poll(context)
            {
                *slot = Some(value);
                *request = None;
            }
        }
        if pending.iter().all(Option::is_none) {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await;
    done.into_iter().flatten().collect()
}
