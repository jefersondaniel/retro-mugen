//! [`CooperativeDummy`]: what training's dummy holds under its cooperative script.
//!
//! The script reads what the dummy sees on a tick, and holds directions and a button as it
//! faces: `Right` is forward and `Left` back. What it holds goes with what the dummy's own
//! buttons hold, and it holds no direction against one of theirs. Follows Ikemen-GO.
//!
//! On each tick of the fight its parts run in this order:
//!
//! 1. With Guard mode Auto, it guards an enemy attack close enough to guard, while it can, and
//!    that is all the tick does.
//! 2. With a Distance other than Any, it walks forward or back to keep it. While it walks, that
//!    is all the tick does. Follows Ikemen-GO.
//! 3. It holds its stance, Dummy mode, and mashes the jam button, which presses it for a tick
//!    and then leaves it for [`JAM_PAUSE_TICKS`]. Follows Ikemen-GO.
//!
//! Our own rule for guarding, as Ikemen-GO's is a flag of its own: it holds back while an enemy
//! attack or projectile is close enough to guard and it can guard, idle with control or guarding
//! already, as a person holding back does. On the ground it holds down too for an attack that can
//! be guarded only crouching, not for one that can be guarded only standing, and otherwise as its
//! stance crouches or not; in the air it holds back only. Once the attack is no longer close
//! enough it lets go, and the guard states take it out of guarding. An attack it can't guard the
//! way it stands still lands, as a guard lets it.

use mugen_input::{ButtonSet, PlayerButton};
use mugen_states::HitFlags;

use super::{ButtonJam, DummyDistance, DummySettings, DummyStance, GuardMode};

const UP: PlayerButton = PlayerButton::Up;
const DOWN: PlayerButton = PlayerButton::Down;
const BACK: PlayerButton = PlayerButton::Left;
const FORWARD: PlayerButton = PlayerButton::Right;

/// The width of the game its distances are given for: in a wider one they grow with it. As a
/// character's own units span the game's width, this scales them as Ikemen-GO does in the
/// character's units.
const DISTANCE_REFERENCE_WIDTH: f64 = 320.0;
/// Close: how far its front may be from its opponent's before it walks forward, and how far past
/// its own width an opponent behind it may be before it walks back to it.
const CLOSE_DISTANCE: f64 = 10.0;
/// Medium: how far its opponent may be before it walks forward, and how near before it walks
/// back.
const MEDIUM_MOST_DISTANCE: f64 = 130.0;
const MEDIUM_LEAST_DISTANCE: f64 = 80.0;
/// Far: how near its opponent may be before it walks back.
const FAR_DISTANCE: f64 = 260.0;
/// How many ticks the jam button is left after each press, before the next: a press every 12.
const JAM_PAUSE_TICKS: i32 = 11;

/// The directions of the dummy's own that keep the script from walking forward.
const AGAINST_WALKING_FORWARD: ButtonSet = ButtonSet::EMPTY.with(BACK).with(DOWN).with(UP);
/// The directions of the dummy's own that keep the script from walking back.
const AGAINST_WALKING_BACK: ButtonSet = ButtonSet::EMPTY.with(FORWARD).with(DOWN).with(UP);
/// The directions of the dummy's own that keep the script from crouching.
const AGAINST_CROUCHING: ButtonSet = ButtonSet::EMPTY.with(BACK).with(FORWARD).with(UP);
/// The directions of the dummy's own that keep the script from jumping.
const AGAINST_JUMPING: ButtonSet = ButtonSet::EMPTY.with(BACK).with(FORWARD).with(DOWN);
/// The directions of the dummy's own that keep the script from guarding.
const AGAINST_GUARDING: ButtonSet = ButtonSet::EMPTY.with(FORWARD).with(UP);

