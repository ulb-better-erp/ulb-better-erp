//! A fourth confidentiality class per catalog entity, for its KPIs (CLS-01,
//! #706): every stored data class is copied to `confidentiality_kpi`, so
//! nobody sees a service's metrics who did not see them before. Values
//! without a data class get nothing (the KPI class then reads as the data
//! class, V2 without one).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "UPDATE catalog_entity_meta SET field_values = field_values || \
         jsonb_build_object('confidentiality_kpi', field_values->'confidentiality_data') \
         WHERE field_values ? 'confidentiality_data' AND NOT field_values ? 'confidentiality_kpi'",
    )
    .statement()
    .await?;
    Ok(())
}
