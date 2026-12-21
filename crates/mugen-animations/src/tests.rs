use mugen_geometry::{IVec2, Vec2};
use mugen_sprites::{Blending, SpriteId};
use mugen_text::TextFile;

use super::*;

fn animations(source: &str) -> AnimationFile {
    AnimationFile::from_text(&TextFile::parse(source))
}

const SOURCE: &str = "\
[Begin Action 010]
Clsn2Default: 1
 Clsn2[0] = 10, 0, -10, -80
0,0, 0,0, 2
Loopstart
Clsn1: 1
 Clsn1[0] = 0,0, 5,5
0,1, 3,-2, 3, H, A1
Interpolate Offset
0,2, 9,0, 1, vh, AS128D64, 2, 2, 45

[Begin Action 10]
5,5, 0,0, 1

[Begin Action 20]
1,0, 0,0, 4
1,1, 0,0, -1
";

#[test]
fn reads_elements_boxes_and_loop_start() {
    let file = animations(SOURCE);
    assert_eq!(file.len(), 2);
    let animation = file.get(10).unwrap();
    assert_eq!(animation.loop_start(), 1);
    assert_eq!(animation.total_time(), Some(6));
    let [first, second, third] = animation.elements() else {
        panic!("three elements")
    };
    assert_eq!(first.hurt_boxes[0].top_left, IVec2::new(-10, -80));
    assert!(first.attack_boxes.is_empty());
    assert_eq!(second.attack_boxes.len(), 1);
    assert_eq!(second.hurt_boxes.len(), 1, "the default carries on");
    assert_eq!(
        second.flip,
        Flip {
            horizontal: true,
            vertical: false
        }
    );
    assert_eq!(second.blending, Blending::ADD_HALF_DESTINATION);
    assert_eq!(third.scale, Vec2::new(2.0, 2.0));
    assert_eq!(third.angle, 45.0);
    assert!(third.interpolation.offset);
    assert!(third.attack_boxes.is_empty(), "explicit boxes apply to one element");
}

#[test]
fn steps_through_elements_and_loops_from_loop_start() {
    let file = animations(SOURCE);
    let animation = file.get(10).unwrap();
    let mut state = AnimationState::new();
    let mut shown = Vec::new();
    for _ in 0..11 {
        state.step(animation);
        shown.push(state.element());
    }
    // 2 ticks of 0, 3 of 1, 1 of 2, then loops from element 1 (period 4).
    assert_eq!(shown, [0, 0, 1, 1, 1, 2, 1, 1, 1, 2, 1]);
}

#[test]
fn stays_on_an_element_that_lasts_forever() {
    let file = animations(SOURCE);
    let animation = file.get(20).unwrap();
    let mut state = AnimationState::new();
    for _ in 0..100 {
        state.step(animation);
    }
    assert_eq!(state.element(), 1);
    assert!(!state.looped());
}

#[test]
fn interpolates_offset_into_the_next_element() {
    let file = animations(SOURCE);
    let animation = file.get(10).unwrap();
    let mut state = AnimationState::new();
    for _ in 0..4 {
        state.step(animation);
    }
    // Element 1 (offset 3,-2, 3 ticks) on its second tick, moving to 9,0.
    let frame = state.frame(animation);
    assert_eq!(frame.sprite, SpriteId::new(0, 1));
    assert_eq!(frame.offset, Vec2::new(5.0, -2.0 + 2.0 / 3.0));
}

#[test]
fn offsets_are_whole_numbers() {
    let file = animations("[Begin Action 1]\n0,0, 1.7,-2.5, 2\nInterpolate Offset\n0,1, 4.9,2.2, 2\n");
    let animation = file.get(1).unwrap();
    let [first, second] = animation.elements() else {
        panic!("two elements")
    };
    assert_eq!(first.offset, Vec2::new(1.0, -2.0), "a written fraction is cut");
    assert_eq!(second.offset, Vec2::new(4.0, 2.0));
    let mut state = AnimationState::new();
    state.step(animation);
    state.step(animation);
    // The first element on its second tick, half way to the second's offset.
    assert_eq!(state.frame(animation).offset, Vec2::new(2.5, 0.0));
}

