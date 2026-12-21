//! [`FightScreenCombo`]: `[Combo]`, the count of a side's hits in a row, which slides in from
//! the screen's edge while the combo goes on and slides out after.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState, ElementType};
use mugen_fonts::TextAlignment;
use mugen_geometry::IVec2;
use mugen_text::{TextSection, ValueSource};

use super::layer::{read_element_on_layer, FightScreenLayer};
use crate::SIDE_COUNT;

/// A combo shows from this many hits.
const FEWEST_SHOWN_HITS: i32 = 2;
/// Where a combo rests and how long it stays when not written, the same for every layout, and a
/// `start.x` not written, which starts no counter away from where it rests on the screen. Follows
/// Ikemen-GO.
const DEFAULT_POSITION: IVec2 = IVec2::ZERO;
const DEFAULT_START_X: i32 = 0;
const DEFAULT_DISPLAY_TIME: i32 = 90;
/// How a shaking counter pulses each time its hits change. Follows Ikemen-GO's `counter.shake`:
/// for 8 ticks its size swings on a sine that starts at its peak, 1.35 times as big, and turns
/// 60 degrees a tick, the swing shrinking evenly to nothing.
const SHAKE_TICKS: i32 = 8;
const SHAKE_PEAK_SCALE: f32 = 1.35;
const SHAKE_START_DEGREES: f32 = 90.0;
const SHAKE_DEGREES_PER_TICK: f32 = 60.0;
/// The size of a counter that doesn't pulse.
const UNSCALED: f32 = 1.0;
/// What part of the way left to where it rests a sliding-in counter covers each tick. Follows
/// Ikemen-GO's default `showspeed`.
const SLIDE_IN_DIVISOR: i64 = 8;
/// How many units of a 320-wide motif a sliding-out counter moves each tick. Follows Ikemen-GO's
/// default `hidespeed`.
const SLIDE_OUT_SPEED: i64 = 4;
/// How many times as far from where it rests as `start.x` says a counter starts. Follows Ikemen-GO.
const START_DISTANCES: i64 = 2;
/// The width the slide-out speed is written against.
const UNIT_MOTIF_WIDTH: i64 = 320;
/// What a counter's place is kept in: thousandths of a motif pixel, so that it slides by parts of
/// a pixel and every machine gets the same.
const FINE: i64 = 1000;
/// The layer of the counter and the text when they don't write one: over everything. Follows
/// Ikemen-GO.
const PART_LAYER: FightScreenLayer = FightScreenLayer::OverStage;
/// Which of a `font` key's values is the alignment: the third.
const ALIGNMENT_VALUE: usize = 2;
/// The alignment each side's number and text take in the shared layout when their font doesn't
/// write one: the first side's from the left, which the screen's left edge is, and the second's
/// from the right. Follows Ikemen-GO.
const SHARED_ALIGNMENTS: [TextAlignment; SIDE_COUNT] = [TextAlignment::Left, TextAlignment::Right];
/// The side whose counter is laid out from the right.
const SECOND_SIDE: usize = 1;
/// What a side's keys start with in the layout with a side's own keys: `team1.` and `team2.`.
const TEAM_KEYS: [&str; SIDE_COUNT] = ["team1.", "team2."];
/// What the shared layout's keys start with: nothing.
const SHARED_KEYS: &str = "";

/// How far a sliding-out counter moves each tick in a motif `local_width` pixels wide, in
/// thousandths of its pixels.
fn slide_out_step(local_width: u32) -> i64 {
    SLIDE_OUT_SPEED * FINE * i64::from(local_width) / UNIT_MOTIF_WIDTH
}

/// Writes `part` from `alignment` when it is a text whose font, `key`, writes no alignment.
fn align_unless_written(part: &mut ElementDefinition, section: &TextSection, key: &str, alignment: TextAlignment) {
    let ElementType::Text { font, .. } = &mut part.element_type else {
        return;
    };
    let written = section
        .list(key)
        .is_some_and(|values| values.integer(ALIGNMENT_VALUE).is_some());
    if !written {
        font.alignment = alignment;
    }
}

