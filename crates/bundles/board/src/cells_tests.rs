use super::{
    Cell, CellError, DEFAULT_LANE, Lane, MAX_CELLS, MAX_LANES, cell_at, check_cell_room, check_cells, check_lanes,
};
use crate::{BoardError, Column};

fn lane(name: &str) -> Lane {
    Lane {
        name: name.to_owned(),
        queue: false,
    }
}

fn cell(lanes: (usize, usize), columns: (usize, usize)) -> Cell {
    Cell {
        name: String::new(),
        lanes,
        columns,
        wip_limit: None,
    }
}

/// Eingang, Analyse, Umsetzung, Review (open), Erledigt (done).
fn columns() -> Vec<Column> {
    ["Eingang", "Analyse", "Umsetzung", "Review"]
        .iter()
        .map(|name| Column::plain(name, false))
        .chain([Column::plain("Erledigt", true)])
        .collect()
}

#[test]
fn limits_and_the_default_lane() {
    assert_eq!((MAX_LANES, MAX_CELLS), (100, 100));
    assert_eq!(DEFAULT_LANE, "Alle Karten");
}

#[test]
fn lanes_are_trimmed_unique_and_bounded() {
    assert_eq!(
        check_lanes(vec![lane(" Dringend "), lane("Geplant")]),
        Ok(vec![lane("Dringend"), lane("Geplant")])
    );
    assert_eq!(check_lanes(vec![]), Err(CellError::LaneCount));
    let many: Vec<Lane> = (0..=MAX_LANES).map(|n| lane(&format!("Z{n}"))).collect();
    assert!(check_lanes(many[..MAX_LANES].to_vec()).is_ok());
    assert_eq!(check_lanes(many), Err(CellError::LaneCount));
    assert_eq!(check_lanes(vec![lane("  ")]), Err(CellError::LaneName));
    assert_eq!(check_lanes(vec![lane(&"x".repeat(61))]), Err(CellError::LaneName));
    assert!(check_lanes(vec![lane(&"x".repeat(60))]).is_ok());
    assert_eq!(
        check_lanes(vec![lane("Wartung"), lane("wartung")]),
        Err(CellError::DuplicateLane("wartung".to_owned()))
    );
}

#[test]
fn a_merged_cell_is_a_rectangle_in_both_directions() {
    let horizontal = cell((0, 0), (0, 1));
    let vertical = cell((0, 2), (3, 3));
    let both = cell((1, 2), (0, 1));
    assert!(check_cells(vec![horizontal.clone(), vertical.clone(), both.clone()], 3, &columns()).is_ok());
    assert_eq!(horizontal.span(), (1, 2));
    assert_eq!(vertical.span(), (3, 1));
    assert_eq!(both.span(), (2, 2));
    assert_eq!(both.anchor(), (1, 0));
    assert!(horizontal.covers(0, 0) && horizontal.covers(0, 1));
    assert!(!horizontal.covers(1, 0) && !horizontal.covers(0, 2));
}

#[test]
fn a_field_belongs_to_the_merged_cell_that_covers_it() {
    let cells = check_cells(
        vec![cell((0, 0), (0, 1)), cell((0, 2), (3, 3)), cell((1, 2), (0, 1))],
        3,
        &columns(),
    )
    .expect("valid");
    assert_eq!(cell_at(&cells, 0, 1), Some(0));
    assert_eq!(cell_at(&cells, 2, 3), Some(1));
    assert_eq!(cell_at(&cells, 2, 0), Some(2));
    assert_eq!(cell_at(&cells, 0, 2), None);
    assert_eq!(cell_at(&cells, 2, 4), None);
}

#[test]
fn merged_cells_stay_inside_do_not_overlap_and_do_not_mix_done() {
    let grid = columns();
    assert_eq!(
        check_cells(vec![cell((0, 0), (0, 0))], 2, &grid),
        Err(CellError::Single)
    );
    for outside in [
        cell((0, 2), (0, 1)),
        cell((1, 0), (0, 1)),
        cell((0, 0), (3, 5)),
        cell((0, 0), (2, 1)),
    ] {
        assert_eq!(check_cells(vec![outside], 2, &grid), Err(CellError::Outside));
    }
    assert_eq!(
        check_cells(vec![cell((0, 1), (1, 2)), cell((1, 1), (2, 3))], 2, &grid),
        Err(CellError::Overlap)
    );
    // Touching is fine.
    assert!(check_cells(vec![cell((0, 1), (1, 2)), cell((0, 1), (3, 3))], 2, &grid).is_ok());
    assert_eq!(
        check_cells(vec![cell((0, 0), (3, 4))], 1, &grid),
        Err(CellError::MixedDone)
    );
}

#[test]
fn merged_cells_have_a_short_name_a_valid_limit_and_a_bounded_count() {
    let grid = columns();
    let named = Cell {
        name: "x".repeat(61),
        ..cell((0, 0), (0, 1))
    };
    assert_eq!(check_cells(vec![named], 1, &grid), Err(CellError::CellName));
    let longest = Cell {
        name: "x".repeat(60),
        ..cell((0, 0), (0, 1))
    };
    assert_eq!(check_cells(vec![longest], 1, &grid).expect("valid")[0].name.len(), 60);
    for limit in [0, 1000] {
        let limited = Cell {
            wip_limit: Some(limit),
            ..cell((0, 0), (0, 1))
        };
        assert_eq!(check_cells(vec![limited], 1, &grid), Err(CellError::Wip));
    }
    let trimmed = Cell {
        name: " Queue ".to_owned(),
        wip_limit: Some(999),
        ..cell((0, 0), (0, 1))
    };
    assert_eq!(check_cells(vec![trimmed], 1, &grid).expect("valid")[0].name, "Queue");
    let most: Vec<Cell> = (0..MAX_CELLS).map(|n| cell((n, n), (0, 1))).collect();
    assert_eq!(check_cells(most, 200, &grid).expect("valid").len(), MAX_CELLS);
    let too_many: Vec<Cell> = (0..=MAX_CELLS).map(|n| cell((n, n), (0, 1))).collect();
    assert_eq!(check_cells(too_many, 200, &grid), Err(CellError::CellCount));
}

#[test]
fn cards_in_a_merged_cell_count_toward_its_own_limit() {
    let queue = Cell {
        name: "Queue".to_owned(),
        wip_limit: Some(2),
        ..cell((0, 0), (0, 1))
    };
    assert_eq!(check_cell_room(&queue, 1), Ok(()));
    assert_eq!(
        check_cell_room(&queue, 2),
        Err(BoardError::CellFull {
            label: "Die verbundene Zelle „Queue“".to_owned(),
            limit: 2
        })
    );
    assert_eq!(
        check_cell_room(&queue, 2).map_err(|error| (error.status(), error.to_string())),
        Err((409, "Die verbundene Zelle „Queue“ ist voll: WIP-Grenze 2.".to_owned()))
    );
    let unnamed = Cell {
        wip_limit: Some(1),
        ..cell((0, 1), (2, 2))
    };
    assert_eq!(
        check_cell_room(&unnamed, 1),
        Err(BoardError::CellFull {
            label: "Die verbundene Zelle".to_owned(),
            limit: 1
        })
    );
    assert_eq!(check_cell_room(&cell((0, 1), (2, 2)), 500), Ok(()));
}
