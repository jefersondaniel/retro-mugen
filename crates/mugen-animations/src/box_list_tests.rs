//! Box lists that aren't written as their headers count: each list ends at the first line that
//! isn't a box line, as in Ikemen-GO, and what was read otherwise than as written is told once, by
//! action and line.

use mugen_geometry::IVec2;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::*;

fn animations(source: &str) -> AnimationFile {
    AnimationFile::from_text(&TextFile::parse(source))
}

fn corners(x1: i32, y1: i32, x2: i32, y2: i32) -> CollisionBox {
    CollisionBox::between(IVec2::new(x1, y1), IVec2::new(x2, y2))
}

fn problem(action: i32, line: u32, problem: BoxListProblem) -> ActionProblem {
    ActionProblem { action, line, problem }
}

#[test]
fn a_short_list_keeps_its_boxes_and_the_element_after_it() {
    let source = "\
[Begin Action 5]
Clsn2: 2
 Clsn2[0] = -10, 0, 10, -80
0,0, 0,0, 3
0,1, 0,0, 4
";
    let file = animations(source);
    let animation = file.get(5).unwrap();
    let [first, second] = animation.elements() else {
        panic!("two elements")
    };
    assert_eq!(
        first.sprite,
        SpriteId::new(0, 0),
        "the element isn't taken as a box line"
    );
    assert_eq!(first.hurt_boxes, [corners(-10, 0, 10, -80)]);
    assert!(second.hurt_boxes.is_empty());
    assert_eq!(animation.total_time(), Some(7), "the timing is the file's");
    assert_eq!(
        file.problems(),
        [problem(5, 2, BoxListProblem::ShortList { counted: 2, read: 1 })]
    );
}

#[test]
fn a_list_stops_before_a_loop_start_an_interpolation_or_another_header() {
    let source = "\
[Begin Action 5]
0,0, 0,0, 1
Clsn1: 2
Loopstart
Clsn2: 3
 Clsn2[0] = 0, 0, 1, 1
Interpolate Offset
Clsn1: 1
 Clsn1[0] = 2, 2, 3, 3
0,1, 4,0, 1
";
    let file = animations(source);
    let animation = file.get(5).unwrap();
    assert_eq!(animation.loop_start(), 1);
    let second = &animation.elements()[1];
    assert!(second.interpolation.offset);
    assert_eq!(second.hurt_boxes, [corners(0, 0, 1, 1)]);
    assert_eq!(
        second.attack_boxes,
        [corners(2, 2, 3, 3)],
        "the later list of a kind wins"
    );
    assert_eq!(
        file.problems(),
        [
            problem(5, 3, BoxListProblem::ShortList { counted: 2, read: 0 }),
            problem(5, 5, BoxListProblem::ShortList { counted: 3, read: 1 }),
        ]
    );
}

#[test]
fn a_box_line_past_its_lists_count_is_left_out() {
    let source = "\
[Begin Action 5]
Clsn1: 1
 Clsn1[0] = 0, 0, 5, 5
 Clsn1[1] = 1, 1, 6, 6
0,0, 0,0, 3
Clsn1[0] = 7, 7, 8, 8
0,1, 0,0, 3
";
    let file = animations(source);
    let [first, second] = file.get(5).unwrap().elements() else {
        panic!("two elements")
    };
    assert_eq!(first.attack_boxes, [corners(0, 0, 5, 5)]);
    assert!(second.attack_boxes.is_empty(), "a box line with no list lists nothing");
    assert_eq!(
        file.problems(),
        [
            problem(5, 4, BoxListProblem::BoxOutsideList),
            problem(5, 6, BoxListProblem::BoxOutsideList),
        ]
    );
}

