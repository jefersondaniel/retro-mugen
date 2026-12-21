//! What a way into a move asks that only the fight it is made in answers, and the one verdict
//! every route to a computer player's press goes by: [`MoveCatalog::verdict_of`].
//!
//! A way's triggers are read once, at load ([`mugen_states::Requirements`]). Most of what they ask
//! is its own player's to meet where it stands, and the planner reads it there. Three things are
//! the fight's to answer, and are kept with the way as its [`WayCondition`]:
//!
//! - **who plays each side**, as the fight answers `AILevel` where it says who plays,
//!   worked out at load for every pair of answers ([`RoleTruth`]);
//! - **a variable of its own player's whose writes depend on who plays**, asked to be other than
//!   0 or compared with a number: what it holds is what the fight wrote, a flag or a mode set
//!   once among it, which no reading of who plays now undoes, so the player's own variable is
//!   read, as a person knows the mode their character is in;
//! - **the state number the opponent is in**, as it is seen, late as the level sees;
//! - **how many helpers or projectiles of its own its player has out**, by a written id, against a
//!   number ([`CountTest`]): what its player sees on the screen, read where it decides, as a
//!   person sees their shot still out.
//!
//! A way that reads a variable, an explod or a helper its files show to be written by who plays,
//! in a way the roles and flags a player sees don't settle, is withheld: it is no press of the
//! computer's at all, and is counted. A link that runs only through an index that isn't read is
//! one more unread condition of the player's own.
//!
//! What else a way leaves unread, of its own player's (its height, its speed, its life, a helper
//! or shot of its own asked of by an id worked out in the fight) or of the opponent's that the
//! screen doesn't show (a variable, a command), is open to the rehearsal's witness and a bounded
//! live try: a person playing the character presses the move and sees whether it comes out, and
//! the character's own trigger, not the computer, reads what it reads. Which of the two it is is kept on the verdict, to be counted.
//!
//! The verdict has three values: impossible in this fight, available under these conditions
//! (holding now or not), and unresolved, withheld or open to a live try. It is plain data read
//! through a `match`, with nothing allocated.

use mugen_states::{CountTest, OpponentStateReader, RoleTruth, StateRange, VariableTest};

use crate::{MoveCatalog, MoveWay};

/// The most tests of its own player's variables whose writes depend on who plays a catalog
/// follows. A way that makes one past them is withheld.
pub const MOST_ROLE_TESTS: usize = u16::BITS as usize;
/// The most enemies a fight has: the root players of the other side, two in a team.
pub const MOST_ENEMIES: usize = 2;
/// The most tests of how many helpers or projectiles of its own its player has out a catalog
/// follows. A way that makes one past them leaves it to a live try, as before it was read.
pub const MOST_COUNT_TESTS: usize = u32::BITS as usize;

/// Which of a catalog's [role tests](MoveCatalog::role_tests) hold, a bit each by their places.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RoleTestsHeld {
    bits: u16,
}

impl RoleTestsHeld {
    pub const NONE: Self = Self { bits: 0 };

    /// The flag at `place` among the catalog's, beside these.
    pub const fn with(self, place: usize) -> Self {
        Self {
            bits: self.bits | 1 << place,
        }
    }

    /// Whether every one of `wanted` is among these.
    pub const fn contains_all(self, wanted: Self) -> bool {
        self.bits & wanted.bits == wanted.bits
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }
}

/// Which of a catalog's [count tests](MoveCatalog::count_tests) hold, a bit each by their places.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CountTestsHeld {
    bits: u32,
}

impl CountTestsHeld {
    pub const NONE: Self = Self { bits: 0 };

    /// The test at `place` among the catalog's, beside these.
    pub const fn with(self, place: usize) -> Self {
        Self {
            bits: self.bits | 1 << place,
        }
    }

    /// Whether every one of `wanted` is among these.
    pub const fn contains_all(self, wanted: Self) -> bool {
        self.bits & wanted.bits == wanted.bits
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }
}