/// One side's combo counter.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenCombo {
    /// `pos`, in motif pixels: where the counter rests, as written. The old layout's second
    /// side has the shared one, which it mirrors: see [`resting_x`](Self::resting_x).
    pub position: IVec2,
    /// Whether it is the old layout's second side, which rests at its shared `pos` mirrored
    /// across the motif's width.
    pub mirrors_position: bool,
    /// `start.x`, as written: how far from where it rests it slides in from and back out to, as
    /// [`starting_x`](Self::starting_x) reads it.
    pub start_x: i32,
    /// `counter`: the number, written with `counter.text`'s `%i`.
    pub counter: ElementDefinition,
    /// `counter.shake`: whether the counter pulses in size each time its hits change.
    pub counter_shakes: bool,
    /// `text`: what follows the number, its `%i` the hits too.
    pub text: ElementDefinition,
    /// `displaytime`: ticks it stays after the last hit.
    pub display_time: i32,
    /// Whether it is laid out from the right: the second side's.
    pub from_right: bool,
}

impl FightScreenCombo {
    /// Both sides' counters. Follows Ikemen-GO, for each side on its own: its `teamN.` keys when
    /// it writes `teamN.pos`, else the old layout's shared keys, which both sides read; the
    /// second side then rests at the shared `pos` mirrored across the motif's width, and starts as
    /// far to its right as the first side starts to the left of where it rests.
    pub(crate) fn read_both(section: &TextSection) -> [Self; SIDE_COUNT] {
        std::array::from_fn(|side| {
            let from_right = side == SECOND_SIDE;
            let team = TEAM_KEYS[side];
            if section.has(&format!("{team}pos")) {
                return Self::read(section, team, from_right);
            }
            let mut combo = Self::read(section, SHARED_KEYS, from_right);
            for (part, key) in [(&mut combo.counter, "counter.font"), (&mut combo.text, "text.font")] {
                align_unless_written(part, section, key, SHARED_ALIGNMENTS[side]);
            }
            if from_right {
                combo.mirrors_position = true;
            }
            combo
        })
    }

    /// Reads a side's keys, each starting with `prefix`: `pos`, `start.x`, `counter`,
    /// `counter.shake`, `text`, whose `%i` is the hits too, and `displaytime`. Follows
    /// Ikemen-GO: the texts are kept whole, and the counter and the text are over everything
    /// unless they write their `layerno`.
    fn read(section: &TextSection, prefix: &str, from_right: bool) -> Self {
        let key = |name: &str| format!("{prefix}{name}");
        let part = |name: &str| read_element_on_layer(section, &key(name), PART_LAYER);
        Self {
            position: section.get_or(&key("pos"), DEFAULT_POSITION),
            mirrors_position: false,
            start_x: section.get_or(&key("start.x"), DEFAULT_START_X),
            counter: part("counter"),
            counter_shakes: section.get_or(&key("counter.shake"), false),
            text: part("text"),
            display_time: section.get_or(&key("displaytime"), DEFAULT_DISPLAY_TIME),
            from_right,
        }
    }

    /// Where the counter rests across, in motif pixels, in a motif `local_width` pixels wide: its
    /// `pos`, or for the old layout's second side the shared one mirrored across that width.
    /// Follows Ikemen-GO.
    pub fn resting_x(&self, local_width: u32) -> i32 {
        if self.mirrors_position {
            local_width as i32 - self.position.x
        } else {
            self.position.x
        }
    }

    /// Where the counter slides in from and back out to across, in motif pixels, in a motif
    /// `local_width` pixels wide: left of where the first side's rests, and right of where the
    /// second's does.
    pub fn starting_x(&self, local_width: u32) -> i64 {
        let distance = START_DISTANCES * self.start_distance(local_width);
        let rest = i64::from(self.resting_x(local_width));
        if self.from_right {
            rest + distance
        } else {
            rest - distance
        }
    }

    /// The distance from where the counter rests that `start.x` writes. Follows Ikemen-GO:
    /// - The first side's, and both sides' in the old layout, is how far below 0 it is.
    /// - The second side's own `team2.start.x` is how far past the motif's right edge it is, or for
    ///   one within the motif, how far right of where the counter rests.
    ///
    /// A `start.x` the other way is no distance: the counter doesn't slide.
    fn start_distance(&self, local_width: u32) -> i64 {
        let start = i64::from(self.start_x);
        let distance = if self.from_right && !self.mirrors_position {
            let past_the_edge = start - i64::from(local_width);
            if past_the_edge > 0 {
                past_the_edge
            } else {
                start - i64::from(self.position.x)
            }
        } else {
            -start
        };
        distance.max(0)
    }
}

/// What a side's hits did this tick, which its counter takes at the end of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ComboHits {
    /// Hits landed, as attacks count them.
    pub added: i32,
    /// Whether the side's combo goes on, as it was before this tick's attacks landed: when it
    /// doesn't, `added` starts another. Follows Ikemen-GO, where a combo goes on while a target of
    /// the side is still being hit.
    pub goes_on: bool,
    /// Whether a player in the side's combo lost life.
    pub damaged: bool,
}