/// What the dummy sees as its script runs, at the start of a tick.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct DummySight {
    /// An enemy's attack or projectile was close enough in front of it to guard, as the last hit
    /// check found.
    pub threatened: bool,
    /// It is guarding, as the fight found on the last tick.
    pub guarding: bool,
    /// It is idle and has control.
    pub free: bool,
    pub on_the_ground: bool,
    pub falling: bool,
    /// How far its opponent is: `P2BodyDist X`, from the front of its body to its opponent's,
    /// along where it faces, in game units. Below zero, its opponent is behind it.
    pub distance: f64,
    /// It is at the screen's edge, where it can't walk back: its back is no farther from the
    /// screen's edge behind it than a distance of the script's own, scaled as the others.
    pub at_screen_edge: bool,
    /// A walk it started goes on once its distance is kept: while it and its opponent move along
    /// x the same way on the screen, neither of them with its back against the screen's edge.
    pub walk_carries_on: bool,
    /// Its body's width on the ground, front and back together, in game units.
    pub ground_width: f64,
    /// What its own buttons hold, as it faces.
    pub own_held: ButtonSet,
    /// What its opponent's attack can be guarded at, while it attacks.
    pub attack_guard_flags: Option<HitFlags>,
    /// `GameWidth`.
    pub game_width: u32,
}

impl DummySight {
    /// `distance`, given for a game [`DISTANCE_REFERENCE_WIDTH`] wide, in the game units of one
    /// `game_width` wide.
    pub(crate) fn scaled_to(game_width: u32, distance: f64) -> f64 {
        distance * game_width as f64 / DISTANCE_REFERENCE_WIDTH
    }

    /// `distance`, given in the script's own units, in the units the sight measures.
    fn scaled(&self, distance: f64) -> f64 {
        Self::scaled_to(self.game_width, distance)
    }
}

/// What the cooperative script holds, as the dummy faces, and what it keeps from tick to tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CooperativeDummy {
    /// What it holds on this tick.
    held: ButtonSet,
    /// Ticks left before the jam button is pressed again.
    jam_wait: i32,
    /// The walk it is on, kept until its distance is kept and the walk doesn't carry on.
    walking: Option<Walk>,
}

/// A walk the script asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Walk {
    Forward,
    Back,
}

impl CooperativeDummy {
    /// What it holds on a tick of the fight, as the dummy faces.
    pub(crate) fn next(&mut self, settings: &DummySettings, sight: &DummySight) -> ButtonSet {
        self.held = ButtonSet::EMPTY;
        if !self.guards(settings, sight) && !self.walks(settings, sight) {
            self.hold_stance(settings.stance, sight);
            self.jam(settings.jam);
        }
        self.held
    }

    /// Lets go of everything, as outside the fight. A change in the menu doesn't: the settings
    /// it is given each tick change, and it goes on.
    pub(crate) fn rest(&mut self) {
        *self = Self::default();
    }

    fn hold(&mut self, button: PlayerButton) {
        self.held.insert(button);
    }

    /// Holds `button` unless the dummy's own buttons hold any of `against`.
    fn hold_unless(&mut self, button: PlayerButton, against: ButtonSet, sight: &DummySight) {
        if !sight.own_held.contains_any(against) {
            self.hold(button);
        }
    }

    /// Guards as Guard mode says. True when that is all the tick does.
    fn guards(&mut self, settings: &DummySettings, sight: &DummySight) -> bool {
        let can_guard = sight.free || sight.guarding;
        if settings.guard != GuardMode::Auto || !sight.threatened || !can_guard {
            return false;
        }
        if sight.own_held.contains_any(AGAINST_GUARDING) {
            return false;
        }
        self.hold(BACK);
        if sight.on_the_ground && crouches_to_guard(settings.stance, sight.attack_guard_flags) {
            self.hold(DOWN);
        }
        true
    }

    /// Walks to the distance asked for, forward or back alone. True while it walks.
    fn walks(&mut self, settings: &DummySettings, sight: &DummySight) -> bool {
        match Self::walk_for(settings.distance, sight) {
            Some(walk) => self.walking = Some(walk),
            None if !sight.walk_carries_on => self.walking = None,
            None => {}
        }
        match self.walking {
            Some(Walk::Forward) => self.hold_unless(FORWARD, AGAINST_WALKING_FORWARD, sight),
            Some(Walk::Back) => self.hold_unless(BACK, AGAINST_WALKING_BACK, sight),
            None => return false,
        }
        true
    }

