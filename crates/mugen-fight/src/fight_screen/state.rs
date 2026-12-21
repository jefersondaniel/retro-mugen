//! [`FightScreenState`]: what changes on the fight screen.

use super::{
    ComboHits, ComboState, FaceState, FightScreenDefinition, FightScreenLayout, FightScreenTimeState, LifeBarState,
    NameState, PowerBarState, TeammatesState, WinIconsState,
};
use crate::fight_sound::AFTER_EVERY_REQUEST;
use crate::team::leader_slot;
use crate::{FightCharacters, FightSound, FightSoundFile, MatchScore, Player, MOST_ROOT_PLAYERS, SIDE_COUNT};

/// How loud a level's sound plays.
const LEVEL_SOUND_VOLUME: f32 = 1.0;
/// A level's sound plays at the speed it was recorded at.
const UNCHANGED_FREQUENCY: f32 = 1.0;
/// Where a level's sound is heard from: the middle of the screen.
const SCREEN_MIDDLE: i32 = 0;
/// The number of the first player, `p1`, whose parts are the first of a layout's.
const FIRST_PLAYER_NUMBER: usize = 1;

/// What the fight shows the fight screen on a tick, besides what its state follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FightScreenShown {
    /// Whether the fight screen is drawn: not while state code asserts `NoBarDisplay`. Follows
    /// Ikemen-GO: its elements move on all the same, and only a level of power reached plays
    /// no sound while it isn't.
    pub(crate) drawn: bool,
    /// How many places each side's row of teammates has. A row without places draws nothing,
    /// so its animations aren't moved.
    pub(crate) teammate_places: [usize; SIDE_COUNT],
    /// Whether the round's end has stopped taking damage: a decided round past its
    /// `over.hittime`.
    pub(crate) round_ended: bool,
}

/// What changes on the fight screen. Every value is plain, so copying it is all a
/// rollback needs. Life bars, faces and names are each root player's, by slot, past the root
/// players nothing; a side's power bar shows its leader's power, which the side shares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FightScreenState {
    pub life_bars: [LifeBarState; MOST_ROOT_PLAYERS],
    pub power_bars: [PowerBarState; SIDE_COUNT],
    pub faces: [FaceState; MOST_ROOT_PLAYERS],
    pub names: [NameState; MOST_ROOT_PLAYERS],
    /// Each side's row of teammates, which only a side in turns shows.
    pub teammates: [TeammatesState; SIDE_COUNT],
    pub combos: [ComboState; SIDE_COUNT],
    pub win_icons: [WinIconsState; SIDE_COUNT],
    pub time: FightScreenTimeState,
}

impl FightScreenState {
    /// The fight screen of a round that starts with `roots`, the root players in slot order.
    pub fn new(roots: &[Player]) -> Self {
        let leader = |side: usize| &roots[leader_slot(roots, side)];
        Self {
            life_bars: std::array::from_fn(|slot| roots.get(slot).map(LifeBarState::new).unwrap_or_default()),
            power_bars: std::array::from_fn(|side| PowerBarState::new(leader(side))),
            faces: Default::default(),
            names: Default::default(),
            teammates: Default::default(),
            combos: Default::default(),
            win_icons: Default::default(),
            time: FightScreenTimeState::default(),
        }
    }