#[test]
fn a_last_loop_start_with_no_element_after_it_keeps_the_one_before() {
    let file = animations("[Begin Action 1]\n0,0, 0,0, 1\nLoopstart\n0,1, 0,0, 1\n0,2, 0,0, 1\nLoopstart\n");
    let animation = file.get(1).unwrap();
    assert_eq!(
        animation.loop_start(),
        1,
        "the loop start in effect at the last element"
    );
    let mut state = AnimationState::new();
    let shown: Vec<usize> = (0..5)
        .map(|_| {
            state.step(animation);
            state.element()
        })
        .collect();
    assert_eq!(shown, [0, 1, 2, 1, 2]);
    let only_after = animations("[Begin Action 2]\n0,0, 0,0, 1\n0,1, 0,0, 1\nLoopstart\n");
    assert_eq!(
        only_after.get(2).unwrap().loop_start(),
        0,
        "none before: the first element"
    );
}

// Characterization tests: they pin how odd input reads today, so the reader
// can be restructured without changing behaviour.

#[test]
fn an_action_number_without_digits_reads_as_zero() {
    let file = animations("[Begin Action abc]\n1,2, 0,0, 3\n[Begin Action]\n9,9, 0,0, 1\n");
    assert_eq!(file.len(), 1);
    assert_eq!(file.get(0).unwrap().elements()[0].sprite, SpriteId::new(1, 2));
}

#[test]
fn an_action_without_elements_takes_those_of_the_next_action() {
    let source = "\
[Begin Action 5]
Loopstart
[Begin Action 6]
[Info]
[Begin Action 7]
1,0, 0,0, 2
Loopstart
1,1, 0,0, 3
[Begin Action 8]
";
    let file = animations(source);
    let numbers: Vec<i32> = file.iter().map(|animation| animation.number).collect();
    assert_eq!(
        numbers,
        [5, 6, 7],
        "with no action after it, one without elements is left out"
    );
    let seven = file.get(7).unwrap();
    for number in [5, 6] {
        let taken = file.get(number).unwrap();
        assert_eq!(taken.number, number);
        assert_eq!(taken.elements(), seven.elements());
        assert_eq!(taken.loop_start(), 1);
        assert_eq!(taken.total_time(), Some(5));
    }
}

#[test]
fn optional_element_fields_keep_their_defaults_when_missing_or_left_blank() {
    let source = "\
[Begin Action 1]
1,2, 0,0, 3
1,2, 0,0, 3, , , , ,
1,2, 0,0, 3,,,2
1,2, 0,0, 3,,,, 0.5, 30
";
    let file = animations(source);
    let [missing, blank, only_x, written] = file.get(1).unwrap().elements() else {
        panic!("four elements")
    };
    for element in [missing, blank] {
        assert_eq!(element.flip, Flip::default());
        assert_eq!(element.blending, Blending::None);
        assert_eq!(element.scale, Vec2::ONE);
        assert_eq!(element.angle, 0.0);
    }
    assert_eq!(only_x.scale, Vec2::new(2.0, 1.0));
    assert_eq!(written.scale, Vec2::new(1.0, 0.5));
    assert_eq!(written.angle, 30.0);
}

#[test]
fn element_start_times_add_up_and_a_late_loop_start_falls_back_to_zero() {
    let file = animations("[Begin Action 1]\n0,0, 0,0, 2\n0,1, 0,0, 3\nLoopstart\n");
    let animation = file.get(1).unwrap();
    assert_eq!(animation.loop_start(), 0);
    assert_eq!(animation.total_time(), Some(5));
    let mut state = AnimationState::new();
    let shown: Vec<usize> = (0..6)
        .map(|_| {
            state.step(animation);
            state.element()
        })
        .collect();
    assert_eq!(shown, [0, 0, 1, 1, 1, 0]);
}

#[test]
fn box_lists_end_at_their_count_or_at_the_first_line_that_isnt_a_box() {
    let source = "\
[Begin Action 1]
Clsn1Default: 1
 Clsn1[0] = 5, 6, -5, -6
clsn2: -3
0,0, 0,0, 1
Clsn2: 2
 Clsn2[0] = 1, 2, 3
1,1, 0,0, 1
2,2, 0,0, 1
";
    let file = animations(source);
    let [first, second, third] = file.get(1).unwrap().elements() else {
        panic!("three elements")
    };
    assert_eq!(
        first.attack_boxes,
        [CollisionBox {
            top_left: IVec2::new(-5, -6),
            bottom_right: IVec2::new(5, 6)
        }]
    );
    assert!(
        first.hurt_boxes.is_empty(),
        "a count that isn't a number, with no box lines after it"
    );
    // `Clsn2: 2` ends before the element line, which stays an element; its short box line is
    // one of its lines, left out.
    assert_eq!(second.sprite, SpriteId::new(1, 1));
    assert!(second.hurt_boxes.is_empty());
    assert_eq!(second.attack_boxes.len(), 1, "the default carries on");
    assert_eq!(third.sprite, SpriteId::new(2, 2));
    assert_eq!(
        file.problems(),
        [
            ActionProblem {
                action: 1,
                line: 4,
                problem: BoxListProblem::UnreadableCount
            },
            ActionProblem {
                action: 1,
                line: 6,
                problem: BoxListProblem::ShortList { counted: 2, read: 1 }
            },
            ActionProblem {
                action: 1,
                line: 7,
                problem: BoxListProblem::MalformedBox
            },
        ]
    );
}

