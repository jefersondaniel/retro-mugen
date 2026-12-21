//! [`LifeBar`]: one player's part of `[Lifebar]`, `[Simul Lifebar]` or `[Turns Lifebar]`.

use mugen_animations::AnimationFile;
use mugen_elements::ElementState;
use mugen_expressions::{cell, MoveType};
use mugen_text::TextSection;

use super::bar::{BarAnimations, BarElements};
use super::{BarSpan, BACKGROUND_ELEMENT_COUNT};
use crate::being_hit::KNOCKED_OUT_STATE;
use crate::Player;

/// How the shown life and the red life follow the life. Follows Ikemen-GO's defaults: the
/// shown life closes half the way down a tick; the red life is held while the player is hit and
/// for `mid.delay` ticks after, then its floor drains, faster the further it is from the life,
/// and the red life closes an eighth of the way to that floor a tick, or half the way up.
const CATCH_UP_DIVISOR: i32 = 2;
const RED_HOLD_TIME: i32 = 30;
const RED_STEPS: f64 = 8.0;
const DRAIN_BASE: f64 = 12.0;
const DRAIN_GROWTH: f64 = 144.0;
/// What the red life is worked out in: thousandths of a life point, in 64 bits, so any life an
/// `i32` holds fits.
const FINE: i64 = 1000;

/// One player's life bar. `front` shows the life it shows, and `mid` the damage just taken,
/// between that and [`LifeBarState::red_life`].
#[derive(Clone, PartialEq, Debug)]
pub struct LifeBar {
    pub bar: BarElements,
}

/// What changes in a life bar. The default is a bar of no one, which shows nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LifeBarState {
    /// The life `front` shows.
    pub shown_life: i32,
    /// The life the end of `mid` shows.
    pub red_life: i32,
    /// The red life, the floor it drains to and the life before the player was last hit, in
    /// [`FINE`] parts of a life point.
    red_fine: i64,
    red_floor: i64,
    life_before_hit: i64,
    /// Ticks the red life is still held after the player was last hit. Follows Ikemen-GO: the
    /// red life starts again from the life before the hit once in each run of hits, as the hold
    /// is taken up again, and the shown life is never set back.
    red_hold: i32,
    /// Whether the player is done for the round: it has lain knocked out, and hasn't stood
    /// with life since, before the round's end. Being hit no longer holds its red life.
    done_for_round: bool,
    animations: BarAnimations,
}

impl LifeBar {
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        Self {
            bar: BarElements::from_section(section, player),
        }
    }

    /// Where `front` shows, if it shows.
    /// Follows Ikemen-GO: the shown life's share of the range's length, both ends counted,
    /// rounded to the nearest whole pixel once, from the end it is anchored at.
    pub fn front_span(&self, player: &Player, state: &LifeBarState, scale: f32) -> Option<BarSpan> {
        self.span_between(0, state.shown_life, player, scale)
    }

    /// Where `mid` shows, if it shows: from where the front ends to the red life's share, each
    /// rounded once as the front is.
    pub fn mid_span(&self, player: &Player, state: &LifeBarState, scale: f32) -> Option<BarSpan> {
        self.span_between(state.shown_life, state.red_life, player, scale)
    }

    /// The pixels of the bar between the shares of `from` and `to` of `player`'s life.
    fn span_between(&self, from: i32, to: i32, player: &Player, scale: f32) -> Option<BarSpan> {
        self.bar.pixels(scale).span_between(from, to, player.life_maximum())
    }
}

impl LifeBarState {
    pub(crate) fn new(player: &Player) -> Self {
        Self {
            shown_life: player.life(),
            red_life: player.life(),
            red_fine: fine(player.life()),
            red_floor: fine(player.life()),
            life_before_hit: fine(player.life()),
            red_hold: 0,
            done_for_round: false,
            animations: BarAnimations::default(),
        }
    }

    /// One tick of the bar. `values_move` is whether the tick runs: false on one that knockout
    /// slow motion holds back. `round_ended` is whether the round's end has stopped taking
    /// damage. Follows Ikemen-GO: the bar steps on every tick that runs, slow motion or not, so
    /// while the fight is slowed its lives move and its animations play as slowly as the fight.
    pub(crate) fn step(
        &mut self,
        bar: &LifeBar,
        animations: &AnimationFile,
        player: &Player,
        values_move: bool,
        round_ended: bool,
    ) {
        if !values_move {
            return;
        }
        self.animations.step(&bar.bar, animations);
        self.follow(player, round_ended);
    }

