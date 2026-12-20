//! Catalog entities in the command palette and on the search page (#285):
//! by title or name, every entity the zone admits (`entities`, what the
//! page `/catalog` lists to every signed-in account).

use super::{KEY, entities};
use crate::models::User;
use crate::registry::search::{Access, CATALOG_GROUP, Hit, HitsFuture, SearchSource, matches};
use crate::spaces::Space;

/// One part of a catalog path, encoded as `encodeURIComponent` does
/// (`entityPath` in `resources/js/catalog/types.ts`).
pub(super) fn encode(part: &str) -> String {
    let mut encoded = String::new();
    for byte in part.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn find<'a>(_user: &'a User, term: &'a str, _seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        Ok(entities()
            .await?
            .into_iter()
            .filter_map(|entity| {
                let name = entity.reference.name.clone();
                let title = entity
                    .text("metadata.title")
                    .map_or_else(|| name.clone(), str::to_owned);
                (matches(&title, term) || matches(&name, term)).then(|| Hit {
                    href: format!(
                        "/catalog/{}/{}/{}",
                        encode(&entity.reference.kind),
                        encode(&entity.reference.namespace),
                        encode(&name)
                    ),
                    title,
                    space: None,
                    access: Access::Space,
                    class: None,
                })
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: CATALOG_GROUP, find } }

#[cfg(test)]
mod tests {
    use super::encode;

    #[test]
    fn parts_are_encoded_like_the_client() {
        assert_eq!(encode("opac"), "opac");
        assert_eq!(encode("petstore@example.com"), "petstore%40example.com");
        assert_eq!(encode("a b/ü"), "a%20b%2F%C3%BC");
    }
}
