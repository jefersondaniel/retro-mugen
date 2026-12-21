//! A combo counter allocates nothing once its view is made: not for its first hits, nor when
//! they grow a digit, nor when a wrapped label is wrapped again as it slides, nor for a label
//! with a tab or a carriage return, nor for parts that are pictures as they play and move. A
//! label too long to be ready to wrap before any character is written whole all the same.
//!
//! Allocations are counted on each thread on its own, so tests running side by side don't count
//! each other's.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use mugen_animations::AnimationFile;
use mugen_fight::{ComboState, FightScreenCombo};
use mugen_fonts::{TextAlignment, TextWrap, TAB_SPACE_COUNT};

use super::combo_picture_tests::{step_pictures, Fight, ANIMATED_LABEL};
use super::combo_tests::{combo, font, make, resting_x, space, state, text_element, NoPictures, LABEL};
use super::ComboView;
use crate::views::text::MOST_PREPARED_BYTES;
use crate::views::text_tests::Page;

thread_local! {
    /// Allocations made on this thread.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// Counts the allocations of each thread.
struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Allocations made on this thread so far, which every test of the crate can count with.
pub(crate) fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

/// How many allocations updating `view` to `state` makes on this thread.
fn allocations_of_update(page: &mut Page, view: &mut ComboView, combo: &FightScreenCombo, state: ComboState) -> usize {
    let pictures = NoPictures::new();
    let source = pictures.source(&page.fonts, space());
    let before = allocations();
    view.update(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        source,
        combo,
        &state,
    )
    .unwrap();
    allocations() - before
}

/// The hits a counter goes through: none yet, its first shown, then one more digit each time,
/// up to the most it shows.
const HITS: [i32; 5] = [0, 2, 10, 100, 999];

#[test]
fn a_counter_hidden_until_its_hits_come_allocates_nothing_once_they_come() {
    let mut page = Page::new(font());
    // Hidden for no hits, so the first hits are the first text the counter shows.
    let mut combo = combo(LABEL, false, 30);
    combo.counter = text_element("%i", TextAlignment::Left, 0.0);
    let mut view = make(&mut page, &combo);
    for hits in HITS {
        let mut shown = state(&combo, hits);
        shown.shown = hits > 0;
        assert_eq!(
            allocations_of_update(&mut page, &mut view, &combo, shown),
            0,
            "{hits} hits"
        );
    }
    assert_eq!(view.counter.as_ref().unwrap().written, "999");
}

#[test]
fn a_counter_from_the_right_allocates_nothing_as_its_hits_grow() {
    let mut page = Page::new(font());
    let combo = combo("%i COMBO", true, 290);
    let mut view = make(&mut page, &combo);
    for hits in HITS {
        assert_eq!(
            allocations_of_update(&mut page, &mut view, &combo, state(&combo, hits)),
            0,
            "{hits} hits"
        );
    }
    assert_eq!(view.text.as_ref().unwrap().written, "999 COMBO");
}

/// Updates a combo with `label` beside its counter, wrapped as `wrap` says, through [`HITS`] and
/// then sliding in from the screen's edge, so a wrapped label wraps again at each step, and
/// says that none of it allocates.
fn assert_updates_allocate_nothing(label: &str, wrap: TextWrap) {
    let mut page = Page::new(font());
    let mut combo = combo(label, false, 290);
    combo.text.text_wrap = wrap;
    let mut view = make(&mut page, &combo);
    for hits in HITS {
        assert_eq!(
            allocations_of_update(&mut page, &mut view, &combo, state(&combo, hits)),
            0,
            "{label:?}, {hits} hits"
        );
    }
    for x in (290..=310).rev() {
        let sliding = state(&combo, 999).at_x(x);
        assert_eq!(
            allocations_of_update(&mut page, &mut view, &combo, sliding),
            0,
            "{label:?} at {x}"
        );
    }
}

#[test]
fn a_wrapped_label_allocates_nothing_as_it_wraps_again() {
    assert_updates_allocate_nothing(LABEL, TextWrap::Characters);
    assert_updates_allocate_nothing("COMBO %i", TextWrap::Words);
}

#[test]
fn a_label_with_more_than_plain_letters_allocates_nothing() {
    for label in ["%i\tCOMBO", "CO\rMB %i", "\tC\rO\tMBO", "%iCéX", "%iC\nCOMBO"] {
        assert_updates_allocate_nothing(label, TextWrap::None);
        assert_updates_allocate_nothing(label, TextWrap::Characters);
    }
}

/// A combo's view with a label `letters` long, wrapped as `wrap` says, shown once, and how many
/// allocations showing it made.
fn long_label(letters: usize, wrap: TextWrap) -> (ComboView, usize) {
    let mut page = Page::new(font());
    let mut combo = combo(&"C".repeat(letters), false, 290);
    combo.text.text_wrap = wrap;
    let mut view = make(&mut page, &combo);
    let allocated = allocations_of_update(&mut page, &mut view, &combo, state(&combo, 999));
    (view, allocated)
}

#[test]
fn a_long_label_shows_whole_and_allocates_nothing() {
    let (view, allocated) = long_label(1000, TextWrap::None);
    let label = view.text.as_ref().unwrap();
    assert_eq!((label.written.len(), allocated), (1000, 0));
    assert_eq!(label.line.items().len(), 1, "a single line");
}

#[test]
fn a_label_that_wraps_is_made_ready_up_to_a_bound_and_shows_whole_past_it() {
    // A line for each letter, each with room for all of them written as tabs of four spaces.
    const MOST_LETTERS: usize = 128;
    assert_eq!(MOST_LETTERS * MOST_LETTERS * TAB_SPACE_COUNT, MOST_PREPARED_BYTES);
    for letters in [10, 100, MOST_LETTERS] {
        let (view, allocated) = long_label(letters, TextWrap::Characters);
        let label = view.text.as_ref().unwrap();
        assert_eq!(allocated, 0, "{letters} letters");
        assert_eq!(label.line.items().len(), letters, "a line for each");
        // Its text as it is, and with a line break before each letter.
        let its_text = letters * 3;
        assert!(label.line.kept_bytes() <= MOST_PREPARED_BYTES + its_text);
    }
    let (view, _) = long_label(1000, TextWrap::Characters);
    let label = view.text.as_ref().unwrap();
    assert_eq!(label.written.len(), 1000, "whole");
    assert!(label.line.kept_bytes() < MOST_PREPARED_BYTES, "nothing was made ready");
}

#[test]
fn parts_that_are_pictures_allocate_nothing_as_they_play_slide_and_grow() {
    // An animated label beside a number; a sprite counter beside a label kept to
    // its window; both sides of each.
    let sprite_counters =
        "team1.pos = 30,100\nteam1.counter.spr = 1,0\nteam1.text.font = 1,0,1\nteam1.text.text = %i COMBO\n\
                    team1.text.window = 0,0,60,239\nteam2.pos = 290,100\nteam2.counter.spr = 1,0\n\
                    team2.text.font = 1,0,-1\nteam2.text.text = %i COMBO\nteam2.text.window = 250,0,319,239\n";
    for keys in [ANIMATED_LABEL, sprite_counters] {
        for side in 0..2 {
            let mut fight = Fight::new(keys);
            let mut view = fight.view(side);
            let mut shown = ComboState::default();
            let rest = resting_x(fight.combo(side));
            for (tick, hits) in (0..40).zip(HITS.iter().cycle()) {
                step_pictures(&fight, side, &mut shown, *hits > 0);
                shown.hits = *hits;
                shown.shown_hits = *hits;
                shown = shown.at_x(rest + tick % 10 - 5);
                let before = allocations();
                fight.update(&mut view, side, &shown);
                assert_eq!(allocations() - before, 0, "side {side}, tick {tick}, {hits} hits");
            }
        }
    }
}

#[test]
fn parts_that_keep_their_first_words_allocate_nothing_measuring_the_hits_shown_now() {
    // Each part writes the hits it had as its picture was made, while the measured part is
    // measured with those shown now, through every digit count; and a first side's counter not
    // given measures nothing.
    let kept = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.counter.displaytime = -1\n\
                team1.text.font = 1,0,1\nteam1.text.text = %i COMBO\nteam1.text.displaytime = 3\n\
                team2.pos = 290,100\nteam2.counter.font = 1,0,-1\nteam2.counter.displaytime = 3\n\
                team2.text.font = 1,0,-1\nteam2.text.text = %i COMBO\nteam2.text.displaytime = -1\n";
    let not_given = "team1.pos = 30,100\nteam1.text.font = 1,0,1\nteam1.text.text = %i COMBO\n";
    let animations = AnimationFile::default();
    for keys in [kept, not_given] {
        for side in 0..2 {
            let mut fight = Fight::new(keys).with_font_zero();
            let mut view = fight.view(side);
            let mut shown = ComboState::default();
            let rest = resting_x(fight.combo(side));
            for (tick, hits) in (0..40).zip(HITS.iter().cycle()) {
                shown.hits = *hits;
                shown.shown_hits = *hits;
                shown.shown = *hits > 0;
                shown.step_pictures(fight.combo(side), &animations);
                shown = shown.at_x(rest + tick % 10 - 5);
                let before = allocations();
                fight.update(&mut view, side, &shown);
                assert_eq!(allocations() - before, 0, "side {side}, tick {tick}, {hits} hits");
            }
        }
    }
}
