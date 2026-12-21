//! [`HitFlags`]: which opponents a `HitDef` can hit, or can be guarded by.

use mugen_expressions::StateType;

/// `hitflag` and `guardflag`: the states of an opponent an attack reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitFlags {
    /// `H`: standing.
    pub standing: bool,
    /// `L`: crouching.
    pub crouching: bool,
    /// `A`: in the air.
    pub air: bool,
    /// `F`: falling.
    pub falling: bool,
    /// `D`: lying down.
    pub lying_down: bool,
    /// `P`: projectiles, which a player's attack can cancel.
    pub projectiles: bool,
    /// `-`: only an opponent not being hit.
    pub only_not_being_hit: bool,
    /// `+`: only an opponent being hit.
    pub only_being_hit: bool,
}

/// What a hit's flags are matched against: the state of whom it reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HitTarget {
    pub state_type: StateType,
    /// Whether its move type is being hit.
    pub being_hit: bool,
    /// Whether the hit it last took makes it fall. Only counts while it is being hit.
    pub falling: bool,
    /// Whether it is guarding.
    pub guarding: bool,
}

impl HitFlags {
    /// `hitflag` when it isn't written: standing, crouching, air and falling.
    pub const DEFAULT_HIT: Self = Self {
        standing: true,
        crouching: true,
        air: true,
        falling: true,
        lying_down: false,
        projectiles: false,
        only_not_being_hit: false,
        only_being_hit: false,
    };

    /// `hitflag` as a `HitDef` writes it, `None` when it isn't written. Follows Ikemen-GO: only
    /// one that isn't written at all takes [`DEFAULT_HIT`](Self::DEFAULT_HIT); one written blank
    /// has no letters, so the hit reaches nobody.
    pub fn from_hit_flag(written: Option<&str>) -> Self {
        written.map_or(Self::DEFAULT_HIT, Self::from_text)
    }

    /// Reads the letters of `hitflag` or `guardflag`. Letters it doesn't know are left out.
    pub fn from_text(written: &str) -> Self {
        let mut flags = Self::default();
        for letter in written.trim().bytes() {
            match letter.to_ascii_lowercase() {
                b'h' => flags.standing = true,
                b'l' => flags.crouching = true,
                b'm' => {
                    flags.standing = true;
                    flags.crouching = true;
                }
                b'a' => flags.air = true,
                b'f' => flags.falling = true,
                b'd' => flags.lying_down = true,
                b'p' => flags.projectiles = true,
                b'-' => flags.only_not_being_hit = true,
                b'+' => flags.only_being_hit = true,
                _ => {}
            }
        }
        flags
    }

    /// Whether these flags, as a `hitflag`, let an attack hit `target`. Follows Ikemen-GO:
    ///
    /// - The target's state type needs its letter: `H` standing, `L` crouching, `A` in the air,
    ///   `D` lying down.
    /// - A target being hit and falling needs `F` too. A falling mark left from a hit no longer
    ///   counts once the target isn't being hit.
    /// - With `-`, only a target that isn't being hit.
    /// - With `+`, only a target that is being hit and isn't guarding.
    ///
    /// A `guardflag` is matched by [`lets_guard`](Self::lets_guard) instead.
    pub fn reach(self, target: HitTarget) -> bool {
        let state_letter = match target.state_type {
            StateType::Standing => self.standing,
            StateType::Crouching => self.crouching,
            StateType::Air => self.air,
            StateType::LyingDown => self.lying_down,
        };
        let falls_while_hit = target.being_hit && target.falling;
        state_letter
            && (self.falling || !falls_while_hit)
            && !(self.only_not_being_hit && target.being_hit)
            && !(self.only_being_hit && (!target.being_hit || target.guarding))
    }

