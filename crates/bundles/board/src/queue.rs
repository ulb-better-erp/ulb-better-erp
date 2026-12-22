//! Priority queue lanes (#28, BRD-02): in a lane marked as queue the cards
//! of each place stand in rank order, 1 first. A card without a rank (it
//! came in through GitLab, or the lane just became a queue) stands after
//! the ranked ones, newest first, as on every other lane.

use std::cmp::Ordering;

/// A card of a queue place: its work item id and its stored rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ranked {
    /// The work item.
    pub id: u64,
    /// Its rank, 1 first; `None` unranked.
    pub rank: Option<i32>,
}

/// The queue order: ranked cards by rank, then unranked ones newest
/// (highest id) first; equal ranks newest first too.
#[must_use]
pub fn queue_order(a: &Ranked, b: &Ranked) -> Ordering {
    match (a.rank, b.rank) {
        (Some(x), Some(y)) => x.cmp(&y).then(b.id.cmp(&a.id)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => b.id.cmp(&a.id),
    }
}

/// The new order of a place when card `id` is put at `position` (0 first,
/// past the end or `None`: last) among `others`, the other cards of the
/// place in any order. The result ranks every card 1, 2, 3 ... so ranks
/// never collide.
#[must_use]
pub fn rerank(mut others: Vec<Ranked>, id: u64, position: Option<usize>) -> Vec<(u64, i32)> {
    others.retain(|card| card.id != id);
    others.sort_by(queue_order);
    let mut order: Vec<u64> = others.into_iter().map(|card| card.id).collect();
    let at = position.map_or(order.len(), |position| position.min(order.len()));
    order.insert(at, id);
    (1_i32..).zip(order).map(|(rank, id)| (id, rank)).collect()
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