/// What the fight answers of one enemy, as a player sees it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EnemyFacts {
    /// What `AILevel` answers of it where it says who plays: 0 for a person.
    pub level: u8,
    /// The state number its own body is seen in, as late as the player sees: what `enemy, StateNo`
    /// and `enemynear, StateNo` ask. `None` before it is seen.
    pub seen_state: Option<i32>,
    /// The state number of the body seen in its place, as late: its own, or that of a helper of
    /// its that the fight has the player face as its opponent instead, which `P2StateNo` asks.
    pub seen_in_its_place: Option<i32>,
}

/// What the fight answers to the conditions of a player's ways, as the player sees it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FightFacts {
    /// What `AILevel` answers of its own player where it says who plays: 0 for a person.
    pub own_level: u8,
    /// Each enemy, in the fight's order: `enemy(0)` first.
    pub enemies: [Option<EnemyFacts>; MOST_ENEMIES],
    /// Which of its catalog's role tests hold of its player's variables.
    pub tests_held: RoleTestsHeld,
    /// Which of its catalog's count tests hold of what its player has out.
    pub counts_held: CountTestsHeld,
}

/// What a way leaves unread that keeps its verdict unresolved.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unread {
    /// Who plays, in a way nothing a player sees settles: a test that reads more than who plays,
    /// a variable shown to be written by who plays and read in another way than as a test of it
    /// against a number, such an explod or helper, a test past [`MOST_ROLE_TESTS`]. The way is
    /// withheld.
    WhoPlays,
    /// Something of its own player's, open to a live try.
    OwnPlayers,
    /// Something of the opponent's the screen doesn't show, a variable or a command: open to a
    /// live try as its own player's is.
    OpponentsUnseen,
}

/// What one way asks of the opponent's state number, as one reader reads it: its states laid out
/// in the catalog's condition ranges, `allowed_count` it has to be in one of when that isn't 0,
/// then `refused_count` it can't be in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OpponentCondition {
    pub reader: OpponentStateReader,
    pub first_range: u32,
    pub allowed_count: u16,
    pub refused_count: u16,
    /// No state passes it.
    pub contradictory: bool,
}

/// What a way asks that only the fight answers. A way that asks none of it has none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WayCondition {
    pub roles: RoleTruth,
    /// The role tests it asks to hold.
    pub tests_held: RoleTestsHeld,
    /// It asks who plays in a way nothing a player sees settles.
    pub withheld: bool,
    /// The count tests it asks to hold.
    pub counts_held: CountTestsHeld,
    /// Where what it asks of the opponent's state is among the catalog's opponent conditions.
    pub first_opponent: u32,
    pub opponent_count: u16,
}

/// What a way's condition comes to in a fight, as a player sees it now.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ConditionVerdict {
    /// Who plays shuts it.
    Impossible,
    /// It asks who plays in a way the roles and flags seen don't settle: withheld.
    Withheld,
    /// What it asks is known, and doesn't hold now.
    NotNow,
    Holds,
}

/// What a way comes to in a fight: the one verdict every route to a computer player's press
/// asks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WayVerdict {
    /// It can't pass in this fight: who plays shuts it.
    Impossible,
    /// It passes under conditions that are all read, as far as the fight decides them, and they
    /// hold now or not.
    Available { holds_now: bool },
    /// What it asks isn't all read, and `unread` says what of it: withheld where that is who
    /// plays, open to a live try otherwise.
    Unresolved { unread: Unread },
}