    /// Moves the animations on, each side's as its layout in `layouts` draws them, a portrait's
    /// from its player's character among `characters`, and the bars toward what `roots` have,
    /// asking on `tick` for the sound of a level of power reached. `combo_hits` are the hits this
    /// tick landed. `values_move` is whether the tick runs: false on one that knockout slow
    /// motion holds back.
    ///
    /// Follows Ikemen-GO: the fight screen steps on every tick that runs, whether or not it is
    /// drawn, so while knockout slow motion holds ticks back its bars, counters and animations
    /// move as slowly as the fight. A held tick only gives the combos the hits it carries.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        definition: &FightScreenDefinition,
        layouts: [FightScreenLayout; SIDE_COUNT],
        characters: &FightCharacters,
        roots: &[Player],
        score: &MatchScore,
        shown: FightScreenShown,
        tick: u32,
        values_move: bool,
        combo_hits: [ComboHits; SIDE_COUNT],
        sounds: &mut Vec<FightSound>,
    ) {
        let animations = &definition.animations;
        for (slot, root) in roots.iter().enumerate().take(MOST_ROOT_PLAYERS) {
            // A root player's parts are its `pN` in its side's layout.
            let Some(part) = root
                .player_number
                .checked_sub(FIRST_PLAYER_NUMBER)
                .filter(|part| *part < MOST_ROOT_PLAYERS)
            else {
                continue;
            };
            let parts = definition.layout(layouts[root.side]);
            self.life_bars[slot].step(&parts.life_bars[part], animations, root, values_move, shown.round_ended);
            if values_move {
                self.faces[slot].step(&parts.faces[part], animations, characters, root.character);
                self.names[slot].step(&parts.names[part], animations);
            }
        }
        for (side, &hits) in combo_hits.iter().enumerate() {
            let leader = leader_slot(roots, side);
            let reached = self.power_bars[side].step(
                &definition.power_bars[side],
                animations,
                &roots[leader],
                values_move,
                shown.drawn,
            );
            let sound = reached.and_then(|level| definition.power_level_sounds.get(level).copied().flatten());
            if let Some(sound) = sound {
                sounds.push(FightSound {
                    tick,
                    file: FightSoundFile::FightScreen,
                    sound,
                    channel: None,
                    low_priority: false,
                    volume: LEVEL_SOUND_VOLUME,
                    frequency_multiplier: UNCHANGED_FREQUENCY,
                    looping: false,
                    screen_x: SCREEN_MIDDLE,
                    source: crate::SoundSource::Screen,
                    order: AFTER_EVERY_REQUEST,
                });
            }
            let combo = &definition.combos[side];
            let combo_state = &mut self.combos[side];
            if !values_move {
                combo_state.step_without_motion(combo, hits, definition.local_width);
                continue;
            }
            combo_state.step(combo, hits, definition.local_width);
            combo_state.step_pictures(combo, animations);
            if shown.teammate_places[side] > 0 {
                self.teammates[side].step(&definition.teammates[side], animations);
            }
            self.win_icons[side].step(&definition.win_icons[side], score, side, animations);
        }
        if values_move {
            self.time.step(&definition.time, animations);
        }
    }
}

impl crate::StateDigest for FightScreenState {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let Self {
            life_bars,
            power_bars,
            faces,
            names,
            teammates,
            combos,
            win_icons,
            time,
        } = self;
        life_bars.digest_into(hasher);
        power_bars.digest_into(hasher);
        faces.digest_into(hasher);
        names.digest_into(hasher);
        teammates.digest_into(hasher);
        combos.digest_into(hasher);
        win_icons.digest_into(hasher);
        time.digest_into(hasher);
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_characters::{CharacterData, CharacterSize};
    use mugen_elements::ElementState;
    use mugen_expressions::cell;
    use mugen_geometry::Size;
    use mugen_text::TextFile;

    use super::*;
    use crate::{PowerBar, Teams, WinIcon, WonRound};

    /// Wins needed by each side of a match of one member a side.
    const WINS_NEEDED: i32 = 2;

    /// A fight screen drawn, without teammates.
    const SHOWN: FightScreenShown = FightScreenShown {
        drawn: true,
        teammate_places: [0; SIDE_COUNT],
        round_ended: false,
    };

    /// A match of one member a side, P1 having won `rounds`.
    fn score(rounds: &[WonRound]) -> MatchScore {
        let mut score = MatchScore::new(&Teams::versus(), [WINS_NEEDED; SIDE_COUNT]);
        for won in rounds {
            score.won_rounds[0].push(*won);
        }
        score
    }

    /// P1 and P3 against P2 and P4, in slot order, each with 1000 life.
    fn simul_roots() -> [Player; MOST_ROOT_PLAYERS] {
        [(0, 1), (0, 3), (1, 2), (1, 4)].map(|(side, player_number)| {
            let mut player = Player::with_life(1000);
            player.side = side;
            player.player_number = player_number;
            player
        })
    }

