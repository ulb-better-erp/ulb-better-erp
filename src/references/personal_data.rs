//! The personal data check on save (CLS-02.8, #707): deterministic pattern
//! matching, no AI [V]. It finds kinds of personal data in an artefact's
//! text, never stores or shows the matched values, and only proposes V3; a
//! person decides.

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use ulb_core::InformationClass;

use super::classes::{ArtifactClass, ClassView, UNCLASSED, classed_reference, classes_of, view};
use crate::models::User;

/// The class the check proposes.
pub const PROPOSED: InformationClass = InformationClass::V3;

/// A kind of personal data the check finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The full name of a person in the directory.
    Name,
    /// A matriculation number: 6 to 9 digits after "Matrikel…" or "Matr.".
    Matriculation,
    /// A mail address.
    Mail,
    /// A date after "geb.", "geboren", "Geburtsdatum" and the like.
    BirthDate,
    /// An IBAN with a valid check sum.
    Iban,
}

impl Kind {
    /// Its key as stored and sent.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Matriculation => "matriculation",
            Self::Mail => "mail",
            Self::BirthDate => "birth_date",
            Self::Iban => "iban",
        }
    }
}

/// How far after a keyword its value may start, in characters.
const NEAR: usize = 30;

/// The kinds of personal data in `text`; `names` are the full names of the
/// directory (only names of at least two words count).
#[must_use]
pub fn findings(text: &str, names: &[String]) -> BTreeSet<Kind> {
    let mut found = BTreeSet::new();
    if has_name(text, names) {
        found.insert(Kind::Name);
    }
    if after_keyword(text, &["matrikel", "matr.", "mat.-nr", "mat.nr"], digits_run) {
        found.insert(Kind::Matriculation);
    }
    if has_mail(text) {
        found.insert(Kind::Mail);
    }
    if after_keyword(
        text,
        &[
            "geb.",
            "geboren",
            "geburtsdatum",
            "geburtstag",
            "date of birth",
            "dob",
            "born",
        ],
        date_at,
    ) {
        found.insert(Kind::BirthDate);
    }
    if has_iban(text) {
        found.insert(Kind::Iban);
    }
    found
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '-'
}

/// `text` lower-cased, umlauts and ß spelt out (`ü` = `ue`), every run of
/// white space one space: how names are compared.
fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        for c in c.to_lowercase() {
            match c {
                'ä' => out.push_str("ae"),
                'ö' => out.push_str("oe"),
                'ü' => out.push_str("ue"),
                'ß' => out.push_str("ss"),
                c => out.push(c),
            }
        }
    }
    out
}

/// Whether a full directory name appears as whole words, case, umlaut
/// spelling and line breaks ignored; also as "Last, First" and with a
/// genitive `s`.
fn has_name(text: &str, names: &[String]) -> bool {
    let text = folded(text);
    names.iter().any(|name| {
        let name = folded(name);
        let Some((first, last)) = name.rsplit_once(' ') else {
            return false;
        };
        [name.clone(), format!("{last}, {first}")]
            .iter()
            .any(|form| whole_word(&text, form))
    })
}

fn whole_word(text: &str, form: &str) -> bool {
    text.match_indices(form).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let mut after = text[at + form.len()..].chars();
        let next = match after.next() {
            // A genitive: "Erika Mustermanns Antrag".
            Some('s') => after.next(),
            other => other,
        };
        !before.is_some_and(is_word) && !next.is_some_and(is_word)
    })
}

/// Whether one of `keywords` (case ignored, starting a word) is followed
/// within [`NEAR`] characters by a value that `value` recognises, where the
/// value does not continue a number.
fn after_keyword(text: &str, keywords: &[&str], value: fn(&[char]) -> bool) -> bool {
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    keywords.iter().any(|keyword| {
        let keyword: Vec<char> = keyword.chars().collect();
        (0..lower.len()).any(|start| {
            lower[start..].starts_with(&keyword) && (start == 0 || !lower[start - 1].is_alphanumeric()) && {
                let from = start + keyword.len();
                (from..=(from + NEAR).min(lower.len()))
                    .any(|at| (at == 0 || !lower[at - 1].is_ascii_digit()) && value(&lower[at..]))
            }
        })
    })
}

/// A whole number of 6 to 9 digits (five are a postal code).
fn digits_run(rest: &[char]) -> bool {
    let count = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    (6..=9).contains(&count)
}