    /// Which way the dummy walks for `distance`, if any. Any never walks, and walking back
    /// away from its opponent stops at the screen's edge.
    fn walk_for(distance: DummyDistance, sight: &DummySight) -> Option<Walk> {
        let can_back_away = !sight.at_screen_edge;
        match distance {
            DummyDistance::Any => None,
            DummyDistance::Close if sight.distance > sight.scaled(CLOSE_DISTANCE) => Some(Walk::Forward),
            // Its opponent is behind it, and back is towards it.
            DummyDistance::Close if sight.distance < -(sight.ground_width + sight.scaled(CLOSE_DISTANCE)) => {
                Some(Walk::Back)
            }
            DummyDistance::Medium if sight.distance > sight.scaled(MEDIUM_MOST_DISTANCE) => Some(Walk::Forward),
            DummyDistance::Medium if sight.distance < sight.scaled(MEDIUM_LEAST_DISTANCE) && can_back_away => {
                Some(Walk::Back)
            }
            DummyDistance::Far if sight.distance < sight.scaled(FAR_DISTANCE) && can_back_away => Some(Walk::Back),
            DummyDistance::Close | DummyDistance::Medium | DummyDistance::Far => None,
        }
    }

    /// Stands, crouches, or jumps again, as its stance says: Jump holds up all along, W Jump
    /// holds it on the ground and while it falls, so that it jumps again in the air.
    fn hold_stance(&mut self, stance: DummyStance, sight: &DummySight) {
        match stance {
            DummyStance::Stand => {}
            DummyStance::Crouch => self.hold_unless(DOWN, AGAINST_CROUCHING, sight),
            DummyStance::Jump => self.hold_unless(UP, AGAINST_JUMPING, sight),
            DummyStance::AirJump => {
                if sight.on_the_ground || sight.falling {
                    self.hold_unless(UP, AGAINST_JUMPING, sight);
                }
            }
        }
    }

    /// Mashes the jam button: a press for a tick, then [`JAM_PAUSE_TICKS`] without.
    fn jam(&mut self, jam: ButtonJam) {
        let ButtonJam::Button(button) = jam else {
            self.jam_wait = 0;
            return;
        };
        if self.jam_wait > 0 {
            self.jam_wait -= 1;
            return;
        }
        self.jam_wait = JAM_PAUSE_TICKS;
        self.hold(button);
    }
}

/// Whether the dummy holds down to guard an attack that can be guarded at `flags`, standing as
/// `stance` says: for one that can be guarded only crouching, not for one that can be guarded
/// only standing, and otherwise as its stance crouches or not.
fn crouches_to_guard(stance: DummyStance, flags: Option<HitFlags>) -> bool {
    let flags = flags.unwrap_or_default();
    match (flags.standing, flags.crouching) {
        (false, true) => true,
        (true, false) => false,
        _ => stance == DummyStance::Crouch,
    }
}