    /// Moves the shown and red lives toward `player`'s life on every tick, pauses included.
    /// Follows Ikemen-GO: being hit no longer holds the red life of a player done for the
    /// round, which is one that has lain knocked out, till it stands with life again before
    /// `round_ended`, the round's end.
    fn follow(&mut self, player: &Player, round_ended: bool) {
        if player.cells[cell::ALIVE] != 0 && player.life() > 0 && !round_ended {
            self.done_for_round = false;
        }
        if player.state_number() == KNOCKED_OUT_STATE {
            self.done_for_round = true;
        }
        let life = player.life();
        let fine = fine(life);
        if self.shown_life > life {
            let gap = (i64::from(self.shown_life) - i64::from(life) + 1) / i64::from(CATCH_UP_DIVISOR);
            self.shown_life = (i64::from(self.shown_life) - gap) as i32;
        } else {
            self.shown_life = life;
        }
        let counts_hits = player.get_hit.received_hits != 0;
        let being_hit = (counts_hits || player.move_type() == MoveType::BeingHit) && !self.done_for_round;
        if being_hit {
            if self.red_hold < RED_HOLD_TIME {
                self.red_hold = RED_HOLD_TIME;
                self.red_fine = self.life_before_hit;
                self.red_floor = self.life_before_hit;
            }
        } else {
            if self.red_hold > 0 {
                self.red_hold -= 1;
            }
            if self.red_hold <= 0 && fine < self.red_floor {
                let gap = (fine - self.red_floor) as f64;
                let share = gap / (fine_f64(player.life_maximum().max(1)));
                let drained = gap / (DRAIN_BASE - share * DRAIN_GROWTH);
                self.red_floor = (self.red_floor + drained as i64).max(fine);
            } else {
                self.red_floor = fine;
            }
            if self.red_hold <= 0 && self.red_fine > self.red_floor {
                self.red_fine += ((self.red_floor - self.red_fine) as f64 / RED_STEPS) as i64;
            }
            self.life_before_hit = fine;
        }
        let least = self.red_floor.max(fine);
        if self.red_fine < least {
            self.red_fine += (least - self.red_fine + 1) / i64::from(CATCH_UP_DIVISOR);
        }
        self.red_life = ((self.red_fine + FINE / 2) / FINE).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    }

    pub fn background_animations(&self) -> &[ElementState; BACKGROUND_ELEMENT_COUNT] {
        &self.animations.backgrounds
    }

    /// The animation state of `mid`.
    pub fn mid_animation(&self) -> &ElementState {
        &self.animations.mid
    }

    /// The animation state of `front`.
    pub fn front_animation(&self) -> &ElementState {
        &self.animations.front
    }
}

/// `life` in [`FINE`] parts of a life point.
fn fine(life: i32) -> i64 {
    i64::from(life) * FINE
}

/// `life` in [`FINE`] parts of a life point, as a float.
fn fine_f64(life: i32) -> f64 {
    fine(life) as f64
}