impl WayVerdict {
    /// What a way with the verdict `condition` on its condition comes to, `left_unread` being
    /// what else it leaves unread ([`MoveWay::left_unread`]).
    pub const fn of(condition: ConditionVerdict, left_unread: Option<Unread>) -> Self {
        match (condition, left_unread) {
            (ConditionVerdict::Impossible, _) => Self::Impossible,
            (ConditionVerdict::Withheld, _) => Self::Unresolved {
                unread: Unread::WhoPlays,
            },
            (ConditionVerdict::NotNow, _) => Self::Available { holds_now: false },
            (ConditionVerdict::Holds, Some(unread)) => Self::Unresolved { unread },
            (ConditionVerdict::Holds, None) => Self::Available { holds_now: true },
        }
    }

    /// Whether it is withheld: no press of the computer's in this fight, as things stand.
    pub const fn is_withheld(self) -> bool {
        matches!(
            self,
            Self::Unresolved {
                unread: Unread::WhoPlays
            }
        )
    }

    /// Whether a computer player may press for it now: it is available and holds now, or open
    /// to a live try.
    pub const fn may_be_pressed(self) -> bool {
        match self {
            Self::Available { holds_now } => holds_now,
            Self::Unresolved { unread } => !matches!(unread, Unread::WhoPlays),
            Self::Impossible => false,
        }
    }

    /// Whether it may come out of buttons pressed now, as far as anything says: what is asked
    /// when what a press makes, or whether a resting attack may come out, is weighed. Only who
    /// plays shutting it says no: what is seen late may be otherwise now.
    pub const fn may_come_out(self) -> bool {
        !matches!(self, Self::Impossible)
    }
}

impl MoveCatalog {
    /// The tests of its own character's variables whose writes depend on who plays that its ways
    /// make: what a fight shows the computer of its own player, as [`RoleTestsHeld`] by their
    /// places here.
    pub fn role_tests(&self) -> &[VariableTest] {
        &self.role_tests
    }

    /// The tests of how many helpers or projectiles of its own its player has out that its ways
    /// make: what a fight shows the computer of its own player, as [`CountTestsHeld`] by their
    /// places here.
    pub fn count_tests(&self) -> &[CountTest] {
        &self.count_tests
    }

    /// Every condition its ways have, by their places: what [`MoveWay::condition`] names.
    pub fn way_conditions(&self) -> &[WayCondition] {
        &self.way_conditions
    }

    /// Whether any of its ways' conditions asks the state an opponent is seen in: of a catalog
    /// whose ways ask none, no fight's facts need what state an enemy is in.
    pub fn asks_an_opponents_state(&self) -> bool {
        !self.opponent_conditions.is_empty()
    }

    /// What `way` comes to in a fight that answers `facts`. See the module's notes.
    pub fn verdict_of(&self, way: &MoveWay, facts: &FightFacts) -> WayVerdict {
        let condition = match way.condition {
            None => ConditionVerdict::Holds,
            Some(index) => self.condition_verdict(index, facts),
        };
        WayVerdict::of(condition, way.left_unread())
    }

    /// What the condition at `index` comes to in a fight that answers `facts`.
    pub fn condition_verdict(&self, index: u16, facts: &FightFacts) -> ConditionVerdict {
        let Some(condition) = self.way_conditions.get(index as usize) else {
            return ConditionVerdict::Withheld;
        };
        if condition.withheld {
            return ConditionVerdict::Withheld;
        }
        let mut verdict = ConditionVerdict::Holds;
        if !condition.roles.always() {
            // Every enemy there is is asked of alike: with two of different levels, `enemy` and
            // `enemynear` may read either, and only an answer both give settles it.
            let mut answers =
                (facts.enemies.iter().flatten()).map(|enemy| condition.roles.at(facts.own_level, enemy.level));
            let first = answers.next().flatten();
            let agreed = first.filter(|first| answers.all(|answer| answer == Some(*first)));
            // One that compares `enemy` with `enemynear` is worked out as if they were one player:
            // with two of different levels, they may not be.
            let mut levels = facts.enemies.iter().flatten().map(|enemy| enemy.level);
            let first_level = levels.next();
            let enemies_differ = levels.any(|level| Some(level) != first_level);
            let agreed = agreed.filter(|_| !(condition.roles.reads_two_enemies() && enemies_differ));
            match agreed {
                Some(false) => return ConditionVerdict::Impossible,
                Some(true) => {}
                None => return ConditionVerdict::Withheld,
            }
        }
        if !facts.tests_held.contains_all(condition.tests_held)
            || !facts.counts_held.contains_all(condition.counts_held)
        {
            verdict = ConditionVerdict::NotNow;
        }
        let first = condition.first_opponent as usize;
        for opponent in &self.opponent_conditions[first..first + condition.opponent_count as usize] {
            // Available only while the opponent is seen in a state it allows.
            if !self.opponent_condition_holds(opponent, facts) {
                verdict = ConditionVerdict::NotNow;
            }
        }
        verdict
    }