crate::digest_variants!(Walk {
    Forward => 0,
    Back => 1,
});
crate::digest_fields!(CooperativeDummy {
    held,
    jam_wait,
    walking
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DummyControl;

    fn settings() -> DummySettings {
        DummySettings {
            control: DummyControl::Cooperative,
            ..DummySettings::at_start(4)
        }
    }

    /// A game twice 320 wide, so the script's distances double.
    const GAME_WIDTH: u32 = 640;
    const SCALE: f64 = 2.0;

    fn sight() -> DummySight {
        DummySight {
            threatened: false,
            guarding: false,
            free: true,
            on_the_ground: true,
            falling: false,
            distance: 200.0,
            at_screen_edge: false,
            walk_carries_on: false,
            ground_width: 62.0,
            own_held: ButtonSet::EMPTY,
            attack_guard_flags: None,
            game_width: GAME_WIDTH,
        }
    }

    fn buttons(held: &[PlayerButton]) -> ButtonSet {
        held.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    fn flags(written: &str) -> Option<HitFlags> {
        Some(HitFlags::from_text(written))
    }

    #[test]
    fn with_guard_auto_it_holds_back_as_an_attack_comes_and_lets_go_once_it_has_gone() {
        let auto = DummySettings {
            guard: GuardMode::Auto,
            ..settings()
        };
        let crouching = DummySettings {
            stance: DummyStance::Crouch,
            ..auto
        };
        let mut dummy = CooperativeDummy::default();
        let coming = |written: &str| DummySight {
            threatened: true,
            attack_guard_flags: flags(written),
            ..sight()
        };
        assert_eq!(
            dummy.next(&auto, &coming("MA")),
            buttons(&[BACK]),
            "standing, as it stands"
        );
        assert_eq!(dummy.next(&auto, &coming("L")), buttons(&[BACK, DOWN]), "low only");
        assert_eq!(dummy.next(&crouching, &coming("HA")), buttons(&[BACK]), "high only");
        assert_eq!(
            dummy.next(&crouching, &coming("M")),
            buttons(&[BACK, DOWN]),
            "as it crouches"
        );
        assert_eq!(
            dummy.next(&auto, &coming("")),
            buttons(&[BACK]),
            "unguardable: it tries all the same"
        );
        let in_the_air = DummySight {
            on_the_ground: false,
            ..coming("L")
        };
        assert_eq!(dummy.next(&auto, &in_the_air), buttons(&[BACK]), "back only in the air");

        let guarding = DummySight {
            free: false,
            guarding: true,
            ..coming("MA")
        };
        assert_eq!(dummy.next(&auto, &guarding), buttons(&[BACK]), "it keeps guarding");
        let being_hit = DummySight {
            free: false,
            ..coming("MA")
        };
        assert!(dummy.next(&auto, &being_hit).is_empty(), "being hit, it can't start");
        let own_forward = DummySight {
            own_held: buttons(&[FORWARD]),
            ..coming("MA")
        };
        assert!(dummy.next(&auto, &own_forward).is_empty(), "never against its own keys");
        assert!(
            dummy.next(&auto, &sight()).is_empty(),
            "the attack has gone: it lets go"
        );

        // Guarding is all it does: no walk, no stance, no jam.
        let busy = DummySettings {
            distance: DummyDistance::Medium,
            stance: DummyStance::Jump,
            jam: ButtonJam::Button(PlayerButton::A),
            ..auto
        };
        assert_eq!(dummy.next(&busy, &coming("MA")), buttons(&[BACK]));
    }

    #[test]
    fn without_guard_it_never_holds_back() {
        let mut dummy = CooperativeDummy::default();
        let coming = DummySight {
            threatened: true,
            ..sight()
        };
        assert!(!dummy.next(&settings(), &coming).contains(BACK));
    }

    #[test]
    fn it_holds_its_stance() {
        let with = |stance| DummySettings { stance, ..settings() };
        let mut dummy = CooperativeDummy::default();
        let rising = DummySight {
            on_the_ground: false,
            ..sight()
        };
        let falling = DummySight {
            falling: true,
            ..rising
        };
        assert!(dummy.next(&with(DummyStance::Stand), &sight()).is_empty());
        for each in [sight(), rising, falling] {
            assert_eq!(dummy.next(&with(DummyStance::Crouch), &each), buttons(&[DOWN]));
            assert_eq!(
                dummy.next(&with(DummyStance::Jump), &each),
                buttons(&[UP]),
                "up all along"
            );
        }
        let air_jump = with(DummyStance::AirJump);
        assert_eq!(
            dummy.next(&air_jump, &sight()),
            buttons(&[UP]),
            "it jumps from the ground"
        );
        assert!(dummy.next(&air_jump, &rising).is_empty(), "it lets go as it rises");
        assert_eq!(
            dummy.next(&air_jump, &falling),
            buttons(&[UP]),
            "and jumps again as it falls"
        );

        let own_back = DummySight {
            own_held: buttons(&[BACK]),
            ..sight()
        };
        assert!(
            dummy.next(&with(DummyStance::Crouch), &own_back).is_empty(),
            "never against its own keys"
        );
        let own_down = DummySight {
            own_held: buttons(&[DOWN]),
            ..sight()
        };
        assert!(dummy.next(&with(DummyStance::Jump), &own_down).is_empty());
        assert_eq!(dummy.next(&with(DummyStance::Crouch), &own_down), buttons(&[DOWN]));
    }

    /// What a dummy just rested holds with `distance` at `away`, in the script's own units.
    fn walking(distance: DummyDistance, away: f64, at_screen_edge: bool) -> ButtonSet {
        let at = DummySight {
            distance: away * SCALE,
            at_screen_edge,
            ..sight()
        };
        CooperativeDummy::default().next(&DummySettings { distance, ..settings() }, &at)
    }

    #[test]
    fn it_walks_to_the_distance_scaled_to_the_game() {
        let forward = buttons(&[FORWARD]);
        let back = buttons(&[BACK]);
        let still = ButtonSet::EMPTY;
        for away in [-100.0, 5.0, 100.0, 1000.0] {
            assert_eq!(walking(DummyDistance::Any, away, false), still);
        }
        assert_eq!(walking(DummyDistance::Close, 11.0, false), forward);
        assert_eq!(
            walking(DummyDistance::Close, 9.0, false),
            still,
            "a 320-wide game's 10 would walk"
        );
        assert_eq!(
            walking(DummyDistance::Close, -20.0, false),
            still,
            "behind it, within its width"
        );
        let crossed_up = -(sight().ground_width / SCALE + 11.0);
        assert_eq!(
            walking(DummyDistance::Close, crossed_up, true),
            back,
            "back towards it, at the edge too"
        );

        assert_eq!(walking(DummyDistance::Medium, 131.0, false), forward);
        assert_eq!(walking(DummyDistance::Medium, 100.0, false), still);
        assert_eq!(walking(DummyDistance::Medium, 79.0, false), back);
        assert_eq!(walking(DummyDistance::Medium, 79.0, true), still, "not past the edge");

        assert_eq!(walking(DummyDistance::Far, 259.0, false), back);
        assert_eq!(
            walking(DummyDistance::Far, 261.0, false),
            still,
            "it never walks forward"
        );
        assert_eq!(walking(DummyDistance::Far, 259.0, true), still);
    }

    #[test]
    fn a_walk_goes_on_while_both_move_alike_and_never_against_its_own_keys() {
        let medium = DummySettings {
            distance: DummyDistance::Medium,
            ..settings()
        };
        let mut dummy = CooperativeDummy::default();
        let near = DummySight {
            distance: 70.0 * SCALE,
            ..sight()
        };
        assert_eq!(dummy.next(&medium, &near), buttons(&[BACK]));
        let kept_but_followed = DummySight {
            distance: 100.0 * SCALE,
            walk_carries_on: true,
            ..sight()
        };
        assert_eq!(dummy.next(&medium, &kept_but_followed), buttons(&[BACK]), "it goes on");
        let kept = DummySight {
            distance: 100.0 * SCALE,
            ..sight()
        };
        assert!(dummy.next(&medium, &kept).is_empty(), "then stops");

        let own_down = DummySight {
            own_held: buttons(&[DOWN]),
            ..near
        };
        let busy = DummySettings {
            stance: DummyStance::Jump,
            jam: ButtonJam::Button(PlayerButton::A),
            ..medium
        };
        assert!(
            dummy.next(&busy, &own_down).is_empty(),
            "a walk its own keys stop still takes the tick: no stance and no jam"
        );
    }

    #[test]
    fn a_crouching_dummy_lets_go_of_down_to_walk_at_once() {
        let crouching = DummySettings {
            stance: DummyStance::Crouch,
            distance: DummyDistance::Medium,
            ..settings()
        };
        let mut dummy = CooperativeDummy::default();
        let close = DummySight {
            distance: 100.0 * SCALE,
            ..sight()
        };
        assert_eq!(dummy.next(&crouching, &close), buttons(&[DOWN]));
        let far = DummySight {
            distance: 200.0 * SCALE,
            ..sight()
        };
        assert_eq!(
            dummy.next(&crouching, &far),
            buttons(&[FORWARD]),
            "on the first tick it must walk"
        );
    }

    #[test]
    fn it_mashes_the_jam_button_every_few_ticks() {
        let jamming = DummySettings {
            jam: ButtonJam::Button(PlayerButton::B),
            ..settings()
        };
        let mut dummy = CooperativeDummy::default();
        let pressed: Vec<usize> = (0..3 * (JAM_PAUSE_TICKS as usize + 1))
            .filter(|_| dummy.next(&jamming, &sight()) == buttons(&[PlayerButton::B]))
            .collect();
        assert_eq!(pressed, [0, 12, 24], "a tick pressed, then eleven left");

        dummy.next(&jamming, &sight());
        dummy.rest();
        assert_eq!(dummy, CooperativeDummy::default(), "rest lets go of everything");
        assert_eq!(
            dummy.next(&jamming, &sight()),
            buttons(&[PlayerButton::B]),
            "and presses again at once"
        );

        // Walking, the jam waits where it was.
        let walking_away = DummySettings {
            distance: DummyDistance::Far,
            ..jamming
        };
        let mut dummy = CooperativeDummy::default();
        dummy.next(&jamming, &sight());
        for _ in 0..2 * JAM_PAUSE_TICKS {
            assert_eq!(dummy.next(&walking_away, &sight()), buttons(&[BACK]));
        }
        let held: Vec<bool> = (0..JAM_PAUSE_TICKS + 1)
            .map(|_| dummy.next(&jamming, &sight()).contains(PlayerButton::B))
            .collect();
        assert_eq!(held.iter().position(|pressed| *pressed), Some(JAM_PAUSE_TICKS as usize));
    }

    /// Follows Ikemen-GO: a jam button changed between presses waits out the pause the last
    /// press started.
    #[test]
    fn another_jam_button_is_first_pressed_when_the_pause_runs_out() {
        let jamming = |button| DummySettings {
            jam: ButtonJam::Button(button),
            ..settings()
        };
        let mut dummy = CooperativeDummy::default();
        assert_eq!(
            dummy.next(&jamming(PlayerButton::B), &sight()),
            buttons(&[PlayerButton::B])
        );
        const INTO_THE_PAUSE: i32 = 4;
        for _ in 0..INTO_THE_PAUSE {
            dummy.next(&jamming(PlayerButton::B), &sight());
        }
        let first_c = (0..=JAM_PAUSE_TICKS)
            .position(|_| dummy.next(&jamming(PlayerButton::C), &sight()) == buttons(&[PlayerButton::C]));
        assert_eq!(
            first_c,
            Some((JAM_PAUSE_TICKS - INTO_THE_PAUSE) as usize),
            "twelve ticks after B, as B would have been"
        );
    }

    /// Follows Ikemen-GO: a walk the script is on goes on through a change of distance, for as
    /// long as it carries on.
    #[test]
    fn a_walk_goes_on_through_a_change_of_distance_while_it_carries_on() {
        let far = DummySettings {
            distance: DummyDistance::Far,
            ..settings()
        };
        let any = DummySettings {
            distance: DummyDistance::Any,
            ..settings()
        };
        let near = DummySight {
            distance: 100.0,
            ..sight()
        };
        let mut dummy = CooperativeDummy::default();
        assert_eq!(dummy.next(&far, &near), buttons(&[BACK]), "walking away");
        let carrying_on = DummySight {
            walk_carries_on: true,
            ..near
        };
        assert_eq!(dummy.next(&any, &carrying_on), buttons(&[BACK]), "still walking");
        assert_eq!(dummy.next(&any, &near), ButtonSet::EMPTY, "until it stops carrying on");
    }
}