    /// Whether these flags, as a `guardflag`, let `target` guard the attack. Follows Ikemen-GO:
    /// only its state type counts, `H` for standing, `L` for crouching and `A` in the air. A
    /// target lying down can't guard, whatever the letters, and `D`, `F`, `+` and `-` change
    /// nothing. Whether it is trying to guard is the caller's to ask.
    pub fn lets_guard(self, target: HitTarget) -> bool {
        match target.state_type {
            StateType::Standing => self.standing,
            StateType::Crouching => self.crouching,
            StateType::Air => self.air,
            StateType::LyingDown => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(state_type: StateType) -> HitTarget {
        HitTarget {
            state_type,
            being_hit: false,
            falling: false,
            guarding: false,
        }
    }

    #[test]
    fn m_is_standing_and_crouching() {
        let flags = HitFlags::from_text("M-");
        assert!(flags.reach(target(StateType::Standing)));
        assert!(flags.reach(target(StateType::Crouching)));
        assert!(!flags.reach(target(StateType::Air)));
    }

    #[test]
    fn a_throw_with_minus_misses_whom_is_being_hit() {
        let flags = HitFlags::from_text("M-");
        let hit = HitTarget {
            being_hit: true,
            ..target(StateType::Standing)
        };
        assert!(!flags.reach(hit));
    }

    #[test]
    fn plus_reaches_only_whom_is_being_hit() {
        let flags = HitFlags::from_text("MA+");
        assert!(!flags.reach(target(StateType::Standing)));
        let hit = HitTarget {
            being_hit: true,
            ..target(StateType::Standing)
        };
        assert!(flags.reach(hit));
        let guarding = HitTarget { guarding: true, ..hit };
        assert!(!flags.reach(guarding), "a target guarding isn't reached by +");
    }

    #[test]
    fn minus_misses_a_target_guarding_as_its_move_type_is_being_hit() {
        let guarding = HitTarget {
            being_hit: true,
            guarding: true,
            ..target(StateType::Standing)
        };
        assert!(!HitFlags::from_text("M-").reach(guarding));
        assert!(HitFlags::from_text("M").reach(guarding));
    }

    #[test]
    fn the_f_check_applies_only_to_a_target_being_hit() {
        let falling_but_not_hit = HitTarget {
            falling: true,
            ..target(StateType::Air)
        };
        assert!(HitFlags::from_text("A").reach(falling_but_not_hit));
        let falling_while_hit = HitTarget {
            being_hit: true,
            ..falling_but_not_hit
        };
        assert!(!HitFlags::from_text("A").reach(falling_while_hit));
        assert!(HitFlags::from_text("AF").reach(falling_while_hit));
        // `F` alone doesn't stand for the air.
        assert!(!HitFlags::from_text("F").reach(falling_while_hit));
    }

    #[test]
    fn a_blank_hitflag_reaches_nobody_and_an_unwritten_one_takes_the_default() {
        assert_eq!(HitFlags::from_hit_flag(None), HitFlags::DEFAULT_HIT);
        let blank = HitFlags::from_hit_flag(Some("  "));
        assert_eq!(blank, HitFlags::default());
        for state_type in [
            StateType::Standing,
            StateType::Crouching,
            StateType::Air,
            StateType::LyingDown,
        ] {
            assert!(!blank.reach(target(state_type)));
        }
    }

    #[test]
    fn a_guardflag_counts_only_the_state_letters() {
        let flags = HitFlags::from_text("MA");
        assert!(flags.lets_guard(target(StateType::Standing)));
        assert!(flags.lets_guard(target(StateType::Crouching)));
        assert!(flags.lets_guard(target(StateType::Air)));
        assert!(!HitFlags::from_text("H").lets_guard(target(StateType::Crouching)));
        assert!(!HitFlags::from_text("L").lets_guard(target(StateType::Standing)));
        // Nobody guards lying down, even with `D`.
        assert!(!HitFlags::from_text("MAD").lets_guard(target(StateType::LyingDown)));
        // `F`, `+` and `-` don't change a guard.
        let falling_while_hit = HitTarget {
            being_hit: true,
            falling: true,
            guarding: true,
            ..target(StateType::Air)
        };
        assert!(HitFlags::from_text("A").lets_guard(falling_while_hit));
        assert!(HitFlags::from_text("H+").lets_guard(target(StateType::Standing)));
        assert!(HitFlags::from_text("H-").lets_guard(HitTarget {
            being_hit: true,
            ..target(StateType::Standing)
        }));
    }

    #[test]
    fn falling_needs_f_and_lying_down_needs_d() {
        let falling = HitTarget {
            being_hit: true,
            falling: true,
            ..target(StateType::Air)
        };
        assert!(!HitFlags::from_text("A").reach(falling));
        assert!(HitFlags::DEFAULT_HIT.reach(falling));
        assert!(!HitFlags::DEFAULT_HIT.reach(target(StateType::LyingDown)));
        assert!(HitFlags::from_text("D").reach(target(StateType::LyingDown)));
    }

    #[test]
    fn nothing_written_guards_nothing() {
        assert!(!HitFlags::default().reach(target(StateType::Standing)));
        for state_type in [
            StateType::Standing,
            StateType::Crouching,
            StateType::Air,
            StateType::LyingDown,
        ] {
            assert!(!HitFlags::default().lets_guard(target(state_type)));
        }
    }
}
