//! Feedback on a service draft (SLC-09.10, SLC-09.11, #709): the product
//! owner asks named stakeholders a question with a deadline; each answer
//! is stored on the draft for its editors. Both go with the draft.
//! Accounts are disabled, never deleted (#8).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("service_feedback_requests", |table| {
            table.id();
            table.foreign_id("service_id").references("services").cascade_on_delete();
            table.string("question").length(2000);
            table.string("due_on").length(10);
            table.foreign_id("asked_by").references("users").restrict_on_delete();
            table.timestamps();

            table.index(["service_id"]);
        })
        .await?;
    tx.schema()
        .create("service_feedback", |table| {
            table.id();
            table.foreign_id("request_id").references("service_feedback_requests").cascade_on_delete();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            table.text("answer").nullable();
            table.timestamps();

            table.unique(["request_id", "user_id"]);
        })
        .await?;
    Ok(())
}
