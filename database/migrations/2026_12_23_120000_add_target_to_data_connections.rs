//! What a clearance was decided for (#912): `data_connections.target`
//! holds what the connection kind stood for when two persons cleared it or
//! one asked for a raise, for the kinds whose endpoint or credential an
//! account can change (an LLM provider's address and key file). A row of
//! an LLM provider gets the provider's address and key file of now, as
//! `app::bundles::bi_platform::llm::connection_target` writes them, so a
//! clearance given before this rule stays until either is changed. A
//! provider that shares its key file with another one gets none: its
//! clearance is to be decided again. Every other row stays empty, as its
//! kind stands for nothing an account can change.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE data_connections ADD COLUMN target text NULL",
        "UPDATE data_connections AS connection
            SET target = encode(sha256(convert_to(provider.base_url || chr(10) || provider.key_file, 'UTF8')), 'hex')
           FROM bi_llm_providers AS provider
          WHERE connection.kind = 'llm-' || provider.name
            AND NOT EXISTS (SELECT 1 FROM bi_llm_providers AS other
                             WHERE other.key_file = provider.key_file AND other.id <> provider.id)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
