use super::*;

const fn card(id: u64, rank: Option<i32>) -> Ranked {
    Ranked { id, rank }
}

#[test]
fn a_queue_stands_in_rank_order_and_unranked_cards_follow_newest_first() {
    let mut cards = [
        card(1, None),
        card(2, Some(2)),
        card(3, None),
        card(4, Some(1)),
        card(5, Some(2)),
    ];
    cards.sort_by(queue_order);
    let ids: Vec<u64> = cards.iter().map(|card| card.id).collect();
    assert_eq!(ids, [4, 5, 2, 3, 1]);
    assert_eq!(queue_order(&card(1, Some(1)), &card(1, Some(1))), Ordering::Equal);
}

#[test]
fn a_card_put_into_a_queue_ranks_the_whole_place_anew() {
    let place = vec![card(10, Some(1)), card(11, Some(2)), card(12, None)];
    assert_eq!(rerank(place.clone(), 99, Some(0)), [(99, 1), (10, 2), (11, 3), (12, 4)]);
    assert_eq!(rerank(place.clone(), 99, Some(2)), [(10, 1), (11, 2), (99, 3), (12, 4)]);
    for last in [None, Some(3), Some(500)] {
        assert_eq!(rerank(place.clone(), 99, last), [(10, 1), (11, 2), (12, 3), (99, 4)]);
    }
    // A card moved within its own place is not counted twice.
    assert_eq!(rerank(place, 11, Some(0)), [(11, 1), (10, 2), (12, 3)]);
    assert_eq!(rerank(vec![], 7, Some(4)), [(7, 1)]);
}