/// One side's counter as it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ComboState {
    /// Hits of the combo going on.
    pub hits: i32,
    /// The hits the counter and the text write.
    pub shown_hits: i32,
    /// Ticks it stays where it rests.
    pub timer: i32,
    /// Where it is across, in thousandths of a motif pixel: see [`x`](Self::x).
    pub fine_x: i64,
    pub shown: bool,
    /// The counter's and the text's drawn pictures, which live and play as any fight screen
    /// element's do while the combo shows: a sprite's, an animation's or a text's.
    pub counter_picture: ElementState,
    pub text_picture: ElementState,
    /// Ticks left of a shaking counter's pulse, the one shown now included: none once it is
    /// over.
    pub shake_ticks_left: i32,
}

impl ComboState {
    /// Where it is across, in motif pixels, with its part of a pixel.
    pub fn x(&self) -> f32 {
        (self.fine_x as f64 / FINE as f64) as f32
    }

    /// The same counter at `x` motif pixels across.
    pub fn at_x(self, x: i32) -> Self {
        Self {
            fine_x: i64::from(x) * FINE,
            ..self
        }
    }

    /// One tick that runs, in a motif `local_width` pixels wide: a combo that doesn't go on ends,
    /// the tick's hits count, the counter moves and its pulse has a tick less, then the counter
    /// shows what changed. Follows Ikemen-GO, but for one thing of our own: a hit shows on the tick
    /// it lands. Ikemen-GO shows it on the next, if the combo still goes on by then.
    pub fn step(&mut self, combo: &FightScreenCombo, hits: ComboHits, local_width: u32) {
        if !hits.goes_on {
            self.hits = 0;
        }
        self.hits = self.hits.saturating_add(hits.added);
        self.move_on(combo, local_width);
        self.shake_ticks_left = (self.shake_ticks_left - 1).max(0);
        self.show_change(combo, hits, local_width);
    }

    /// One tick that knockout slow motion holds back. Follows Ikemen-GO, whose fight screen
    /// steps only on the ticks that run: the counter doesn't move, its time and pulse wait, and
    /// whether the combo goes on is left to the next tick that runs.
    /// Our own rule for hits such a tick may carry: the counter takes them, so that none is lost.
    pub fn step_without_motion(&mut self, combo: &FightScreenCombo, hits: ComboHits, local_width: u32) {
        self.hits = self.hits.saturating_add(hits.added);
        self.show_change(combo, hits, local_width);
    }

    /// Slides the counter, in a motif `local_width` pixels wide. Follows Ikemen-GO: while its time
    /// lasts it slides in an eighth of the way left a tick, parts of a pixel kept, and rests once
    /// less than a pixel is left; once it is over and so is the combo, it slides back out at a
    /// fixed speed. Its time counts down only while it rests, and it is hidden once it is at its
    /// start with no time left: one that doesn't slide goes as its time ends. That is our own rule
    /// for a `start.x` above 0 on the first side or in the old layout, where Ikemen-GO keeps it up
    /// while the combo goes on.
    fn move_on(&mut self, combo: &FightScreenCombo, local_width: u32) {
        if !self.shown {
            return;
        }
        let rest = i64::from(combo.resting_x(local_width)) * FINE;
        let start = combo.starting_x(local_width) * FINE;
        if self.timer > 0 {
            let gap = rest - self.fine_x;
            let left = gap - gap / SLIDE_IN_DIVISOR;
            self.fine_x = if left.abs() < FINE { rest } else { rest - left };
        } else if self.hits < FEWEST_SHOWN_HITS {
            let step = slide_out_step(local_width);
            let left = start - self.fine_x;
            self.fine_x += left.clamp(-step, step);
        }
        if self.fine_x == rest && self.timer > 0 {
            self.timer -= 1;
        }
        if self.fine_x == start && self.timer <= 0 {
            self.shown = false;
        }
    }

