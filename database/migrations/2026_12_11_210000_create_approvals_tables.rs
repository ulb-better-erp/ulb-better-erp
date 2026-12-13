//! Approval rules and approvals (#44, bundle `approvals`, ANF-04, ANF-05,
//! `okf/architecture/approvals.md`). New tables; existing data is not
//! touched. A rule goes with its role or space; an approval goes with its
//! rule. Accounts are disabled, never deleted (#8), so the references to
//! `users` restrict.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("approval_rules", |table| {
            table.id();
            table.foreign_id("role_id").references("roles").cascade_on_delete();
            // The prefix of an artifact type, such as `TK`; NULL for every type.
            table.string("artifact_type").length(16).nullable();
            // NULL for every space.
            table.foreign_id("space_id").nullable().references("spaces").cascade_on_delete();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE approval_rules ADD CONSTRAINT approval_rules_target \
         CHECK (artifact_type IS NOT NULL OR space_id IS NOT NULL)",
    )
    .statement()
    .await?;
    // One rule per role and target: a second identical rule is refused
    // with one statement (`ON CONFLICT`), also when two managers race.
    tx.query(
        "CREATE UNIQUE INDEX approval_rules_unique ON approval_rules (role_id, artifact_type, space_id) \
         NULLS NOT DISTINCT",
    )
    .statement()
    .await?;
    tx.schema()
        .create("approvals", |table| {
            table.id();
            // The artifact's ID, such as `TK-3`.
            table.string("artifact").length(40);
            table.foreign_id("approval_rule_id").references("approval_rules").cascade_on_delete();
            table.foreign_id("approver_id").references("users").restrict_on_delete();
            table.timestamps();

            // One approval per document and rule.
            table.unique(["artifact", "approval_rule_id"]);
        })
        .await?;
    Ok(())
}