    #[test]
    fn each_of_four_root_players_has_its_own_life_bar() {
        let definition = FightScreenDefinition::from_text("fight.def", &TextFile::default());
        let mut roots = simul_roots();
        let mut state = FightScreenState::new(&roots);
        roots[1].cells[cell::LIFE] = 600;
        roots[3].cells[cell::LIFE] = 300;
        let mut sounds = Vec::new();
        for tick in 0..100 {
            state.step(
                &definition,
                [FightScreenLayout::Simul; SIDE_COUNT],
                &FightCharacters::new([]),
                &roots,
                &score(&[]),
                SHOWN,
                tick,
                true,
                [ComboHits::default(); SIDE_COUNT],
                &mut sounds,
            );
        }
        let shown = state.life_bars.map(|bar| bar.shown_life);
        assert_eq!(shown, [1000, 600, 1000, 300]);
    }

    #[test]
    fn slots_past_the_root_players_show_no_one() {
        let [first, _, second, _] = simul_roots();
        let state = FightScreenState::new(&[first, second]);
        assert_eq!(state.life_bars[2], LifeBarState::default());
    }

    /// An action of two frames, for the elements to play.
    const ACTIONS: &str = "[Begin Action 10]\n1,0, 0,0, 2\n1,1, 0,0, 2\n";

    /// A fight screen drawn or not, without teammates.
    fn shown(drawn: bool) -> FightScreenShown {
        FightScreenShown { drawn, ..SHOWN }
    }

    /// No hits.
    const NO_HITS: [ComboHits; SIDE_COUNT] = [ComboHits {
        added: 0,
        goes_on: false,
        damaged: false,
    }; SIDE_COUNT];

    /// A fight screen of P1 against P2, of a `fight.def` of `text`, as each tick leaves it.
    struct Screen {
        definition: FightScreenDefinition,
        roots: [Player; SIDE_COUNT],
        state: FightScreenState,
        sounds: Vec<FightSound>,
    }

    impl Screen {
        fn new(text: &str) -> Self {
            let [first, _, second, _] = simul_roots();
            let roots = [first, second];
            Self {
                definition: FightScreenDefinition::from_text("fight.def", &TextFile::parse(text)),
                state: FightScreenState::new(&roots),
                roots,
                sounds: Vec::new(),
            }
        }

        /// A tick, which runs or that knockout slow motion holds back as `runs` says, of a match
        /// scored `score`, the fight's characters `characters`.
        fn tick_with(
            &mut self,
            characters: &FightCharacters,
            score: &MatchScore,
            shown: FightScreenShown,
            runs: bool,
            hits: [ComboHits; SIDE_COUNT],
        ) {
            self.state.step(
                &self.definition,
                [FightScreenLayout::Single; SIDE_COUNT],
                characters,
                &self.roots,
                score,
                shown,
                0,
                runs,
                hits,
                &mut self.sounds,
            );
        }

        fn tick(&mut self, shown: FightScreenShown, runs: bool, hits: [ComboHits; SIDE_COUNT]) {
            self.tick_with(&FightCharacters::new([]), &score(&[]), shown, runs, hits);
        }
    }

    /// `element`'s picture after `ticks` ticks of an element shown every tick.
    fn stepped(element: &mugen_elements::ElementDefinition, animations: &AnimationFile, ticks: usize) -> ElementState {
        let mut state = ElementState::new();
        for _ in 0..ticks {
            element.step_animation(animations, &mut state);
        }
        state
    }

    #[test]
    fn every_element_moves_on_each_tick_that_runs_whether_or_not_the_screen_is_drawn() {
        let text = format!(
            "[Lifebar]\np1.front.anim = 10\n[Name]\np1.bg.anim = 10\n[Time]\ncounter.anim = 10\n\
             [WinIcon]\np1.bg0.anim = 10\np1.counter.anim = 10\n{ACTIONS}"
        );
        let mut hidden = Screen::new(&text);
        let mut drawn = Screen::new(&text);
        for _ in 0..3 {
            hidden.tick(shown(false), true, NO_HITS);
            drawn.tick(shown(true), true, NO_HITS);
        }
        assert_eq!(hidden.state, drawn.state, "NoBarDisplay holds back nothing");
        let definition = &hidden.definition;
        let animations = &definition.animations;
        let state = &hidden.state;
        assert_eq!(
            *state.life_bars[0].front_animation(),
            stepped(&definition.single.life_bars[0].bar.front, animations, 3)
        );
        assert_eq!(
            state.names[0].background,
            stepped(&definition.single.names[0].background, animations, 3)
        );
        assert_eq!(state.time.counter, stepped(&definition.time.counter, animations, 3));
        let icons = &definition.win_icons[0];
        assert_eq!(
            [state.win_icons[0].background, state.win_icons[0].counter],
            [
                stepped(&icons.background, animations, 3),
                stepped(&icons.counter, animations, 3)
            ],
            "with no win yet"
        );
    }