    /// Shows what the tick's `hits` changed, in a motif `local_width` pixels wide. Follows
    /// Ikemen-GO: with enough hits to show, the counter stays its whole `displaytime` again
    /// whenever they or the damage of the combo change, and, when the hits do, shows them and, with
    /// `counter.shake`, pulses again. A hidden counter shows at its start; one still showing, even
    /// sliding out, slides in again from where it is.
    ///
    /// Our own rule: a part whose own `displaytime` has run out is started again when the counter
    /// comes in hidden, so each combo shows it for its time; a part whose time isn't over plays
    /// on from where it got to.
    fn show_change(&mut self, combo: &FightScreenCombo, hits: ComboHits, local_width: u32) {
        let hits_changed = hits.added != 0;
        if self.hits < FEWEST_SHOWN_HITS || !(hits_changed || hits.damaged) {
            return;
        }
        self.timer = combo.display_time;
        if hits_changed {
            self.shown_hits = self.hits;
            if combo.counter_shakes {
                self.shake_ticks_left = SHAKE_TICKS;
            }
        }
        if !self.shown {
            self.fine_x = combo.starting_x(local_width) * FINE;
            self.shown = true;
            for picture in [&mut self.counter_picture, &mut self.text_picture] {
                if picture.time_is_over() {
                    picture.start_again();
                }
            }
        }
    }

    /// Moves the parts' pictures on one tick, as the counter shows now or not.
    pub fn step_pictures(&mut self, combo: &FightScreenCombo, animations: &AnimationFile) {
        combo.counter.step(animations, &mut self.counter_picture, self.shown);
        combo.text.step(animations, &mut self.text_picture, self.shown);
    }

    /// How big the counter is drawn now, as a part of its size: more than 1 while a shaking
    /// counter pulses, 1 otherwise. Follows Ikemen-GO: a sine that starts at its peak, scaled in
    /// the exponent so the counter swings as far smaller as bigger, its swing shrinking with the
    /// pulse's time left. The counter grows and shrinks about where it is written from.
    pub fn counter_scale(&self) -> f32 {
        if self.shake_ticks_left <= 0 {
            return UNSCALED;
        }
        let left = self.shake_ticks_left.min(SHAKE_TICKS);
        let swing = left as f32 / SHAKE_TICKS as f32;
        let degrees = SHAKE_START_DEGREES + SHAKE_DEGREES_PER_TICK * (SHAKE_TICKS - left) as f32;
        SHAKE_PEAK_SCALE.powf(swing * degrees.to_radians().sin())
    }
}

