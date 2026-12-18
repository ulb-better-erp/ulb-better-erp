//! The chat as an installable app (CHT-11): `/chat-app` renders the chat alone with its own
//! entry (`resources/js/chat-app.tsx`) and root view. Manifest, icons and the service worker are
//! static files in `public/chat-app/`, so the app has the platform's origin: session, CSRF and CSP
//! are the ones that exist, and there is no token API. Signed out, the sign-in page comes first.

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page};
use laravel::prelude::Redirect;

use super::KEY;
use crate::registry::Views;

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/chat-app",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", entry);
                route.get("/start", show);
            });
        },
        params: &[],
    }
}

/// `GET /chat-app`: the short address; the app itself lives inside its scope `/chat-app/`, because a
/// service worker controls only pages whose path starts with its scope (and `/chat-app/` itself is the
/// directory of the static files).
async fn entry() -> Redirect {
    Redirect::to("/chat-app/start")
}

/// `GET /chat-app/start`: the app's one page and its start address; the spaces come with the shared props.
async fn show() -> Page {
    inertia::render("chat-app/Show", ())
}