#[test]
fn a_box_line_without_four_numbers_is_one_of_its_lists_lines_left_out() {
    let source = "\
[Begin Action 5]
Clsn2: 3
 Clsn2[0] = 1, 2, 3
 Clsn2[1] 0, 0, 4, 4
 Clsn2[2] = 0, 0, 4, 4
0,0, 0,0, 1
Clsn2: 1
 x = 9, 9, 9, 9
0,1, 0,0, 1
";
    let file = animations(source);
    let [first, second] = file.get(5).unwrap().elements() else {
        panic!("two elements")
    };
    assert_eq!(first.hurt_boxes, [corners(0, 0, 4, 4)]);
    assert!(
        second.hurt_boxes.is_empty(),
        "a line with `=` but no `Clsn` isn't a box line"
    );
    assert_eq!(second.sprite, SpriteId::new(0, 1));
    assert_eq!(
        file.problems(),
        [
            problem(5, 3, BoxListProblem::MalformedBox),
            problem(5, 4, BoxListProblem::MalformedBox),
            problem(5, 7, BoxListProblem::ShortList { counted: 1, read: 0 }),
        ]
    );
}

#[test]
fn a_count_that_isnt_a_number_of_lines_takes_the_box_lines_after_it() {
    let source = "\
[Begin Action 5]
Clsn2: -3
 Clsn2[0] = 0, 0, 1, 1
 Clsn2[1] = 2, 2, 3, 3
0,0, 0,0, 1
Clsn1: many
0,1, 0,0, 1
";
    let file = animations(source);
    let [first, second] = file.get(5).unwrap().elements() else {
        panic!("two elements")
    };
    assert_eq!(first.hurt_boxes, [corners(0, 0, 1, 1), corners(2, 2, 3, 3)]);
    assert!(second.attack_boxes.is_empty());
    assert_eq!(
        file.problems(),
        [
            problem(5, 2, BoxListProblem::UnreadableCount),
            problem(5, 6, BoxListProblem::UnreadableCount),
        ]
    );
}

#[test]
fn an_incomplete_default_list_is_the_default_with_the_boxes_it_has_even_none() {
    let source = "\
[Begin Action 5]
Clsn2Default: 2
 Clsn2[0] = 0, 0, 4, 4
0,0, 0,0, 1
0,1, 0,0, 1
Clsn2Default: 1
0,2, 0,0, 1
0,3, 0,0, 1

[Begin Action 6]
Clsn2Default: 1
 Clsn2[0] = 0, 0, 4, 4
0,0, 0,0, 1
Clsn2Default: 0
0,2, 0,0, 1
0,3, 0,0, 1
";
    let file = animations(source);
    let hurt_boxes = |number| -> Vec<Vec<CollisionBox>> {
        file.get(number)
            .unwrap()
            .elements()
            .iter()
            .map(|element| element.hurt_boxes.clone())
            .collect()
    };
    let one = vec![corners(0, 0, 4, 4)];
    assert_eq!(hurt_boxes(5), [one.clone(), one.clone(), vec![], vec![]]);
    // A default list left with no boxes is as one written empty.
    assert_eq!(hurt_boxes(6)[1..], hurt_boxes(5)[2..]);
    assert_eq!(
        file.problems(),
        [
            problem(5, 2, BoxListProblem::ShortList { counted: 2, read: 1 }),
            problem(5, 6, BoxListProblem::ShortList { counted: 1, read: 0 }),
        ]
    );
}

#[test]
fn a_list_after_the_last_element_is_harmless_and_told_of_by_nobody() {
    let source = "\
[Begin Action 7]
0,0, 0,0, 2
Clsn2: 3
 Clsn2[0] = 1, 2, 3
Clsn1[0] = 0, 0, 1, 1

[Begin Action 8]
Clsn2: 2
";
    let file = animations(source);
    assert_eq!(file.len(), 1, "an action of no elements is still left out");
    let animation = file.get(7).unwrap();
    assert_eq!(animation.elements().len(), 1);
    assert!(animation.elements()[0].hurt_boxes.is_empty());
    assert_eq!(animation.total_time(), Some(2));
    assert!(file.problems().is_empty());
}