#[test]
fn interpolation_applies_to_the_next_element_only() {
    let source = "\
[Begin Action 1]
interpolate scale
INTERPOLATE ANGLE
Interpolate Blend
Interpolate Unknown
0,0, 0,0, 1
0,1, 0,0, 1
";
    let file = animations(source);
    let [first, second] = file.get(1).unwrap().elements() else {
        panic!("two elements")
    };
    assert_eq!(
        first.interpolation,
        Interpolation {
            offset: false,
            blending: true,
            scale: true,
            angle: true
        }
    );
    assert_eq!(second.interpolation, Interpolation::default());
}

#[test]
fn among_actions_of_one_number_the_first_stays() {
    let source = "\
[Begin Action 3]
0,0, 0,0, 1
[Begin Action 3]
0,1, 0,0, 1
[Begin Action 4]
[Begin Action 3]
0,2, 0,0, 1
[Begin Action 1]
[Begin Action 1]
0,3, 0,0, 1
";
    let file = animations(source);
    let sprite_of = |number: i32| file.at(file.index_of(number).unwrap()).elements()[0].sprite;
    assert_eq!(file.len(), 3);
    assert_eq!(sprite_of(3), SpriteId::new(0, 0));
    // Action 4 has none: the next action is a later 3, which gives the first 3's elements.
    assert_eq!(sprite_of(4), SpriteId::new(0, 0));
    // The first 1 has none: the next action, the second 1, gives its own.
    assert_eq!(sprite_of(1), SpriteId::new(0, 3));
    assert_eq!(file.lowest().unwrap().number, 1);
    assert_eq!(file.index_of(2), None);
}

/// The times: the tick of a change reads minus the whole length, the one after its last
/// element reads 0, and after a loop the time doesn't show the loop's first tick again.
#[test]
fn its_time_reads_from_the_end_and_skips_the_loops_first_tick() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\nLoopstart\n1,1, 0,0, 3\n");
    let animation = file.get(1).unwrap();
    let mut state = AnimationState::new();
    assert_eq!(state.animation_time(animation), -5);
    assert_eq!(state.element_time(animation, 1), Some(0));
    assert_eq!(state.element_time(animation, 2), Some(-2));
    assert_eq!(state.element_time(animation, 3), None);
    let mut read = Vec::new();
    for _ in 0..7 {
        state.step(animation);
        read.push((
            state.animation_time(animation),
            state.element_time(animation, 2).unwrap(),
        ));
    }
    assert_eq!(read[4], (0, 3), "the tick after its last");
    assert_eq!(read[5], (-2, 1), "back at the loop, one past its start");
    assert_eq!(read[6], (-1, 2));
}

#[test]
fn an_animation_that_never_ends_never_reads_zero() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\n1,1, 0,0, -1\n");
    let animation = file.get(1).unwrap();
    let mut state = AnimationState::new();
    assert_eq!(state.animation_time(animation), 1);
    for _ in 0..50 {
        state.step(animation);
        assert!(state.animation_time(animation) > 0);
    }
}

#[test]
fn it_can_start_from_an_element_and_say_which_comes_when() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\nLoopstart\n1,1, 0,0, 3\n1,2, 0,0, 1\n");
    let animation = file.get(1).unwrap();
    let state = AnimationState::at_element(animation, 2);
    assert_eq!(state.element_time(animation, 2), Some(0));
    let mut stepped = state;
    stepped.step(animation);
    assert_eq!(stepped.element(), 1);
    assert_eq!(AnimationState::at_element(animation, 9), AnimationState::new());
    assert_eq!(AnimationState::at_element(animation, 0), AnimationState::new());
    let start = AnimationState::new();
    assert_eq!(start.element_number_at(animation, 0), Some(1));
    assert_eq!(start.element_number_at(animation, 2), Some(2));
    assert_eq!(start.element_number_at(animation, 5), Some(3));
    assert_eq!(start.element_number_at(animation, 6), Some(2), "wrapped into the loop");
    assert_eq!(start.element_number_at(animation, -1), None);
}

