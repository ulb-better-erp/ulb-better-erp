//! The pages "Datenschutz" and "Impressum" (#271). Reachable signed out,
//! like the statement on accessibility: people must read them before they
//! sign in. The texts are read on every request, so the operator can
//! correct them without a restart.

use laravel::inertia::{self, Page, props};
use ulb_core::registry::CORE;

use crate::config::legal::{self, Legal};
use crate::registry::Views;

inventory::submit! {
    Views {
        bundle: CORE,
        prefix: "/datenschutz",
        routes: |route| {
            route.get("/", privacy);
        },
        params: &[],
    }
}

inventory::submit! {
    Views {
        bundle: CORE,
        prefix: "/impressum",
        routes: |route| {
            route.get("/", imprint);
        },
        params: &[],
    }
}

async fn privacy() -> Page {
    let config = laravel::config();
    page("privacy", config.section::<Legal>().privacy_path.as_deref())
}

async fn imprint() -> Page {
    let config = laravel::config();
    page("imprint", config.section::<Legal>().imprint_path.as_deref())
}

fn page(which: &str, path: Option<&str>) -> Page {
    let blocks = legal::read(path, |path| std::fs::read_to_string(path));
    inertia::render("legal/Text", props! { which => which, blocks => blocks })
}
