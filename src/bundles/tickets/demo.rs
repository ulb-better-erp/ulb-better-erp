//! Demo set `tickets`: an open desk in two demo spaces, a portal request
//! with an answer of the team and a request that came in by mail; the
//! answered request is held by the team member who answered (#52). Each
//! desk's space has text blocks; the answered request is in work, with an
//! internal note and a deadline set by hand (#50).

use laravel::model::create;
use ulb_bundle_tickets::handling::Status;
use ulb_bundle_tickets::rules::Side;

use super::routing::TicketAssignment;
use super::{Channel, KEY, Requester, Ticket, TicketEntry, TicketTextBlock, add_entry, open_ticket};
use crate::identity::demo::account;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::spaces::demo_space as space;

/// Space and the name of its desk.
const DESKS: [(&str, &str); 2] = [
    ("Katalogdienste", "Anfragen an die Katalogdienste"),
    ("Digitale Sammlungen", "Digitalisierungswünsche"),
];

/// One demo request: space, requester, subject, body, then the team's answer.
struct DemoTicket {
    space: &'static str,
    requester: DemoRequester,
    subject: &'static str,
    body: &'static str,
    answer: Option<(&'static str, &'static str)>,
}

enum DemoRequester {
    Account(&'static str),
    Email(&'static str),
}

const TICKETS: [DemoTicket; 2] = [
    DemoTicket {
        space: "Katalogdienste",
        requester: DemoRequester::Account("eva.lindner@example.org"),
        subject: "Titel doppelt im Katalog",
        body: "Der Titel \"Westfälische Stadtgeschichte\" erscheint zweimal in der Trefferliste.",
        answer: Some((
            "ben.schulz@example.org",
            "Danke für den Hinweis, wir führen die beiden Aufnahmen zusammen.",
        )),
    },
    DemoTicket {
        space: "Digitale Sammlungen",
        requester: DemoRequester::Email("leser@example.org"),
        subject: "Digitalisat einer Karte gewünscht",
        body: "Könnten Sie die Stadtkarte von 1850 aus dem Lesesaal digitalisieren?",
        answer: None,
    },
];

/// Text blocks of every desk's space: title and template.
const TEXT_BLOCKS: [(&str, &str); 2] = [
    (
        "Eingangsbestätigung",
        "Guten Tag {{requester}},\n\nwir haben Ihre Anfrage {{ticket}} „{{subject}}“ erhalten und melden uns.\n\nIhr Team {{desk}}",
    ),
    (
        "Rückfrage",
        "Guten Tag {{requester}},\n\nzu {{ticket}} brauchen wir noch eine Angabe von Ihnen: ",
    ),
];

/// The internal note on the answered request (#50).
const NOTE: &str = "Dubletten-Bereinigung mit der Erwerbung abstimmen.";

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-spaces"],
        description: "Open desks in two spaces with text blocks, a portal request with an answer, its holder, an \
            internal note and a deadline, and a mail request",
        seed: seed_tickets,
    }
}

fn seed_tickets(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (name, desk) in DESKS {
            // One statement: in the e2e run the demo space is shared, and a
            // spec may save its desk at the same moment (unique space).
            let space_id =
                i64::try_from(space(name).await?.id).map_err(|_| laravel::abort_with(500, "space ID out of range"))?;
            let now = laravel::now().timestamp();
            laravel::db::query!(
                "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at)
                 VALUES ({space_id}, {desk}, TRUE, {now}, {now})
                 ON CONFLICT (space_id) DO NOTHING"
            )
            .statement()
            .await?;
        }
        for demo in TICKETS {
            let space = space(demo.space).await?;
            if Ticket::query()
                .filter(Ticket::space_id.eq(space.id))
                .filter(Ticket::subject.eq(demo.subject))
                .count()
                .await?
                > 0
            {
                continue;
            }
            let (requester, channel) = match demo.requester {
                DemoRequester::Account(email) => (Requester::Account(account(email).await?.id), Channel::Portal),
                DemoRequester::Email(address) => (Requester::Email(address.to_owned()), Channel::Mail),
            };
            let mut ticket = open_ticket(space.id, requester, demo.subject, demo.body, channel).await?;
            if let Some((email, body)) = demo.answer {
                let member = account(email).await?.id;
                add_entry(&ticket, Side::Team, member, body).await?;
                create!(TicketAssignment {
                    ticket_id: ticket.id,
                    assignee_id: member
                })
                .await?;
                create!(TicketEntry {
                    ticket_id: ticket.id,
                    side: Side::Team.as_str(),
                    author_id: Some(member),
                    body: NOTE,
                    internal: true
                })
                .await?;
                let due = laravel::time::Timestamp::from_second(ticket.created_at.as_second() + 3 * 86_400).ok();
                laravel::model::update!(ticket {
                    status: Status::Open.as_str(),
                    manual_due_at: due
                })
                .await?;
            }
        }
        for (name, _) in DESKS {
            let space = space(name).await?;
            for (title, body) in TEXT_BLOCKS {
                if TicketTextBlock::query()
                    .filter(TicketTextBlock::space_id.eq(space.id) & TicketTextBlock::title.eq(title))
                    .count()
                    .await?
                    == 0
                {
                    create!(TicketTextBlock {
                        space_id: space.id,
                        title: title,
                        body: body
                    })
                    .await?;
                }
            }
        }
        Ok(())
    })
}