const MONTHS: [&str; 12] = [
    "januar",
    "februar",
    "märz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
];

/// A date starting here: `d.m.yyyy`, `d/m/yyyy`, `yyyy-mm-dd` or
/// `3. april 1999` (lower case); the year has four digits and ends there.
fn date_at(rest: &[char]) -> bool {
    let number = |from: usize, max: usize| -> Option<(u32, usize)> {
        let digits: String = rest.iter().skip(from).take_while(|c| c.is_ascii_digit()).collect();
        (!digits.is_empty() && digits.len() <= max).then(|| (digits.parse().unwrap_or(0), from + digits.len()))
    };
    let sep = |at: usize, c: char| rest.get(at) == Some(&c);
    let year_at = |at: usize| number(at, 4).is_some_and(|(year, end)| end - at == 4 && year >= 1900);
    let day_month = |day: u32, month: u32| (1..=31).contains(&day) && (1..=12).contains(&month);
    let Some((first, at)) = number(0, 4) else {
        return false;
    };
    // d.m.yyyy and d/m/yyyy
    for mark in ['.', '/'] {
        if at <= 2
            && sep(at, mark)
            && let Some((month, after)) = number(at + 1, 2)
            && sep(after, mark)
            && year_at(after + 1)
        {
            return day_month(first, month);
        }
    }
    // yyyy-mm-dd
    if at == 4
        && sep(at, '-')
        && let Some((month, after)) = number(at + 1, 2)
        && sep(after, '-')
        && let Some((day, _)) = number(after + 1, 2)
    {
        return first >= 1900 && day_month(day, month);
    }
    // 3. april 1999
    if at <= 2 && sep(at, '.') {
        let mut from = at + 1;
        while sep(from, ' ') {
            from += 1;
        }
        let word: String = rest.iter().skip(from).take_while(|c| c.is_alphabetic()).collect();
        if MONTHS.contains(&word.as_str()) && sep(from + word.chars().count(), ' ') {
            return (1..=31).contains(&first) && year_at(from + word.chars().count() + 1);
        }
    }
    false
}

/// File endings that follow an `@` without being a mail domain (`logo@2x.png`).
const NOT_A_DOMAIN: [&str; 6] = ["png", "jpg", "jpeg", "gif", "svg", "webp"];

/// Whether a mail address appears: `local@domain.tld`, also with letters
/// beyond ASCII; not a git remote (`git@host:group/repo`).
fn has_mail(text: &str) -> bool {
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_alphanumeric() || c == '-' || c == '.';
    text.match_indices('@').any(|(at, _)| {
        let before = text[..at].chars().rev().take_while(|&c| local(c)).count();
        let after: String = text[at + 1..].chars().take_while(|&c| domain(c)).collect();
        let rest = &text[at + 1 + after.len()..];
        let remote = rest.starts_with(':') && rest[1..].chars().next().is_some_and(|c| !c.is_whitespace());
        let after = after.trim_end_matches('.');
        let labels: Vec<&str> = after.split('.').collect();
        before > 0
            && !remote
            && labels.len() >= 2
            && labels.iter().all(|label| !label.is_empty())
            && labels.last().is_some_and(|tld| {
                tld.chars().count() >= 2
                    && tld.chars().all(char::is_alphabetic)
                    && !NOT_A_DOMAIN.contains(&tld.to_lowercase().as_str())
            })
    })
}

/// IBAN lengths of the SEPA countries and their neighbours (ISO 13616).
const IBAN_LENGTHS: [(&str, usize); 42] = [
    ("AD", 24),
    ("AE", 23),
    ("AT", 20),
    ("BA", 20),
    ("BE", 16),
    ("BG", 22),
    ("CH", 21),
    ("CY", 28),
    ("CZ", 24),
    ("DE", 22),
    ("DK", 18),
    ("EE", 20),
    ("ES", 24),
    ("FI", 18),
    ("FO", 18),
    ("FR", 27),
    ("GB", 22),
    ("GL", 18),
    ("GR", 27),
    ("HR", 21),
    ("HU", 28),
    ("IE", 22),
    ("IL", 23),
    ("IS", 26),
    ("IT", 27),
    ("LI", 21),
    ("LT", 20),
    ("LU", 20),
    ("LV", 21),
    ("MC", 27),
    ("ME", 22),
    ("MT", 31),
    ("NL", 18),
    ("NO", 15),
    ("PL", 28),
    ("PT", 25),
    ("RO", 24),
    ("RS", 22),
    ("SE", 24),
    ("SI", 19),
    ("SK", 24),
    ("SM", 27),
];