    /// Whether `opponent` is seen to hold of the enemies `facts` shows: not of an enemy not seen
    /// yet, nor of two that its reader may read either of unless both are seen to.
    fn opponent_condition_holds(&self, opponent: &OpponentCondition, facts: &FightFacts) -> bool {
        // Each reader asks the body the fight asks it of: `P2StateNo` the player's opponent,
        // which a helper standing in for its enemy is, a redirection to an enemy its own body.
        let holds = |enemy: &EnemyFacts| {
            let seen = match opponent.reader {
                OpponentStateReader::P2StateNumber => enemy.seen_in_its_place,
                OpponentStateReader::EnemyStateNumber | OpponentStateReader::EnemyNearStateNumber => enemy.seen_state,
            };
            seen.is_some_and(|state| self.opponent_allows(opponent, state))
        };
        match opponent.reader {
            OpponentStateReader::EnemyStateNumber => facts.enemies[0].as_ref().is_some_and(holds),
            OpponentStateReader::P2StateNumber | OpponentStateReader::EnemyNearStateNumber => {
                let mut enemies = facts.enemies.iter().flatten().peekable();
                enemies.peek().is_some() && enemies.all(holds)
            }
        }
    }

    /// Whether an opponent in state `number` passes `opponent`.
    pub(crate) fn opponent_allows(&self, opponent: &OpponentCondition, number: i32) -> bool {
        let first = opponent.first_range as usize;
        let allowed = &self.condition_ranges[first..first + opponent.allowed_count as usize];
        let refused_from = first + opponent.allowed_count as usize;
        let refused = &self.condition_ranges[refused_from..refused_from + opponent.refused_count as usize];
        let is_allowed = allowed.is_empty() || allowed.iter().any(|range: &StateRange| range.contains(number));
        !opponent.contradictory && is_allowed && !refused.iter().any(|range| range.contains(number))
    }
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandList;
    use mugen_states::{StateFileCursor, StatesBuilder};
    use mugen_text::TextFile;

    use super::*;
    use crate::MoveCatalogInput;

    const COMMANDS: &str = "[Command]\nname = \"x\"\ncommand = x\ntime = 1\n";
    /// The punch whose ways the tests read.
    const PUNCH: i32 = 200;
    /// A state the opponent may be seen in, and one it may not.
    const STANDING: i32 = 0;
    const FALLEN: i32 = 5100;

    const WITHHELD: WayVerdict = WayVerdict::Unresolved {
        unread: Unread::WhoPlays,
    };

    /// The catalog of a character whose -1 enters the punch under `asked`, an expression.
    fn catalog_asking(asked: &str) -> MoveCatalog {
        let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        let mut builder = StatesBuilder::new(&commands);
        let text = format!(
            "[Statedef -1]\n[State -1, punch]\ntype = ChangeState\nvalue = {PUNCH}\n\
             triggerall = command = \"x\"\ntrigger1 = ctrl && {asked}\n\
             [Statedef {PUNCH}]\ntype = S\n[State {PUNCH}, 1]\ntype = Null\ntrigger1 = 0\n"
        );
        let mut cursor = StateFileCursor::new(TextFile::parse(&text), true);
        while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
        let mut states = builder.finish();
        MoveCatalog::build(&MoveCatalogInput {
            commands,
            analysis: states.take_move_analysis(),
            actions: Vec::new(),
            scale: 1.0,
            game_width: 320,
            body_height: 60,
            body_edges: None,
        })
    }