#[test]
fn element_numbers_and_offsets_at_the_ends_of_an_i32_dont_overflow() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\nLoopstart\n1,1, 0,0, 3\n1,2, 0,0, 1\n");
    let animation = file.get(1).unwrap();
    assert_eq!(AnimationState::at_element(animation, i32::MIN), AnimationState::new());
    assert_eq!(AnimationState::new().element_time(animation, i32::MIN), None);
    let mut later = AnimationState::new();
    later.step(animation);
    later.step(animation);
    assert!(later.element_number_at(animation, i32::MAX).is_some());
    assert_eq!(later.element_number_at(animation, i32::MIN), None);
}

#[test]
fn a_collision_table_finds_each_elements_boxes_from_where_its_action_starts() {
    let file = animations(SOURCE);
    let table = CollisionTable::new(&file, Vec2::ONE);
    // Action 10 is the first of the file, so its elements start at 0; action 20 comes after
    // action 10's three.
    let first = table.first_element(file.index_of(10).unwrap());
    assert_eq!(first, 0);
    assert_eq!(table.first_element(file.index_of(20).unwrap()), 3);
    let opening = table.element(first);
    assert!(!opening.has_attack());
    assert_eq!(
        table.hurt_boxes(opening),
        &[CollisionBox::between(IVec2::new(-10, -80), IVec2::new(10, 0))]
    );
    let attacking = table.element(first + 1);
    assert_eq!(
        table.attack_boxes(attacking),
        &[CollisionBox::between(IVec2::new(0, 0), IVec2::new(5, 5))]
    );
    // The default box goes on with the elements after it.
    assert_eq!(table.hurt_boxes(attacking).len(), 1);
    assert!(!table.element(3).has_hurt());
}

#[test]
fn a_collision_table_scales_each_edge_to_the_nearest_whole_unit() {
    let file = animations("[Begin Action 1]\nClsn2: 1\n Clsn2[0] = -5, -11, 3, 0\n0,0, 0,0, 1\n");
    let hurt = |factors: Vec2| {
        let table = CollisionTable::new(&file, factors);
        let element = table.element(table.first_element(0));
        (table.hurt_boxes(element).to_vec(), element.hurt_bounds)
    };
    let corners = |left, top, right, bottom| CollisionBox::between(IVec2::new(left, top), IVec2::new(right, bottom));
    assert_eq!(hurt(Vec2::ONE), (vec![corners(-5, -11, 3, 0)], corners(-5, -11, 3, 0)));
    // -7.5, -16.5 and 4.5: a half goes away from 0.
    assert_eq!(hurt(Vec2::splat(1.5)).0, [corners(-8, -17, 5, 0)]);
    // -1.25, -2.75 and 0.75.
    assert_eq!(hurt(Vec2::splat(0.25)).0, [corners(-1, -3, 1, 0)]);
    // A factor below 0 swaps the edges.
    assert_eq!(hurt(Vec2::new(-1.0, 1.0)).0, [corners(-3, -11, 5, 0)]);
}

#[test]
fn the_total_time_starts_again_from_minus_one_at_a_minus_one_and_adds_every_other_time() {
    // As an action is summed, for playing it and for explods that go with it and sparks.
    let summed = |times: &[i32]| {
        let lines: String = times.iter().map(|time| format!("0,0, 0,0, {time}\n")).collect();
        animations(&format!("[Begin Action 1]\n{lines}"))
            .get(1)
            .unwrap()
            .total_time_or_never()
    };
    assert_eq!(summed(&[4, 3]), 7, "the total time");
    assert_eq!(summed(&[4, -1]), -1, "ending on a -1 never ends");
    assert_eq!(summed(&[-1]), -1);
    assert_eq!(summed(&[4, -1, 3]), 2, "what follows a -1 adds to it");
    assert_eq!(summed(&[4, -1, 1]), 0);
    assert_eq!(summed(&[4, -1, 3, -1]), -1, "the last -1 starts it again");
    assert_eq!(summed(&[4, -2, 3]), 5, "any other time below 0 is added");
    assert_eq!(Animation::single_sprite(SpriteId::new(0, 0)).total_time_or_never(), -1);
}

