use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        // The spaces the user sees, for the left navigation (#10).
        let spaces = match &user {
            Some(user) => crate::spaces::visible_spaces(user.id)
                .await?
                .into_iter()
                .map(|space| json!({ "id": space.id, "name": space.name }))
                .collect(),
            None => Vec::new(),
        };
        // The bundles' entries of the left navigation, only for who is signed in.
        let navigation = match &user {
            Some(user) => crate::registry::navigation::shown(user.id).await?,
            None => Vec::new(),
        };
        // Zone band and the link to the other zone (#16, #158).
        let settings = crate::zones::settings()?;
        let may_enter = match &user {
            Some(user) if crate::zones::link_needs_right(&settings) => crate::zones::may_enter(user.id).await?,
            _ => false,
        };
        let zone = crate::zones::props(&settings, user.is_some(), may_enter);
        // Only what the shell shows; never the model as a whole.
        let user = user.map(|user| {
            json!({
                "id": user.id,
                "name": user.name,
                "email": user.email,
                "kind": user.account_kind().as_str(),
            })
        });

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            auth => json!({ "user": user }),
            // The live server's public key, or null: the chat then reloads on a timer (#277).
            live => crate::config::live::browser(&laravel::config()),
            spaces => spaces,
            navigation => navigation,
            zone => zone["zone"].clone(),
            zoneLink => zone["zoneLink"].clone(),
            // Key of the newest changelog version, for the dot on "Änderungen" (#175).
            changelogNewest => crate::changelog::newest(),
            // Demo instances only: the accounts of the quick switch (absent elsewhere).
            demoAccounts => crate::identity::demo_switch::accounts().await?,
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    /// The chat app (CHT-11) has its own entry and root view; every other page uses `app`.
    fn root_view(&self, page: &inertia::RootPage<'_>) -> laravel::Result<laravel::view::Html> {
        let view = if page.page().component.starts_with("chat-app/") {
            "chat-app"
        } else {
            "app"
        };
        page.view(view).render()
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