/// Separators people write in an IBAN: a space, a non-breaking space (as
/// pasted from mail programs) or a hyphen.
fn iban_separator(c: char) -> bool {
    c == ' ' || c == '\u{a0}' || c == '-'
}

/// Whether an IBAN of a listed country appears, with or without
/// separators, with check digits and a valid check sum (mod 97).
fn has_iban(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|start| {
        if start > 0 && chars[start - 1].is_alphanumeric() {
            return false;
        }
        let country: String = chars[start..].iter().take(2).collect::<String>().to_uppercase();
        let Some(&(_, length)) = IBAN_LENGTHS.iter().find(|(code, _)| *code == country) else {
            return false;
        };
        let mut iban: Vec<char> = country.chars().collect();
        let mut at = start + 2;
        while iban.len() < length && at < chars.len() {
            let c = chars[at];
            if c.is_ascii_alphanumeric() {
                iban.push(c.to_ascii_uppercase());
            } else if !iban_separator(c) {
                break;
            }
            at += 1;
        }
        iban.len() == length
            && iban[2..4].iter().all(char::is_ascii_digit)
            && !chars.get(at).is_some_and(char::is_ascii_alphanumeric)
            && checksum_ok(&iban)
    })
}

/// The IBAN check: the country and check digits moved to the end, letters
/// as numbers (A = 10), the whole mod 97 is 1.
fn checksum_ok(iban: &[char]) -> bool {
    let rearranged = iban[4..].iter().chain(&iban[..4]);
    let mut rest: u32 = 0;
    for c in rearranged {
        let value = match c.to_digit(36) {
            Some(value) => value,
            None => return false,
        };
        rest = if value >= 10 {
            (rest * 100 + value) % 97
        } else {
            (rest * 10 + value) % 97
        };
    }
    rest == 1
}

/// Checks the saved text of artefact `prefix`-`number` of space `space_id`
/// and stores what it proposes, in the caller's transaction: V3 with the
/// kinds found, while the class is below V3 and a kind was found that no
/// person dismissed; nothing otherwise. Never changes the class.
///
/// # Errors
///
/// A database error.
pub async fn propose(prefix: &str, number: u64, space_id: u64, text: &str) -> laravel::Result<()> {
    check(prefix, number, space_id, text, false).await
}

/// As [`propose`] for text added to an artefact whose earlier text stays,
/// such as a ticket's reply: what was proposed before stays proposed.
///
/// # Errors
///
/// A database error.
pub async fn propose_added(prefix: &str, number: u64, space_id: u64, text: &str) -> laravel::Result<()> {
    check(prefix, number, space_id, text, true).await
}