#[test]
fn an_action_with_a_minus_one_before_its_last_element_plays_by_its_summed_time() {
    // An action timed 4, -1, 3 shows its first element and never its second.
    let file = animations("[Begin Action 1]\n1,0, 0,0, 4\n1,1, 0,0, -1\n1,2, 0,0, 3\n");
    let animation = file.get(1).unwrap();
    assert_eq!(animation.total_time(), Some(2));
    let mut state = AnimationState::new();
    let mut shown = Vec::new();
    let mut times = Vec::new();
    for _ in 0..6 {
        state.step(animation);
        shown.push(state.element());
        times.push(state.animation_time(animation));
    }
    assert_eq!(shown, [0; 6], "only the first element shows");
    assert_eq!(times, [-1, 0, -1, 0, -1, 0]);
    // A time below 0 counts as 0 where elements start, so the one after the -1 starts where the
    // -1 does, 4 ticks in: the time, back at 2, is 2 before both.
    assert_eq!(state.element_time(animation, 1), Some(2));
    assert_eq!(state.element_time(animation, 2), Some(-2));
    assert_eq!(state.element_time(animation, 3), Some(-2));
}

#[test]
fn starts_that_go_down_show_the_last_element_started() {
    // An action timed 4, -1, 10.
    let file = animations("[Begin Action 1]\n1,0, 0,0, 4\n1,1, 0,0, -1\n1,2, 0,0, 10\n");
    let animation = file.get(1).unwrap();
    let mut state = AnimationState::new();
    let shown: Vec<usize> = (0..11)
        .map(|_| {
            state.step(animation);
            state.element()
        })
        .collect();
    assert_eq!(shown, [0, 0, 0, 0, 2, 2, 2, 2, 2, 0, 0]);
}

#[test]
fn a_loop_back_to_a_time_below_0_shows_the_first_element_on_one_tick_of_each_loop() {
    // Timed 2, -3, then 4 from the loop start: the loop goes back to the time -1, and the
    // element timed -3 never shows.
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\n1,1, 0,0, -3\nLoopstart\n1,2, 0,0, 4\n");
    let animation = file.get(1).unwrap();
    assert_eq!(animation.total_time(), Some(3));
    assert_eq!(animation.loop_start_time(), -1);
    let mut state = AnimationState::new();
    let mut shown = Vec::new();
    let mut times = Vec::new();
    for _ in 0..11 {
        state.step(animation);
        shown.push(state.element());
        times.push(state.animation_time(animation));
    }
    assert_eq!(shown, [0, 0, 0, 2, 2, 2, 0, 2, 2, 2, 0]);
    assert_eq!(times, [-2, -1, 0, -3, -2, -1, 0, -3, -2, -1, 0]);
}

#[test]
fn elements_timed_0_or_below_never_show_and_start_where_the_next_one_does() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 3\n1,1, 0,0, 0\n1,2, 0,0, -2\n1,3, 0,0, 4\n");
    let animation = file.get(1).unwrap();
    let start = AnimationState::new();
    let element_times: Vec<Option<i32>> = (1..=4).map(|number| start.element_time(animation, number)).collect();
    assert_eq!(element_times, [Some(0), Some(-3), Some(-3), Some(-3)]);
    let mut state = AnimationState::new();
    let shown: Vec<usize> = (0..8)
        .map(|_| {
            state.step(animation);
            state.element()
        })
        .collect();
    // The -2 counts in the action's length, 5, so the last element shows for 2 ticks.
    assert_eq!(shown, [0, 0, 0, 3, 3, 0, 0, 0]);
    // Started at the element timed -2, it shows the next one, from where that starts.
    let started = AnimationState::at_element(animation, 3);
    assert_eq!(started.element(), 3);
    assert_eq!(started.element_time(animation, 4), Some(0));
}

#[test]
fn which_element_shows_is_told_back_to_the_loop_start_and_forward_through_many_loops() {
    let file = animations("[Begin Action 1]\n1,0, 0,0, 2\nLoopstart\n1,1, 0,0, 3\n1,2, 0,0, 1\n");
    let animation = file.get(1).unwrap();
    let start = AnimationState::new();
    // The loop is 4 ticks long.
    assert_eq!(start.element_number_at(animation, 6 + 4 * 1000), Some(2));
    assert_eq!(start.element_number_at(animation, 5 + 4 * 1000), Some(3));
    let mut state = AnimationState::new();
    for _ in 0..8 {
        state.step(animation);
    }
    // The last steps showed elements 3, 2, 2, 2; the time went back to 2 at the loop, and
    // nothing before that time is told.
    let before: Vec<Option<i32>> = (-5..=0)
        .rev()
        .map(|offset| state.element_number_at(animation, offset))
        .collect();
    assert_eq!(before, [Some(2), Some(2), Some(2), Some(3), Some(2), None]);
}