    /// What the punch's one way comes to in a fight that answers `facts`.
    fn verdict(catalog: &MoveCatalog, facts: FightFacts) -> WayVerdict {
        let [profile] = catalog.moves() else { panic!("one move") };
        let [way] = catalog.ways_of(profile) else {
            panic!("one way")
        };
        catalog.verdict_of(way, &facts)
    }

    /// A fight of the computer at `own` against one enemy at `enemy`, seen in `seen_state`, its
    /// own body faced.
    fn fight(own: u8, enemy: u8, seen_state: Option<i32>) -> FightFacts {
        FightFacts {
            own_level: own,
            enemies: [
                Some(EnemyFacts {
                    level: enemy,
                    seen_state,
                    seen_in_its_place: seen_state,
                }),
                None,
            ],
            tests_held: RoleTestsHeld::NONE,
            counts_held: CountTestsHeld::NONE,
        }
    }

    #[test]
    fn a_way_is_impossible_available_or_unresolved_in_a_fight() {
        let between_people = catalog_asking("!AILevel && !(enemy, AILevel)");
        assert_eq!(verdict(&between_people, fight(8, 0, None)), WayVerdict::Impossible);
        let held_now = WayVerdict::Available { holds_now: true };
        assert_eq!(verdict(&between_people, fight(0, 0, None)), held_now);
        // Asked of two enemies, a person and the computer, `enemy` may read either.
        let mut team = fight(0, 0, None);
        team.enemies[1] = Some(EnemyFacts {
            level: 4,
            seen_state: None,
            seen_in_its_place: None,
        });
        assert_eq!(verdict(&between_people, team), WITHHELD);
        let mixed = catalog_asking("(AILevel || var(3)) && !(enemy, AILevel)");
        assert_eq!(
            verdict(&mixed, fight(0, 0, None)),
            WITHHELD,
            "who plays decides with a variable nothing settles"
        );
        let own_height = catalog_asking("pos y < -20");
        assert_eq!(
            verdict(&own_height, fight(8, 0, None)),
            WayVerdict::Unresolved {
                unread: Unread::OwnPlayers
            },
            "what is unread is its own player's"
        );
        // What the opponent's trigger reads of it the character's own does: tried as a person
        // would, by pressing.
        let unseen = catalog_asking("(enemy, var(5) = 1)");
        let opponents = WayVerdict::Unresolved {
            unread: Unread::OpponentsUnseen,
        };
        assert_eq!(verdict(&unseen, fight(8, 0, None)), opponents);
        assert!(opponents.may_be_pressed() && !opponents.is_withheld());
        assert!(!WITHHELD.may_be_pressed() && WITHHELD.is_withheld());
        assert!(WITHHELD.may_come_out());
        assert!(!WayVerdict::Impossible.may_come_out());
    }

    /// `enemy` and `enemynear` are one player with one enemy, and may be two with two: a test that
    /// compares what they answer of who plays is settled only where they are one.
    #[test]
    fn a_test_that_compares_two_enemies_is_unresolved_where_they_may_be_two() {
        let compared = catalog_asking("(enemy, AILevel) = (enemynear, AILevel)");
        let held_now = WayVerdict::Available { holds_now: true };
        assert_eq!(verdict(&compared, fight(8, 0, None)), held_now, "one enemy is both");
        // The first enemy a person, the other the computer: either may be the nearer, and the
        // fight answers the test false where the computer is.
        let mut team = fight(8, 0, None);
        team.enemies[1] = Some(EnemyFacts {
            level: 4,
            seen_state: None,
            seen_in_its_place: None,
        });
        assert_eq!(verdict(&compared, team), WITHHELD);
        // Two enemies alike answer alike, whichever is the nearer.
        team.enemies[1] = Some(EnemyFacts {
            level: 0,
            seen_state: None,
            seen_in_its_place: None,
        });
        assert_eq!(verdict(&compared, team), held_now);
    }