    #[test]
    fn a_held_tick_moves_nothing_but_the_combos_take_its_hits() {
        let mut screen = Screen::new(&format!(
            "[Lifebar]\np1.front.anim = 10\n[Name]\np1.bg.anim = 10\n{ACTIONS}"
        ));
        screen.tick(SHOWN, true, NO_HITS);
        screen.roots[0].cells[cell::LIFE] = 500;
        let before = screen.state;
        let mut hits = NO_HITS;
        hits[0].added = 1;
        screen.tick(SHOWN, false, hits);
        let FightScreenState { combos, .. } = screen.state;
        assert_eq!(FightScreenState { combos, ..before }, screen.state);
        assert_eq!(combos[0].hits, 1);
        screen.tick(SHOWN, true, NO_HITS);
        assert!(
            screen.state.life_bars[0].shown_life < 1000,
            "a tick that runs moves the bar"
        );
    }

    #[test]
    fn a_portrait_action_plays_from_its_players_character_and_starts_again_each_round() {
        let actions = "[Begin Action 0]\n0,0, 0,0, -1\n[Begin Action 20]\n9000,0, 0,0, 2\n9000,1, 0,0, 2\n";
        let character = CharacterData::standing(
            Size::new(320, 240),
            CharacterSize::default(),
            AnimationFile::from_text(&TextFile::parse(actions)),
            320,
        )
        .unwrap();
        let mut screen = Screen::new("[Face]\np1.face.anim = 20\np2.face.spr = 9000,0\n");
        let characters = FightCharacters::new([&character]);
        for _ in 0..3 {
            screen.tick_with(&characters, &score(&[]), SHOWN, true, NO_HITS);
        }
        let portrait = &screen.definition.single.faces[0].portrait;
        assert_eq!(
            screen.state.faces[0].portrait,
            stepped(portrait, &character.animations, 3)
        );
        assert_eq!(
            screen.state.faces[1].portrait,
            ElementState::new(),
            "a sprite has no animation"
        );
        assert_eq!(
            FightScreenState::new(&screen.roots).faces[0].portrait,
            ElementState::new(),
            "a new round"
        );
        let mut alone = Screen::new("[Face]\np1.face.anim = 20\n");
        alone.tick(SHOWN, true, NO_HITS);
        assert_eq!(
            alone.state.faces[0].portrait,
            ElementState::new(),
            "a character the fight doesn't hold plays nothing"
        );
    }

    #[test]
    fn the_win_icons_play_from_the_rounds_start_and_a_round_won_starts_its_kind_again() {
        let mut screen = Screen::new(&format!(
            "[WinIcon]\np1.n.anim = 10\np1.s.anim = 10\np1.perfect.anim = 10\np1.counter.anim = 10\n{ACTIONS}"
        ));
        let characters = FightCharacters::new([]);
        for _ in 0..3 {
            screen.tick_with(&characters, &score(&[]), SHOWN, true, NO_HITS);
        }
        let won = score(&[WonRound {
            icon: WinIcon::Normal,
            perfect: true,
        }]);
        screen.tick_with(&characters, &won, SHOWN, true, NO_HITS);
        let icons = &screen.definition.win_icons[0];
        let animations = &screen.definition.animations;
        let state = screen.state.win_icons[0];
        assert_eq!(state.written_wins, 1);
        assert_eq!(
            state.icons[WinIcon::Normal.index()],
            stepped(icons.icon(WinIcon::Normal), animations, 1)
        );
        assert_eq!(state.perfect, stepped(&icons.perfect, animations, 1));
        assert_eq!(
            [state.icons[WinIcon::Special.index()], state.counter],
            [
                stepped(icons.icon(WinIcon::Special), animations, 4),
                stepped(&icons.counter, animations, 4)
            ],
            "the others go on"
        );
        let started_again = stepped(&icons.counter, animations, 1);
        screen.tick_with(&characters, &score(&[]), SHOWN, true, NO_HITS);
        assert_eq!(
            screen.state.win_icons[0].counter, started_again,
            "a new match starts them all again"
        );
    }

