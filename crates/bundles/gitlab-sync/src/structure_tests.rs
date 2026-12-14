use super::*;
use crate::recorded::{Recorded, block_on};
use ulb_core::org::{Kind, Unit};

fn healthy() -> Structure {
    block_on(fetch(&Recorded::load("healthy"), "ulb/it")).expect("recorded structure")
}

fn paths(projects: &[Project]) -> Vec<&str> {
    projects.iter().map(|p| p.path_with_namespace.as_str()).collect()
}

// req: GRD-10.1
#[test]
fn the_recorded_groups_become_department_teams_and_projects() {
    let structure = healthy();
    assert_eq!(structure.department.group.full_path, "ulb/it");
    assert_eq!(structure.department.group.id, 10);
    assert_eq!(structure.department.group.parent_id, Some(5));
    assert_eq!(
        structure.department.group.web_url,
        "https://git.example.test/groups/ulb/it"
    );
    assert_eq!(paths(&structure.department.projects), vec!["ulb/it/handbook"]);
    assert_eq!(
        structure.problems,
        vec!["project ulb/it/handbook belongs to no team".to_owned()]
    );
}

#[test]
fn a_team_holds_the_projects_of_its_deeper_groups() {
    let structure = healthy();
    let teams: Vec<&str> = structure.teams.iter().map(|t| t.group.full_path.as_str()).collect();
    assert_eq!(teams, vec!["ulb/it/data", "ulb/it/web"], "sorted by path");
    let data = &structure.teams[0];
    assert_eq!(paths(&data.projects), vec!["ulb/it/data/catalog"]);
    assert_eq!(data.subgroups, Vec::<String>::new());
    let web = &structure.teams[1];
    assert_eq!(web.subgroups, vec!["ulb/it/web/tools"]);
    assert_eq!(
        paths(&web.projects),
        vec!["ulb/it/web/portal", "ulb/it/web/tools/cli"],
        "a deeper group's project stays with its team"
    );
    assert_eq!(web.projects[1].group_id, 13);
}

#[test]
fn a_failing_request_fails_the_fetch() {
    assert_eq!(
        block_on(fetch(&Recorded::load("healthy"), "ulb/gone")),
        Err(Failure::NotFound("/groups/ulb%2Fgone".to_owned()))
    );
    assert_eq!(
        block_on(fetch(&Recorded::load("unauthorized"), "ulb/it")),
        Err(Failure::Refused(401))
    );
    assert!(matches!(
        block_on(fetch(&Recorded::load("community"), "ulb/it")),
        Err(Failure::Unreachable(_))
    ));
}

fn group(id: u64, path: &str, parent: Option<u64>) -> Group {
    Group {
        id,
        name: path.to_owned(),
        full_path: path.to_owned(),
        parent_id: parent,
        web_url: String::new(),
    }
}

fn project(id: u64, path: &str, group_id: u64) -> Project {
    Project {
        id,
        name: path.to_owned(),
        path_with_namespace: path.to_owned(),
        web_url: String::new(),
        group_id,
    }
}

#[test]
fn groups_and_projects_outside_the_root_are_problems() {
    let structure = build(
        group(1, "it", None),
        vec![
            group(2, "it/web", Some(1)),
            group(3, "it/web/a/b", Some(4)),
            group(4, "it/web/a", Some(2)),
            group(5, "it/lost", Some(99)),
            group(6, "it/loop-a", Some(7)),
            group(7, "it/loop-b", Some(6)),
        ],
        vec![
            project(10, "it/web/a/b/p", 3),
            project(11, "elsewhere/p", 42),
            project(12, "it/lost/p", 5),
        ],
    );
    assert_eq!(structure.teams.len(), 1);
    assert_eq!(structure.teams[0].subgroups, vec!["it/web/a", "it/web/a/b"]);
    assert_eq!(paths(&structure.teams[0].projects), vec!["it/web/a/b/p"]);
    assert_eq!(
        structure.problems,
        vec![
            "group it/lost is not below the root group".to_owned(),
            "group it/loop-a is not below the root group".to_owned(),
            "group it/loop-b is not below the root group".to_owned(),
            "project elsewhere/p is not below the root group".to_owned(),
            "project it/lost/p is not below the root group".to_owned(),
        ]
    );
}

#[test]
fn department_projects_are_sorted() {
    let structure = build(
        group(1, "it", None),
        Vec::new(),
        vec![project(2, "it/z", 1), project(3, "it/a", 1)],
    );
    assert_eq!(paths(&structure.department.projects), vec!["it/a", "it/z"]);
    assert_eq!(structure.problems.len(), 2);
}