async fn check(prefix: &str, number: u64, space_id: u64, text: &str, keep: bool) -> laravel::Result<()> {
    let class = classes_of(prefix, &[number])
        .await?
        .remove(&number)
        .unwrap_or(UNCLASSED);
    if class >= PROPOSED {
        return Ok(());
    }
    let names: Vec<String> = User::query().pluck(User::name).await?;
    let found = findings(text, &names);
    lock(prefix, number).await?;
    let row = ArtifactClass::query()
        .filter(ArtifactClass::artifact_prefix.eq(prefix) & ArtifactClass::artifact_number.eq(number))
        .first()
        .await?;
    let dismissed = kinds_of(row.as_ref().and_then(|row| row.proposal_dismissed.as_deref()));
    let mut kinds: BTreeSet<String> = found.iter().map(|kind| kind.key().to_owned()).collect();
    if keep {
        kinds.extend(kinds_of(row.as_ref().and_then(|row| row.proposal.as_deref())));
    }
    let proposal = kinds
        .iter()
        .any(|kind| !dismissed.contains(kind))
        .then(|| kinds.into_iter().collect::<Vec<_>>().join(","));
    if row.is_none() && proposal.is_none() {
        return Ok(());
    }
    let (now, unclassed) = (laravel::now().timestamp(), UNCLASSED.to_string());
    db::query!(
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, proposal, created_at, updated_at) \
         VALUES ({prefix}, {number}, {space_id}, {unclassed}, {unclassed}, {proposal}, {now}, {now}) \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET \
            proposal = CASE WHEN artifact_classes.class = 'V3' THEN NULL ELSE EXCLUDED.proposal END, \
            updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

/// `user_id`, who may edit artefact `reference`, dismisses what the check
/// proposes, naming the kinds they were shown (`shown`, comma separated):
/// the class stays, and those kinds propose nothing again; a kind found
/// later proposes again.
///
/// # Errors
///
/// `404` for an artefact the user does not see or without a proposal;
/// `403` without the right to edit; `409` when the proposal holds other
/// kinds than shown (something was found since); a database error.
pub async fn dismiss(user_id: u64, reference: &str, shown: &str) -> laravel::Result<ClassView> {
    let (kind, number) = classed_reference(reference)?;
    crate::v4_flags::ensure_visible(user_id, kind.prefix, number).await?;
    if !(kind.may_edit)(user_id, number).await? {
        return Err(laravel::abort(403));
    }
    let prefix = kind.prefix;
    let shown = kinds_of(Some(shown));
    db::transaction(async |_| {
        lock(prefix, number).await?;
        let Some(proposal) = view(prefix, number).await?.proposal else {
            return Err(laravel::abort_with(404, "nothing is proposed for this artefact"));
        };
        let proposed: BTreeSet<String> = proposal.kinds.into_iter().collect();
        if proposed != shown {
            return Err(laravel::abort_with(
                409,
                "the proposal changed since it was shown: read it again and decide on what it names now",
            ));
        }
        let row = ArtifactClass::query()
            .filter(ArtifactClass::artifact_prefix.eq(prefix) & ArtifactClass::artifact_number.eq(number))
            .first()
            .await?;
        let mut dismissed = kinds_of(row.as_ref().and_then(|row| row.proposal_dismissed.as_deref()));
        dismissed.extend(proposed);
        let dismissed = dismissed.into_iter().collect::<Vec<_>>().join(",");
        let now = laravel::now().timestamp();
        db::query!(
            "UPDATE artifact_classes SET proposal = NULL, proposal_dismissed = {dismissed}, updated_at = {now} \
             WHERE artifact_prefix = {prefix} AND artifact_number = {number}"
        )
        .statement()
        .await?;
        Ok(())
    })
    .await?;
    view(prefix, number).await
}

/// Locks the class row of `prefix`-`number`, if there is one, until the
/// caller's transaction ends: a check and a dismissal never interleave.
async fn lock(prefix: &str, number: u64) -> laravel::Result<()> {
    let _: Option<i64> = db::query!(
        "SELECT id FROM artifact_classes WHERE artifact_prefix = {prefix} AND artifact_number = {number} FOR UPDATE"
    )
    .scalar()
    .await?;
    Ok(())
}

/// The kinds of a stored list.
fn kinds_of(stored: Option<&str>) -> BTreeSet<String> {
    stored
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Kind, findings};

    fn kinds(text: &str) -> Vec<Kind> {
        findings(text, &["Erika Mustermann".to_owned(), "Solo".to_owned()])
            .into_iter()
            .collect()
    }

    #[test]
    fn each_kind_is_found() {
        assert_eq!(kinds("Rückfrage an Erika Mustermann."), [Kind::Name]);
        assert_eq!(kinds("Matrikelnummer 4711234 falsch"), [Kind::Matriculation]);
        assert_eq!(kinds("Matr.-Nr.: 123456"), [Kind::Matriculation]);
        assert_eq!(kinds("Bitte an erika@example.org schreiben"), [Kind::Mail]);
        assert_eq!(kinds("geb. 03.04.1999 in Münster"), [Kind::BirthDate]);
        assert_eq!(kinds("Geburtsdatum: 1999-04-03"), [Kind::BirthDate]);
        assert_eq!(kinds("IBAN DE89 3704 0044 0532 0130 00 bitte"), [Kind::Iban]);
        assert_eq!(kinds("IBAN DE89370400440532013000"), [Kind::Iban]);
    }

    #[test]
    fn names_ignore_case_spacing_umlauts_and_order() {
        for text in [
            "erika mustermann",
            "ERIKA MUSTERMANN",
            "Erika\nMustermann",
            "Erika  Mustermann",
            "Mustermann, Erika",
            "Erika Mustermanns Antrag",
        ] {
            assert_eq!(kinds(text), [Kind::Name], "{text}");
        }
        let names = ["Jörg Müller".to_owned()];
        assert!(findings("Joerg Mueller fragt", &names).contains(&Kind::Name));
        assert!(findings("JÖRG MÜLLER fragt", &names).contains(&Kind::Name));
    }

    #[test]
    fn more_dates_mails_and_ibans_are_found() {
        for (text, kind) in [
            ("date of birth: 04/03/1999", Kind::BirthDate),
            ("geb. 3. April 1999", Kind::BirthDate),
            ("DOB 01.02.2000", Kind::BirthDate),
            ("jürgen@uni-münster.de", Kind::Mail),
            ("IBAN DE89\u{a0}3704\u{a0}0044\u{a0}0532\u{a0}0130\u{a0}00", Kind::Iban),
            ("IBAN DE89-3704-0044-0532-0130-00", Kind::Iban),
            ("GB82 WEST 1234 5698 7654 32", Kind::Iban),
            ("NL91ABNA0417164300", Kind::Iban),
        ] {
            assert_eq!(kinds(text), [kind], "{text}");
        }
    }

    #[test]
    fn look_alikes_are_not_found() {
        // A name of one word, a name inside a longer word, a meeting date,
        // a number without the keyword, an IBAN with a wrong check sum, an
        // @ without a domain.
        assert!(kinds("Solo spielt mit Erika Mustermannshausen.").is_empty());
        assert!(kinds("Treffen am 03.04.2027, Raum 1234567").is_empty());
        assert!(kinds("IBAN DE88 3704 0044 0532 0130 00").is_empty());
        assert!(kinds("@team bitte prüfen, a@b").is_empty());
        assert!(kinds("Matrikel ist Pflicht, siehe Ticket 12").is_empty());
        assert!(kinds("geboren wurde die Idee 2020").is_empty());
        // Parts of longer numbers, a postal code, a git remote, an image.
        assert!(kinds("Matrikel ist Pflicht, siehe Ticket 1234567890").is_empty());
        assert!(kinds("Matrikelnr. 1234567890123").is_empty());
        assert!(kinds("Matrikelnummer fehlt, 48143 Münster").is_empty());
        assert!(kinds("geb. 123.04.1999").is_empty());
        assert!(kinds("git@gitlab.example.org:group/repo.git").is_empty());
        assert!(kinds("Bild logo@2x.png").is_empty());
    }

    #[test]
    fn impossible_dates_are_not_birth_dates() {
        // A day or month out of range, a year before 1900, a day of three
        // digits, the month word without the day's dot.
        for text in [
            "geb. 31.13.1999",
            "geb. 1.4.1850",
            "geb. 1999-13-01",
            "geb. 1999-01-40",
            "geb. 1999-01-010",
            "geb. 1850-01-01",
            "geb. 3 April 1999",
        ] {
            assert!(kinds(text).is_empty(), "{text}");
        }
        assert_eq!(kinds("geb. 1999-12-31"), [Kind::BirthDate]);
    }

    #[test]
    fn a_number_far_after_its_keyword_is_no_matriculation() {
        let far = format!("Matrikel{}1234567", " ".repeat(40));
        assert!(kinds(&far).is_empty());
        let near = format!("Matrikel{}1234567", " ".repeat(20));
        assert_eq!(kinds(&near), [Kind::Matriculation]);
    }

    #[test]
    fn more_look_alikes_are_not_found() {
        // A month word without a day's dot or year, a two-digit year, an
        // address without a local part, an IBAN with other separators or
        // inside a word.
        for text in [
            "geb. 3. Tag 1999",
            "geb. 3. April 99",
            "Kontakt: @uni-muenster.de",
            "IBAN DE89/3704/0044/0532/0130/00",
            "XDE89370400440532013000",
        ] {
            assert!(kinds(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn an_iban_with_many_letters_is_found() {
        assert_eq!(kinds("IBAN MT84 MALT 0110 0001 2345 MTLC AST0 01S"), [Kind::Iban]);
    }

    #[test]
    fn keys_are_stable() {
        let all = [Kind::Name, Kind::Matriculation, Kind::Mail, Kind::BirthDate, Kind::Iban];
        let keys: Vec<&str> = all.iter().map(|kind| kind.key()).collect();
        assert_eq!(keys, ["name", "matriculation", "mail", "birth_date", "iban"]);
    }
}
