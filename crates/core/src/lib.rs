//! Small core of ULB-BETTER-ERP, free of the web framework.
//!
//! It holds the bundle contract ([`Bundle`]) and the resolution of the
//! dependencies between bundles ([`resolve`]). A bundle crate under
//! `crates/bundles/<key>/` implements [`Bundle`] next to its Laravel
//! `ServiceProvider`; the application checks the declared dependencies with
//! [`resolve`] before it registers the providers in that order
//! (`okf/ops/bundles.md`). Time comes from Laravel (`laravel::now()`, and
//! `app.travel()` in tests), never from the system clock.

pub mod events;
pub mod mcp;
pub mod outbox;
pub mod reference;
pub mod registry;
pub mod zone;

mod bundle;
mod class;
pub mod org;
pub mod space;
mod v4_flag;

pub use class::{ClassError, Classified, Definition, InformationClass, UnknownClass, Zone};
pub use v4_flag::{ActorId, AuditEvent, FlagError, FlagState, Viewer};
// Further `pub use` lines go above this one, `pub mod` lines below it,
// so parallel pull requests touch different lines.
pub use bundle::{Bundle, BundleKey, ResolveError, resolve};
// The one tool loop of the chat agent and the BI chat (CHT-09).
pub mod agent;
pub mod env_files;
pub mod health;
pub mod secrets;
// Production start refused without a Secure session cookie (#204), declared ahead of the slice.
pub mod secure_cookie;