fn kind(key: &str) -> Kind {
    Kind {
        key: key.to_owned(),
        label: key.to_owned(),
        isolated: false,
        owns_services: false,
    }
}

fn unit(id: UnitId, parent: Option<UnitId>) -> Unit {
    Unit {
        id,
        parent,
        kind: "unit".to_owned(),
    }
}

/// 1 library -> 2 department -> 3, 4 teams; 1 -> 5 other division -> 6.
fn tree() -> OrgTree {
    OrgTree::new(
        vec![kind("unit")],
        vec![
            unit(1, None),
            unit(2, Some(1)),
            unit(3, Some(2)),
            unit(4, Some(2)),
            unit(5, Some(1)),
            unit(6, Some(5)),
        ],
        Vec::new(),
    )
    .expect("tree")
}

const DEPARTMENT: Link = Link { unit: 2, group: 10 };

#[test]
fn the_department_is_linked_first_then_its_teams_below_it() {
    let (tree, structure) = (tree(), healthy());
    let web = Link { unit: 3, group: 11 };
    assert_eq!(check_link(&tree, &[], &structure, web), Err(LinkError::DepartmentFirst));
    assert_eq!(check_link(&tree, &[], &structure, DEPARTMENT), Ok(()));
    let links = [DEPARTMENT];
    assert_eq!(check_link(&tree, &links, &structure, web), Ok(()));
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 6, group: 11 }),
        Err(LinkError::OutsideDepartment(6))
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 1, group: 12 }),
        Err(LinkError::OutsideDepartment(1)),
        "a unit above the department is not below it"
    );
}

#[test]
fn links_are_one_to_one_and_only_to_department_or_team() {
    let (tree, structure) = (tree(), healthy());
    let links = [DEPARTMENT, Link { unit: 3, group: 11 }];
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 99, group: 12 }),
        Err(LinkError::UnknownUnit(99))
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 4, group: 13 }),
        Err(LinkError::NotDepartmentOrTeam(13)),
        "a deeper group is part of its team"
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 3, group: 12 }),
        Err(LinkError::UnitLinked(3))
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 4, group: 11 }),
        Err(LinkError::GroupLinked(11))
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 2, group: 12 }),
        Err(LinkError::UnitLinked(2)),
        "the department's unit is no team"
    );
    assert_eq!(
        check_link(&tree, &links, &structure, Link { unit: 4, group: 12 }),
        Ok(())
    );
}

#[test]
fn the_department_is_unlinked_last() {
    let team = Link { unit: 3, group: 11 };
    assert_eq!(
        check_unlink(&[DEPARTMENT, team], DEPARTMENT, true),
        Err(LinkError::TeamsFirst)
    );
    assert_eq!(check_unlink(&[DEPARTMENT, team], team, false), Ok(()));
    assert_eq!(check_unlink(&[DEPARTMENT], DEPARTMENT, true), Ok(()));
}

#[test]
fn stored_links_name_their_units_and_stale_ones_are_problems() {
    let structure = healthy().with_links(&[DEPARTMENT, Link { unit: 4, group: 12 }, Link { unit: 3, group: 77 }]);
    assert_eq!(structure.department.unit_id, Some(2));
    assert_eq!(structure.teams[0].unit_id, Some(4));
    assert_eq!(structure.teams[1].unit_id, None);
    assert_eq!(
        structure.problems.last().map(String::as_str),
        Some("organisation unit 3 is linked to GitLab group 77, which is no longer the department or a team")
    );
}

#[test]
fn link_errors_read_as_sentences() {
    let all = [
        (LinkError::UnknownUnit(9), "no organisation unit 9"),
        (
            LinkError::NotDepartmentOrTeam(13),
            "GitLab group 13 is neither the root group nor one of its direct subgroups",
        ),
        (LinkError::UnitLinked(3), "organisation unit 3 is already linked"),
        (LinkError::GroupLinked(11), "GitLab group 11 is already linked"),
        (
            LinkError::DepartmentFirst,
            "link the department to the root group first",
        ),
        (
            LinkError::OutsideDepartment(6),
            "organisation unit 6 is not below the department's unit",
        ),
        (LinkError::TeamsFirst, "remove the links of the teams first"),
    ];
    for (error, text) in all {
        assert_eq!(error.to_string(), text);
    }
}