    /// A shot of its own still out is on the screen: a way that asks for none is no press while it
    /// is.
    #[test]
    fn a_way_that_asks_how_many_of_its_own_are_out_holds_only_while_that_is_seen() {
        let catalog = catalog_asking("numhelper(1100) = 0");
        assert_eq!(catalog.count_tests().len(), 1);
        let out = fight(8, 0, None);
        assert_eq!(
            verdict(&catalog, out),
            WayVerdict::Available { holds_now: false },
            "its helper is out"
        );
        let gone = FightFacts {
            counts_held: CountTestsHeld::NONE.with(0),
            ..out
        };
        assert_eq!(verdict(&catalog, gone), WayVerdict::Available { holds_now: true });
        // Asked of by an id worked out in the fight, it is tried as before.
        let unread = catalog_asking("numhelper(var(3)) = 0");
        assert!(unread.count_tests().is_empty());
        assert_eq!(
            verdict(&unread, out),
            WayVerdict::Unresolved {
                unread: Unread::OwnPlayers
            }
        );
    }

    #[test]
    fn a_way_that_asks_the_opponents_state_holds_only_while_it_is_seen_in_it() {
        let catalog = catalog_asking(&format!("p2stateno = {FALLEN}"));
        let not_now = WayVerdict::Available { holds_now: false };
        assert_eq!(verdict(&catalog, fight(8, 0, None)), not_now, "not seen yet");
        assert_eq!(verdict(&catalog, fight(8, 0, Some(STANDING))), not_now);
        // What is seen is the state as late as the level sees: the fight's `facts` carry no
        // other.
        let now = WayVerdict::Available { holds_now: true };
        assert_eq!(verdict(&catalog, fight(8, 0, Some(FALLEN))), now);
        let refused = catalog_asking(&format!("p2stateno != {FALLEN}"));
        assert_eq!(verdict(&refused, fight(8, 0, Some(FALLEN))), not_now);
        assert_eq!(verdict(&refused, fight(8, 0, Some(STANDING))), now);
    }

    #[test]
    fn a_flag_written_by_who_plays_is_read_as_its_player_holds_it() {
        let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        let mut builder = StatesBuilder::new(&commands);
        let text = format!(
            "[Statedef -2]\n[State -2, once]\ntype = VarSet\ntrigger1 = !(enemy, AILevel)\nv = 10\nvalue = 1\n\
             [Statedef -1]\n[State -1, punch]\ntype = ChangeState\nvalue = {PUNCH}\n\
             triggerall = command = \"x\"\ntrigger1 = ctrl && var(10)\n\
             [Statedef {PUNCH}]\ntype = S\n"
        );
        let mut cursor = StateFileCursor::new(TextFile::parse(&text), true);
        while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
        let mut states = builder.finish();
        let catalog = MoveCatalog::build(&MoveCatalogInput {
            commands,
            analysis: states.take_move_analysis(),
            actions: Vec::new(),
            scale: 1.0,
            game_width: 320,
            body_height: 60,
            body_edges: None,
        });
        assert_eq!(catalog.role_tests(), [VariableTest::set(10)]);
        let clear = fight(8, 4, None);
        assert_eq!(verdict(&catalog, clear), WayVerdict::Available { holds_now: false });
        let set = FightFacts {
            tests_held: RoleTestsHeld::NONE.with(0),
            ..clear
        };
        assert_eq!(
            verdict(&catalog, set),
            WayVerdict::Available { holds_now: true },
            "set before"
        );
    }
}