    #[test]
    fn a_level_of_power_reached_sounds_while_the_bars_show() {
        for drawn in [true, false] {
            let mut screen = Screen::new("[Powerbar]\nlevel1.snd = 5,1\n");
            screen.roots[0].cells[cell::POWER] = 1000;
            screen.tick(shown(drawn), true, NO_HITS);
            let sounds: Vec<(mugen_sounds::SoundId, FightSoundFile, u16)> = screen
                .sounds
                .iter()
                .map(|sound| (sound.sound, sound.file, sound.order))
                .collect();
            let expected = if drawn {
                vec![(
                    mugen_sounds::SoundId::new(5, 1),
                    FightSoundFile::FightScreen,
                    AFTER_EVERY_REQUEST,
                )]
            } else {
                Vec::new()
            };
            assert_eq!(sounds, expected, "drawn: {drawn}");
        }
    }

    #[test]
    fn a_power_counter_writes_the_level_of_the_power_now_whatever_its_displaytime() {
        let text = TextFile::parse("[Powerbar]\np1.counter.font = 1,0,0\np1.counter.displaytime = -1\n");
        let definition = FightScreenDefinition::from_text("fight.def", &text);
        let [first, _, second, _] = simul_roots();
        let mut roots = [first, second];
        let mut state = FightScreenState::new(&roots);
        let step = |roots: &[Player], state: &mut FightScreenState| {
            state.step(
                &definition,
                [FightScreenLayout::Single; SIDE_COUNT],
                &FightCharacters::new([]),
                roots,
                &score(&[]),
                SHOWN,
                0,
                true,
                [ComboHits::default(); SIDE_COUNT],
                &mut Vec::new(),
            );
        };
        step(&roots, &mut state);
        roots[0].cells[cell::POWER] = 3000;
        for _ in 0..100 {
            step(&roots, &mut state);
        }
        assert_eq!(PowerBar::level(&state.power_bars[0]), 3, "the power's level now");
        assert_eq!(state.power_bars[0].shown_power, 3000, "the bar shows the power at once");
    }

    #[test]
    fn a_combos_pictures_play_while_it_shows() {
        let mut screen = Screen::new(&format!(
            "[Combo]\nteam1.pos = 30,80\nteam1.start.x = -40\nteam1.counter.anim = 10\n{ACTIONS}"
        ));
        let mut hits = NO_HITS;
        hits[0] = ComboHits {
            added: 2,
            goes_on: true,
            damaged: false,
        };
        screen.tick(SHOWN, true, hits);
        screen.tick(
            SHOWN,
            true,
            [ComboHits {
                added: 0,
                goes_on: true,
                damaged: false,
            }; SIDE_COUNT],
        );
        let combo = &screen.definition.combos[0];
        let mut expected = ElementState::new();
        for _ in 0..2 {
            combo.counter.step(&screen.definition.animations, &mut expected, true);
        }
        assert_eq!(screen.state.combos[0].counter_picture, expected);
        assert_eq!(screen.state.combos[0].shown_hits, 2);
    }

    #[test]
    fn a_counter_moves_on_the_ticks_that_run_and_waits_on_the_held_ones() {
        let mut screen = Screen::new("[Combo]\nteam1.pos = 30,80\nteam1.start.x = -35\n");
        let going_on = |added| {
            let mut hits = NO_HITS;
            hits[0] = ComboHits {
                added,
                goes_on: true,
                damaged: false,
            };
            hits
        };
        let mut places = Vec::new();
        for (runs, added) in [(true, 2), (false, 0), (false, 0), (true, 0), (false, 0), (true, 0)] {
            screen.tick(SHOWN, runs, going_on(added));
            places.push(screen.state.combos[0].x());
        }
        assert_eq!(places, [-40.0, -40.0, -40.0, -31.25, -31.25, -23.594]);
    }
}