crate::digest_fields!(LifeBarState {
    shown_life,
    red_life,
    red_fine,
    red_floor,
    life_before_hit,
    red_hold,
    done_for_round,
    animations,
});

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn bar(keys: &str) -> LifeBar {
        let file = TextFile::parse(&format!("[Lifebar]\n{keys}"));
        LifeBar::from_section(file.section("Lifebar").unwrap(), "p1")
    }

    fn player_with(life: i32, maximum: i32) -> Player {
        let mut player = Player::with_life(life);
        player.cells[mugen_expressions::cell::LIFE_MAXIMUM] = maximum;
        player
    }

    #[test]
    fn a_bar_whose_range_goes_left_fills_from_its_right_end() {
        let bar = bar("p1.pos = 140,0\np1.range.x = 0,-99\n");
        let player = player_with(500, 1000);
        assert_eq!(
            bar.front_span(&player, &LifeBarState::new(&player), 1.0),
            Some(BarSpan { left: 91, right: 141 })
        );
    }

    #[test]
    fn a_bar_whose_range_goes_right_fills_from_its_left_end() {
        let bar = bar("p1.pos = 10,0\np1.range.x = 0,99\n");
        let player = player_with(333, 1000);
        assert_eq!(
            bar.front_span(&player, &LifeBarState::new(&player), 1.0),
            Some(BarSpan { left: 10, right: 43 })
        );
    }

    #[test]
    fn no_life_shows_no_front() {
        let bar = bar("p1.range.x = 0,100\n");
        let player = Player::with_life(0);
        assert_eq!(bar.front_span(&player, &LifeBarState::new(&player), 1.0), None);
    }

    #[test]
    fn the_mid_shows_between_the_life_and_the_red_life() {
        let bar = bar("p1.pos = 10,0\np1.range.x = 0,99\n");
        let player = player_with(500, 1000);
        let mut state = LifeBarState::new(&player);
        state.red_life = 800;
        assert_eq!(
            bar.mid_span(&player, &state, 1.0),
            Some(BarSpan { left: 60, right: 90 })
        );
        state.red_life = 500;
        assert_eq!(bar.mid_span(&player, &state, 1.0), None);
    }

    #[test]
    fn spans_scale_with_the_output() {
        let bar = bar("p1.pos = 10,0\np1.range.x = 0,99\n");
        let player = player_with(500, 1000);
        assert_eq!(
            bar.front_span(&player, &LifeBarState::new(&player), 2.0),
            Some(BarSpan { left: 20, right: 120 })
        );
    }

    #[test]
    fn at_a_fractional_scale_each_edge_is_rounded_once_from_the_unrounded_length() {
        // 101 motif pixels at 1.5 are 151.5 output pixels. A share of 0.3 of that is 45.45, so 45
        // pixels; a share of the length rounded first, 152, would be 45.6, so 46.
        const SCALE: f32 = 1.5;
        let player = player_with(300, 1000);
        let mut state = LifeBarState::new(&player);
        state.red_life = 700;
        let rightwards = bar("p1.pos = 10,0\np1.range.x = 0,100\n");
        assert_eq!(
            rightwards.front_span(&player, &state, SCALE),
            Some(BarSpan { left: 15, right: 60 }),
            "from 10 at 1.5, rounded on its own"
        );
        // 0.7 of 151.5 is 106.05, so 106.
        assert_eq!(
            rightwards.mid_span(&player, &state, SCALE),
            Some(BarSpan { left: 60, right: 121 })
        );
        let leftwards = bar("p1.pos = 140,0\np1.range.x = 0,-100\n");
        // Anchored just past 140, at 141 times 1.5, 211.5, so 212.
        assert_eq!(
            leftwards.front_span(&player, &state, SCALE),
            Some(BarSpan { left: 167, right: 212 })
        );
        assert_eq!(
            leftwards.mid_span(&player, &state, SCALE),
            Some(BarSpan { left: 106, right: 167 })
        );
    }

    /// Whether the round's end has stopped taking damage.
    const PLAYING: bool = false;
    const ROUND_ENDED: bool = true;

    /// A player of 1000 life that took 200 and is still being hit.
    fn hit_for_200() -> (Player, LifeBarState) {
        let mut player = Player::with_life(1000);
        let state = LifeBarState::new(&player);
        player.cells[mugen_expressions::cell::LIFE] = 800;
        player.cells[mugen_expressions::cell::MOVE_TYPE] =
            mugen_expressions::cell::move_type_number(MoveType::BeingHit);
        (player, state)
    }

    #[test]
    fn the_shown_life_closes_half_the_way_while_the_red_life_is_held() {
        let (player, mut state) = hit_for_200();
        let mut shown = Vec::new();
        for _ in 0..4 {
            state.follow(&player, PLAYING);
            shown.push((state.shown_life, state.red_life));
        }
        assert_eq!(shown, [(900, 1000), (850, 1000), (825, 1000), (812, 1000)]);
    }

    #[test]
    fn the_red_life_drains_once_the_player_is_no_longer_hit_and_the_hold_is_over() {
        let (mut player, mut state) = hit_for_200();
        state.follow(&player, PLAYING);
        player.cells[mugen_expressions::cell::MOVE_TYPE] = mugen_expressions::cell::move_type_number(MoveType::Idle);
        for _ in 1..RED_HOLD_TIME {
            state.follow(&player, PLAYING);
            assert_eq!(state.red_life, 1000, "held");
        }
        let mut last = state.red_life;
        for _ in 0..300 {
            state.follow(&player, PLAYING);
            assert!(state.red_life <= last);
            last = state.red_life;
        }
        assert_eq!(state.red_life, 800, "drained to the life");
    }

    #[test]
    fn a_player_lying_knocked_out_lets_its_red_life_drain() {
        let (mut player, mut state) = hit_for_200();
        state.follow(&player, PLAYING);
        player.cells[mugen_expressions::cell::STATE_NUMBER] = KNOCKED_OUT_STATE;
        for _ in 0..400 {
            state.follow(&player, PLAYING);
        }
        assert_eq!(state.red_life, 800);
    }

    #[test]
    fn a_knocked_out_player_stays_done_for_the_round_wherever_it_goes() {
        // Knocked out, it lies down, then state code takes it elsewhere, still being hit: its
        // red life drains all the same.
        let (mut player, mut state) = hit_for_200();
        player.cells[cell::ALIVE] = 0;
        state.follow(&player, PLAYING);
        player.cells[cell::STATE_NUMBER] = KNOCKED_OUT_STATE;
        state.follow(&player, PLAYING);
        player.cells[cell::STATE_NUMBER] = 5000;
        for _ in 0..400 {
            state.follow(&player, PLAYING);
        }
        assert_eq!(state.red_life, 800);
    }

    #[test]
    fn a_player_standing_with_life_again_is_held_by_its_hits_again() {
        let (mut player, mut state) = hit_for_200();
        player.cells[cell::ALIVE] = 1;
        player.cells[cell::STATE_NUMBER] = KNOCKED_OUT_STATE;
        state.follow(&player, PLAYING);
        player.cells[cell::STATE_NUMBER] = 5000;
        player.cells[cell::LIFE] = 600;
        state.follow(&player, PLAYING);
        assert_eq!(state.red_life, 800, "held at the life before the hit");
        // Once the round's end has come, a lying player stays done, alive or not.
        let (mut player, mut state) = hit_for_200();
        player.cells[cell::ALIVE] = 1;
        player.cells[cell::STATE_NUMBER] = KNOCKED_OUT_STATE;
        state.follow(&player, ROUND_ENDED);
        player.cells[cell::STATE_NUMBER] = 5000;
        for _ in 0..400 {
            state.follow(&player, ROUND_ENDED);
        }
        assert_eq!(state.red_life, 800, "drained");
    }

    #[test]
    fn a_new_run_of_hits_holds_the_red_life_at_the_life_before_it_and_leaves_the_shown_life() {
        let (mut player, mut state) = hit_for_200();
        state.follow(&player, PLAYING);
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Idle);
        for _ in 0..RED_HOLD_TIME + 300 {
            state.follow(&player, PLAYING);
        }
        assert_eq!((state.shown_life, state.red_life), (800, 800), "settled");
        player.cells[cell::LIFE] = 700;
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
        state.follow(&player, PLAYING);
        assert_eq!(state.red_life, 800, "held at the life before the hit");
        assert_eq!(state.shown_life, 750, "the shown life goes on closing half the way");
    }

    #[test]
    fn a_held_tick_moves_neither_life() {
        let bar = bar("p1.pos = 10,0\np1.range.x = 0,99\n");
        let (player, mut state) = hit_for_200();
        let before = state;
        state.step(&bar, &AnimationFile::default(), &player, false, PLAYING);
        assert_eq!(state, before);
    }

    #[test]
    fn the_shown_life_fills_at_once() {
        let mut player = player_with(500, 1000);
        let mut state = LifeBarState::new(&player);
        player.cells[mugen_expressions::cell::LIFE] = 700;
        state.follow(&player, PLAYING);
        assert_eq!(
            (state.shown_life, state.red_life),
            (700, 600),
            "the red life closes half the way up"
        );
        state.follow(&player, PLAYING);
        assert_eq!(state.red_life, 650);
    }

    #[test]
    fn any_life_an_i32_holds_follows_without_overflow() {
        let bar = bar("p1.pos = 10,0\np1.range.x = 0,99\n");
        let mut player = player_with(i32::MAX, i32::MAX);
        let mut state = LifeBarState::new(&player);
        player.cells[mugen_expressions::cell::LIFE] = i32::MAX / 2;
        player.cells[mugen_expressions::cell::MOVE_TYPE] =
            mugen_expressions::cell::move_type_number(MoveType::BeingHit);
        state.follow(&player, PLAYING);
        assert_eq!(state.red_life, i32::MAX, "held while hit");
        player.cells[mugen_expressions::cell::MOVE_TYPE] = mugen_expressions::cell::move_type_number(MoveType::Idle);
        for _ in 0..400 {
            state.follow(&player, PLAYING);
        }
        assert_eq!((state.shown_life, state.red_life), (i32::MAX / 2, i32::MAX / 2));
        assert_eq!(
            bar.front_span(&player, &state, 1.0),
            Some(BarSpan { left: 10, right: 60 })
        );
    }
}