#[test]
fn a_well_formed_file_reads_as_written_and_tells_of_nothing() {
    // Any case and spacing, and a fifth number.
    let source = "\
[Begin Action 0]
CLSN2DEFAULT: 2
  clsn2[1]=-10,0,10,-80
  Clsn2[1] = 3, -9, 7, -1, 99
Clsn1:1
 Clsn1[7] = 5, 6, -5, -6
0,0, 0,0, 4
Clsn2: 0
0,1, 0,0, 4
0,2, 0,0, 4
Clsn2: 1
 Clsn2[0] = 0, 0, 1, 1
";
    let file = animations(source);
    let [first, second, third] = file.get(0).unwrap().elements() else {
        panic!("three elements")
    };
    assert_eq!(
        first.hurt_boxes,
        [corners(3, -9, 7, -1), corners(-10, 0, 10, -80)],
        "a repeated index goes to the first free place"
    );
    assert_eq!(
        first.attack_boxes,
        [corners(-5, -6, 5, 6)],
        "and so does one past the count"
    );
    assert!(
        second.hurt_boxes.is_empty(),
        "an empty list is an element's own, with no boxes"
    );
    assert_eq!(third.hurt_boxes, first.hurt_boxes);
    assert!(third.attack_boxes.is_empty());
    assert!(file.problems().is_empty());
}

#[test]
fn boxes_go_where_their_indices_say() {
    let source = "\
[Begin Action 0]
Clsn2: 3
 Clsn2[2] = 2, 2, 3, 3
 Clsn2[1] = 1, 1, 2, 2
 Clsn2[0] = 0, 0, 1, 1
0,0, 0,0, 1
Clsn2: 3
 Clsn2[1] = 1, 1, 2, 2
 Clsn2[1] = 5, 5, 6, 6
 Clsn2 = 0, 0, 1, 1
0,1, 0,0, 1
Clsn2: 3
 Clsn2[9] = 9, 9, 10, 10
 Clsn2[ 2 ] = 2, 2, 3, 3
 Clsn2[-1] = 7, 7, 8, 8
0,2, 0,0, 1
Clsn2: 3
 Clsn2[2] = 2, 2, 3, 3
 Clsn2[1] = 1, 1, 2, 2
0,3, 0,0, 1
";
    let file = animations(source);
    let hurt_boxes: Vec<_> = (file.get(0).unwrap().elements().iter())
        .map(|element| element.hurt_boxes.clone())
        .collect();
    let numbered = |n: i32| corners(n, n, n + 1, n + 1);
    assert_eq!(
        hurt_boxes[0],
        [numbered(0), numbered(1), numbered(2)],
        "written in reverse"
    );
    assert_eq!(
        hurt_boxes[1],
        [numbered(5), numbered(1), numbered(0)],
        "a repeated index, then none: each to the first free place"
    );
    assert_eq!(
        hurt_boxes[2],
        [numbered(9), numbered(7), numbered(2)],
        "past the count, then a place of its own, then one that isn't an index"
    );
    assert_eq!(
        hurt_boxes[3],
        [numbered(1), numbered(2)],
        "a short list keeps the order of its places"
    );
}

#[test]
fn a_huge_count_takes_room_only_for_the_boxes_written() {
    let source = "\
[Begin Action 5]
Clsn2: 2000000000
 Clsn2[1999999999] = 1, 1, 2, 2
 Clsn2[0] = 0, 0, 1, 1
0,0, 0,0, 3
";
    let file = animations(source);
    let element = &file.get(5).unwrap().elements()[0];
    assert_eq!(
        element.hurt_boxes,
        [corners(0, 0, 1, 1), corners(1, 1, 2, 2)],
        "each box in the place its index names"
    );
    assert_eq!(
        file.problems(),
        [problem(
            5,
            2,
            BoxListProblem::ShortList {
                counted: 2_000_000_000,
                read: 2
            }
        )]
    );
}

#[test]
fn only_the_action_that_stays_of_a_number_is_told_of() {
    let source = "\
[Begin Action 3]
Clsn2: 1
0,0, 0,0, 1
[Begin Action 3]
Clsn2: 1
0,1, 0,0, 1
";
    let file = animations(source);
    assert_eq!(file.get(3).unwrap().elements()[0].sprite, SpriteId::new(0, 0));
    assert_eq!(
        file.problems(),
        [problem(3, 2, BoxListProblem::ShortList { counted: 1, read: 0 })]
    );
}

#[test]
fn a_problem_says_its_action_and_line() {
    let told = problem(200, 57, BoxListProblem::ShortList { counted: 2, read: 1 }).to_string();
    assert_eq!(told, "action 200, line 57: a box list counts 2 lines and ends after 1");
}