crate::digest_fields!(ComboHits {
    added,
    goes_on,
    damaged
});
crate::digest_fields!(ComboState {
    hits,
    shown_hits,
    timer,
    fine_x,
    shown,
    counter_picture,
    text_picture,
    shake_ticks_left,
});

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    /// A first side's combo resting at 30, starting 70 to the left of it and staying
    /// `display_time` ticks, of parts not given, made without reading a file.
    fn built(display_time: i32) -> FightScreenCombo {
        FightScreenCombo {
            position: IVec2::new(30, 80),
            mirrors_position: false,
            start_x: -35,
            counter: ElementDefinition::default(),
            counter_shakes: false,
            text: ElementDefinition::default(),
            display_time,
            from_right: false,
        }
    }

    /// Hits as a tick of a combo that goes on gives them.
    fn going_on(added: i32) -> ComboHits {
        ComboHits {
            added,
            goes_on: true,
            damaged: false,
        }
    }

    #[test]
    fn two_hits_slide_the_counter_in_and_it_slides_out_after() {
        let combo = built(3);
        let mut state = ComboState::default();
        state.step(&combo, going_on(2), 320);
        assert!(state.shown);
        assert_eq!(
            (state.x(), state.shown_hits, state.timer),
            (-40.0, 2, 3),
            "at its start"
        );
        let mut places = Vec::new();
        while state.x() != 30.0 {
            state.step(&combo, going_on(0), 320);
            places.push(state.x());
        }
        assert_eq!(
            places[..3],
            [-31.25, -23.594, -16.895],
            "an eighth of the way left a tick, parts of a pixel kept"
        );
        let last = places[places.len() - 2];
        assert!(
            (28.8..=29.0).contains(&last),
            "it rests once less than a pixel is left: {last}"
        );
        assert!(places.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(state.timer, 2, "its time counts once it rests");
        for _ in 0..2 {
            state.step(&combo, going_on(0), 320);
        }
        assert_eq!((state.x(), state.timer), (30.0, 0), "it stays while the combo goes on");
        state.step(&combo, ComboHits::default(), 320);
        assert_eq!((state.hits, state.x()), (0, 26.0), "the combo over, 4 a tick out");
        while state.shown {
            state.step(&combo, ComboHits::default(), 320);
        }
        assert_eq!((state.x(), state.shown_hits), (-40.0, 2), "hidden at its start");
    }

    fn both(text: &str) -> [FightScreenCombo; 2] {
        FightScreenCombo::read_both(TextFile::parse(text).section("Combo").unwrap())
    }

    #[test]
    fn each_side_takes_its_team_keys_when_it_writes_its_team_pos() {
        let [first, second] = both("[Combo]\npos = 10,80\nstart.x = -40\nteam2.pos = 300,90\nteam2.start.x = 350\n");
        assert_eq!((first.position, first.start_x), (IVec2::new(10, 80), -40));
        assert!(!first.mirrors_position && !first.from_right);
        assert_eq!((second.position, second.start_x), (IVec2::new(300, 90), 350));
        assert!(!second.mirrors_position && second.from_right);
        let [first, second] = both("[Combo]\nteam1.pos = 10,80\npos = 50,60\n");
        assert_eq!(first.position, IVec2::new(10, 80));
        assert_eq!(
            (second.resting_x(320), second.start_x),
            (270, DEFAULT_START_X),
            "the shared keys, mirrored"
        );
    }

    #[test]
    fn team_keys_alone_and_shared_keys_alone_keep_their_layouts() {
        let [first, second] = both("[Combo]\nteam1.pos = 10,80\nteam2.pos = 309,80\nteam2.start.x = 359\n");
        assert_eq!((first.resting_x(320), second.resting_x(320)), (10, 309));
        assert_eq!(second.starting_x(320), 387);
        let [first, second] = both("[Combo]\npos = 10,80\nstart.x = -40\ndisplaytime = 30\n");
        assert_eq!((first.resting_x(320), second.resting_x(320)), (10, 310));
        assert_eq!((first.starting_x(320), second.starting_x(320)), (-70, 390));
        assert_eq!((first.display_time, second.display_time), (30, 30));
        assert!(second.mirrors_position && second.from_right);
    }

    /// The alignment each side's number and text are written with.
    fn alignments(combos: &[FightScreenCombo; 2]) -> [[Option<TextAlignment>; 2]; 2] {
        combos
            .each_ref()
            .map(|combo| [combo.counter.font(), combo.text.font()].map(|font| font.map(|font| font.alignment)))
    }

    #[test]
    fn the_shared_layout_aligns_each_side_from_where_it_rests_unless_its_font_says() {
        let combos = both("[Combo]\npos = 10,80\ncounter.font = 2,4\ntext.font = 1,0,0\n");
        assert_eq!(
            alignments(&combos),
            [
                [Some(TextAlignment::Left), Some(TextAlignment::Center)],
                [Some(TextAlignment::Right), Some(TextAlignment::Center)],
            ]
        );
    }

    #[test]
    fn the_shared_layout_leaves_a_part_written_without_a_font_as_it_is() {
        let [first, second] = both("[Combo]\npos = 10,80\ncounter.spr = 5,0\ntext.font = 1,0\n");
        assert_eq!(first.counter, second.counter);
        assert_eq!(
            alignments(&[first, second]),
            [[None, Some(TextAlignment::Left)], [None, Some(TextAlignment::Right)]]
        );
    }

    #[test]
    fn the_parts_are_over_everything_unless_they_say_and_keep_their_whole_text() {
        let long = "Hits! ".repeat(30);
        let [first, _] = both(&format!(
            "[Combo]\nteam1.pos = 10,80\nteam1.counter.font = 2,4\nteam1.text.font = 1,0\n\
             team1.text.text = \"%i {long}\"\nteam1.text.layerno = 1\n"
        ));
        assert_eq!((first.counter.layer, first.text.layer), (2, 1));
        let ElementType::Text { text, .. } = &first.text.element_type else {
            panic!("a text")
        };
        assert_eq!(text, &format!("%i {long}"));
    }

    #[test]
    fn the_team_keys_keep_the_alignment_they_write() {
        let combos = both(
            "[Combo]\nteam1.pos = 10,80\nteam1.counter.font = 2,4,1\nteam1.text.font = 1,0,-1\n\
             team2.pos = 310,80\nteam2.counter.font = 2,4,-1\nteam2.text.font = 1,0\n",
        );
        assert_eq!(
            alignments(&combos),
            [
                [Some(TextAlignment::Left), Some(TextAlignment::Right)],
                [Some(TextAlignment::Right), Some(TextAlignment::Center)],
            ]
        );
    }

    #[test]
    fn the_old_layout_mirrors_the_second_side() {
        let text = TextFile::parse("[Combo]\npos = 10,80\nstart.x = -40\n");
        let [first, second] = FightScreenCombo::read_both(text.section("Combo").unwrap());
        assert_eq!((first.resting_x(320), second.resting_x(320)), (10, 310));
        assert_eq!(second.starting_x(320), 390);
        assert!(second.from_right && !first.from_right);
    }

    /// Where both sides' counters rest and start, in a motif `local_width` wide.
    fn places(keys: &str, local_width: u32) -> [(i32, i64); 2] {
        both(&format!("[Combo]\n{keys}")).map(|combo| (combo.resting_x(local_width), combo.starting_x(local_width)))
    }

    #[test]
    fn a_counter_starts_twice_as_far_from_where_it_rests_as_start_x_says() {
        let stock = "team1.pos = 10,80\nteam1.start.x = -40\nteam2.pos = 309,80\nteam2.start.x = 359\n";
        assert_eq!(places(stock, 320), [(10, -70), (309, 387)], "39 past the right edge");
        let wide = "team1.pos = 30,260\nteam1.start.x = -240\nteam2.pos = 1250,260\nteam2.start.x = 1520\n";
        assert_eq!(places(wide, 1280), [(30, -450), (1250, 1730)]);
        let shared = "pos = 20,160\nstart.x = -40\n";
        assert_eq!(
            places(shared, 320),
            [(20, -60), (300, 380)],
            "the second mirrors the first"
        );
        let within = "team2.pos = 250,80\nteam2.start.x = 300\n";
        assert_eq!(places(within, 320)[1], (250, 350), "50 right of where it rests");
    }

    #[test]
    fn a_counter_with_no_start_x_or_one_the_other_way_starts_where_it_rests() {
        assert_eq!(places("pos = 10,80\n", 320), [(10, 10), (310, 310)]);
        assert_eq!(
            places("team1.pos = 10,80\nteam2.pos = 309,80\n", 320),
            [(10, 10), (309, 309)]
        );
        assert_eq!(places("pos = 10,80\nstart.x = 40\n", 320), [(10, 10), (310, 310)]);
        let left_of_rest = "team2.pos = 978,80\nteam2.start.x = 629\n";
        assert_eq!(places(left_of_rest, 1280)[1], (978, 978));
    }

    #[test]
    fn the_second_side_slides_in_from_and_out_to_its_start() {
        let [_, second] = both("[Combo]\npos = 30,260\nstart.x = -240\ndisplaytime = 1\n");
        let mut state = ComboState::default();
        let hits = ComboHits {
            added: 2,
            ..ComboHits::default()
        };
        state.step(&second, hits, 1280);
        assert_eq!(state.x(), 1730.0, "drawn where it starts on the tick it shows");
        state.step(&second, ComboHits::default(), 1280);
        // An eighth of the way to 1250, and its time counts only once it rests there.
        assert_eq!(state.x(), 1730.0 - 480.0 / 8.0);
        assert_eq!(state.timer, 1);
        let mut last = state.x();
        while state.shown {
            last = state.x();
            state.step(&second, ComboHits::default(), 1280);
        }
        assert_eq!(state.x(), 1730.0, "it slides back out all the way");
        assert!(last > 1280.0, "and shows till it is past the motif's edge");
    }

    #[test]
    fn a_part_whose_time_ran_out_starts_again_when_the_counter_comes_in_again() {
        let [combo, _] = both(
            "[Combo]\nteam1.pos = 10,80\nteam1.start.x = -40\nteam1.counter.font = 1,0\nteam1.text.font = 1,0\n\
             team1.displaytime = 3\nteam1.text.displaytime = 2\n",
        );
        let animations = AnimationFile::default();
        let mut state = ComboState::default();
        let tick = |state: &mut ComboState, hits: ComboHits| {
            state.step(&combo, hits, 320);
            state.step_pictures(&combo, &animations);
        };
        let hit = |added: i32| ComboHits {
            added,
            goes_on: true,
            damaged: false,
        };
        tick(&mut state, hit(2));
        assert!(!state.text_picture.time_is_over());
        tick(&mut state, hit(0));
        tick(&mut state, hit(0));
        assert!(state.text_picture.time_is_over(), "its two ticks are over on the third");
        assert!(
            !state.counter_picture.time_is_over(),
            "a part that writes none shows on"
        );
        tick(&mut state, hit(1));
        assert!(
            state.text_picture.time_is_over(),
            "more hits while it shows don't start it again"
        );
        while state.shown {
            tick(&mut state, ComboHits::default());
        }
        assert!(state.text_picture.time_is_over(), "still over once the counter is gone");
        tick(&mut state, hit(2));
        assert!(
            !state.text_picture.time_is_over(),
            "started again as the counter comes in again"
        );
    }

    /// A first side's combo resting at 30, of `keys`.
    fn resting_at_30(keys: &str) -> FightScreenCombo {
        both(&format!("[Combo]\nteam1.pos = 30,80\n{keys}"))[0].clone()
    }

    /// A combo shown at 30, its time running out on the next tick and its hits over.
    fn ending() -> ComboState {
        ComboState {
            hits: 0,
            shown_hits: 2,
            timer: 1,
            shown: true,
            ..ComboState::default()
        }
        .at_x(30)
    }

    /// Where the counter is after each tick with no hits, in a game `game_width` wide, while it
    /// shows.
    fn sliding_out(combo: &FightScreenCombo, mut state: ComboState, game_width: u32) -> Vec<f32> {
        let mut places = Vec::new();
        while state.shown {
            state.step(combo, ComboHits::default(), game_width);
            places.push(state.x());
        }
        places
    }

    #[test]
    fn a_counter_slides_out_four_units_of_the_motif_a_tick() {
        let combo = resting_at_30("team1.start.x = -35\n");
        // Its time runs out on the first tick, where it rests; then in a motif 1000 wide it moves
        // 12.5 pixels a tick, and goes once it reaches where it starts.
        assert_eq!(
            sliding_out(&combo, ending(), 1000),
            [30.0, 17.5, 5.0, -7.5, -20.0, -32.5, -40.0]
        );
        // In a motif 1280 wide, 16 a tick.
        assert_eq!(
            sliding_out(&combo, ending(), 1280),
            [30.0, 14.0, -2.0, -18.0, -34.0, -40.0]
        );
        let mut state = ending();
        state.step(&combo, ComboHits::default(), 320);
        state.step(&combo, ComboHits::default(), 320);
        assert_eq!(state.x(), 26.0, "4 a tick in the stock 320");
    }

    #[test]
    fn a_counter_that_starts_where_it_rests_shows_there_for_its_time() {
        let combo = resting_at_30("team1.displaytime = 3\n");
        let mut state = ComboState::default();
        state.step(&combo, going_on(2), 320);
        for _ in 0..3 {
            assert_eq!((state.shown, state.x()), (true, 30.0));
            state.step(&combo, going_on(0), 320);
        }
        assert!(!state.shown, "gone as its time ends, the combo over or not");
        state.step(&combo, going_on(1), 320);
        assert_eq!((state.shown, state.x(), state.shown_hits), (true, 30.0, 3), "more hits");
    }

    #[test]
    fn a_combo_during_the_slide_out_slides_in_again_from_where_it_is() {
        let combo = built(90);
        let mut state = ComboState { timer: 0, ..ending() }.at_x(10);
        let new_combo = ComboHits {
            added: 2,
            ..ComboHits::default()
        };
        state.step(&combo, new_combo, 320);
        assert_eq!(
            (state.x(), state.timer, state.shown_hits),
            (10.0, 90, 2),
            "it stays where it is on the tick the combo comes"
        );
        state.step(&combo, going_on(0), 320);
        assert_eq!(state.x(), 12.5, "and slides in from there, not from its start");
    }

    #[test]
    fn hits_that_land_as_a_combo_ends_start_another() {
        let combo = built(90);
        let mut state = ComboState::default();
        state.step(&combo, going_on(3), 320);
        let last_hit = ComboHits {
            added: 1,
            ..ComboHits::default()
        };
        state.step(&combo, last_hit, 320);
        assert_eq!((state.hits, state.shown_hits), (1, 3), "one hit, too few to show");
        state.step(&combo, going_on(1), 320);
        assert_eq!((state.hits, state.shown_hits), (2, 2));
    }

    #[test]
    fn damage_without_hits_starts_the_time_again_and_nothing_else() {
        let combo = FightScreenCombo {
            counter_shakes: true,
            ..built(5)
        };
        let resting = ComboState {
            hits: 2,
            timer: 2,
            ..ending()
        };
        let hurt = ComboHits {
            damaged: true,
            ..going_on(0)
        };
        let mut state = resting;
        state.step(&combo, hurt, 320);
        assert_eq!((state.timer, state.x(), state.shown_hits), (5, 30.0, 2));
        assert_eq!(state.shake_ticks_left, 0, "it pulses for hits alone");
        let mut state = ComboState { hits: 1, ..resting };
        state.step(&combo, hurt, 320);
        assert_eq!(state.timer, 1, "one hit is no combo");
    }

    #[test]
    fn the_old_layout_mirrors_where_the_second_side_rests_across_the_motifs_width() {
        let [first, second] = both("[Combo]\npos = 30,260\nstart.x = -240\n");
        for local_width in [320, 640, 1280] {
            assert_eq!(first.resting_x(local_width), 30, "the first side's as written");
            assert_eq!(second.resting_x(local_width), local_width as i32 - 30);
        }
        let [_, second] = both("[Combo]\nteam2.pos = 1250,260\n");
        assert_eq!(second.resting_x(640), 1250, "the team keys' as written");
    }

    #[test]
    fn the_second_side_slides_to_where_it_rests_in_a_wide_motif() {
        for local_width in [640, 1280] {
            let [_, second] = both("[Combo]\npos = 30,260\nstart.x = -240\n");
            let mut state = ComboState::default();
            let hits = ComboHits {
                added: 2,
                goes_on: true,
                damaged: false,
            };
            state.step(&second, hits, local_width);
            for _ in 0..200 {
                state.step(
                    &second,
                    ComboHits {
                        added: 0,
                        goes_on: true,
                        damaged: false,
                    },
                    local_width,
                );
            }
            assert_eq!(state.x(), local_width as f32 - 30.0, "{local_width}");
        }
    }

    /// The counter's size on each tick from one with `added` hits, then ticks with none.
    fn sizes(combo: &FightScreenCombo, ticks: usize) -> Vec<f32> {
        let mut state = ComboState::default();
        (0..ticks)
            .map(|tick| {
                let added = if tick == 0 { 2 } else { 0 };
                state.step(
                    combo,
                    ComboHits {
                        added,
                        goes_on: true,
                        damaged: false,
                    },
                    320,
                );
                state.counter_scale()
            })
            .collect()
    }

    #[test]
    fn a_shaking_counter_pulses_in_size_when_its_hits_change_and_settles_back() {
        let [first, second] = both(
            "[Combo]\nteam1.pos = 30,80\nteam1.counter.shake = 1\nteam1.displaytime = 30\n\
             team2.pos = 290,80\nteam2.displaytime = 30\n",
        );
        let pulse = sizes(&first, 10);
        assert!(
            (pulse[0] - SHAKE_PEAK_SCALE).abs() < 1e-6,
            "at its peak on the hit: {pulse:?}"
        );
        // Then 60 degrees on a tick, its swing an eighth less each tick.
        let second_tick = SHAKE_PEAK_SCALE.powf(7.0 / 8.0 * 150f32.to_radians().sin());
        assert!((pulse[1] - second_tick).abs() < 1e-6, "{pulse:?}");
        assert!(pulse[3] < 1.0, "it swings smaller too: {pulse:?}");
        assert_eq!(pulse[8..], [1.0, 1.0], "back to its size after 8 ticks");
        assert_eq!(sizes(&second, 10), [1.0; 10], "a counter that doesn't shake");
    }

    #[test]
    fn each_hit_starts_the_pulse_again() {
        let [first, _] = both("[Combo]\nteam1.pos = 30,80\nteam1.counter.shake = 1\nteam1.displaytime = 30\n");
        let mut state = ComboState::default();
        for added in [2, 0, 0, 0, 1] {
            state.step(
                &first,
                ComboHits {
                    added,
                    goes_on: true,
                    damaged: false,
                },
                320,
            );
        }
        assert!((state.counter_scale() - SHAKE_PEAK_SCALE).abs() < 1e-6);
        assert_eq!(state.shake_ticks_left, SHAKE_TICKS);
    }

    #[test]
    fn a_held_tick_takes_hits_but_moves_nothing_and_leaves_the_combo_going() {
        let combo = FightScreenCombo {
            counter_shakes: true,
            ..built(90)
        };
        let mut state = ComboState::default();
        state.step(&combo, going_on(2), 320);
        state.step(&combo, going_on(0), 320);
        let moving = state;
        state.step_without_motion(&combo, ComboHits::default(), 320);
        assert_eq!(state, moving, "nothing moves, and no news of the combo ends it");
        state.step_without_motion(&combo, going_on(1), 320);
        assert_eq!((state.x(), state.hits, state.shown_hits), (moving.x(), 3, 3));
        assert_eq!(
            state.shake_ticks_left, SHAKE_TICKS,
            "its pulse starts again, to play as it runs"
        );
        state.step(&combo, going_on(0), 320);
        assert!(state.x() > moving.x(), "a tick that runs moves it on");
        assert_eq!(state.hits, 3);
    }

    #[test]
    fn a_counter_slides_out_rightwards_four_units_a_tick() {
        // Rightwards from 290 to 360 in a motif 1000 wide: 12.5 a tick.
        let [_, second] = both("[Combo]\nteam2.pos = 290,80\nteam2.start.x = 1035\n");
        let start = ending().at_x(290);
        assert_eq!(
            sliding_out(&second, start, 1000),
            [290.0, 302.5, 315.0, 327.5, 340.0, 352.5, 360.0]
        );
    }
}
