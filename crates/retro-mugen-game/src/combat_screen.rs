//! [`CombatScreenState`]: a fight, and what shows it without being part of it.

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_animations::AnimationFile;
use mugen_elements::ElementAnimations;
use mugen_fight::{
    FightData, FightRules, FightState, StageScene, StageSceneKind, TrainingMenu, TrainingMenuMove, PERSON_COUNT,
};
use mugen_input::{ButtonSet, TickInput};
use mugen_random::Random;
use mugen_screens::{
    anyone_pressed, ContinueScreenDefinition, ContinueScreenEvent, ContinueScreenState, Fade, GameParameters,
    ScreenFade, SurvivalResultsDefinition, SurvivalResultsState, WinScreenDefinition, WinScreenState, DEMO_FADE_TIME,
    UNFADED_LEVEL,
};
use mugen_sprites::Color;

use crate::fight_requests::{CarriedOutRequests, FightRequests};
use crate::fight_tick::FightTick;
use crate::online::OnlineCombat;

/// How long the fade-out lasts that Esc, or East on the pad that paused, starts, as does Esc in a
/// demo: none, so the fight is left on the next tick. That Esc leaves a fight is M.U.G.E.N 1.1's
/// rule, whose readme says "Esc Quit". That no fade comes before is our own rule, which Ikemen-GO
/// has for its demos.
const CANCEL_FADE_TIME: u32 = 0;

/// The device of the person at this machine: the first. Online, it plays the local seat,
/// whichever side that is.
const LOCAL_PERSON_DEVICE: usize = 0;

/// Something the combat screen asks of the game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CombatScreenEvent {
    /// Esc's fade-out has ended.
    Cancelled,
    /// A side has won the match, and the round's fade-out has ended. The fight is left at once
    /// then.
    MatchOver,
    /// What the continue screen asks for: a sound, or its answer once its fade-out has ended.
    Continue(ContinueScreenEvent),
    /// The win screen has faded out.
    WinScreenOver,
    /// Survival's results have faded out.
    SurvivalResultsOver,
    /// A demo fight has faded out: after its time when `completed`, else because someone
    /// pressed something.
    DemoOver { completed: bool },
}

/// What makes a fight a demo, while the title waits. Follows Ikemen-GO: it counts every tick the
/// fight runs from its start, its rounds' intros and ends included, and starts fading out once it
/// has counted `fight.endtime`, so its fade-out comes after its time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DemoFight {
    /// `fight.endtime`: the ticks it runs before it starts fading out.
    pub end_time: u32,
    pub shows_bars: bool,
    /// The ticks the fight has run so far.
    pub fought: u32,
    /// Someone pressed something, which ends it early.
    pub cut: bool,
}

/// A screen played on the stage once the match is over.
#[derive(Clone, PartialEq, Debug)]
pub enum CombatScene {
    /// The player on `side` answers. `elements` plays the animations of the question, Yes, Yes
    /// chosen, No and No chosen.
    Continue {
        side: usize,
        state: ContinueScreenState,
        elements: ElementAnimations<5>,
    },
    /// `elements` plays the animation of `wintext`.
    WinScreen {
        state: WinScreenState,
        elements: ElementAnimations<1>,
    },
    /// Survival's results, after `rounds_won` rounds; `elements` plays the animation of
    /// `winstext`.
    SurvivalResults {
        state: SurvivalResultsState,
        rounds_won: i32,
        elements: ElementAnimations<1>,
    },
}

impl CombatScene {
    /// How dark the screen is under its own fades.
    fn fade(&self) -> ScreenFade {
        match self {
            Self::Continue { state, .. } => state.fade(),
            Self::WinScreen { state, .. } => state.fade(),
            Self::SurvivalResults { state, .. } => state.fade(),
        }
    }

    /// Moves its elements' animations on by a tick, starting those it shows now.
    fn step_elements(&mut self, definitions: SceneDefinitions) {
        match self {
            Self::Continue { state, elements, .. } => elements.step(
                definitions.continue_screen.elements(),
                state.choice.shown_elements(),
                definitions.fight_animations,
            ),
            Self::WinScreen { elements, .. } => {
                elements.step([&definitions.win_screen.text], [true], definitions.motif_animations)
            }
            Self::SurvivalResults { elements, .. } => elements.step(
                [&definitions.survival_results.text],
                [true],
                definitions.motif_animations,
            ),
        }
    }
}

/// How long the continue screen waits after its answer for the fighters' actions: the longest
/// [`ContinueScreenState::answer_wait`] of those the root players on the stage play now.
fn continue_answer_wait(fight: &FightState, data: FightData) -> u32 {
    fight
        .players
        .roots()
        .iter()
        .filter(|player| player.in_use)
        .map(|player| {
            let animations = &data.characters.get(player.animation_owner).animations;
            ContinueScreenState::answer_wait(animations.at(player.animation_index))
        })
        .max()
        .unwrap_or(0)
}

/// What the scenes played on the stage read from the motif.
#[derive(Clone, Copy)]
pub struct SceneDefinitions<'a> {
    pub continue_screen: &'a ContinueScreenDefinition,
    pub win_screen: &'a WinScreenDefinition,
    pub survival_results: &'a SurvivalResultsDefinition,
    /// The motif's actions, which the win screen and survival's results play.
    pub motif_animations: &'a AnimationFile,
    /// The fight screen's actions, which the continue screen plays, as its sprites are the
    /// fight screen's.
    pub fight_animations: &'a AnimationFile,
}

/// The screen a fight runs on. Esc and its fade are this player's own, so they stay out of
/// [`FightState`] and its [`ComputerSeats`], which are what a rollback saves and all peers share. The fades of rounds are
/// the fight's. So is pausing: a paused fight runs no tick, which the game's state, saved with
/// the rest, says.
#[derive(Clone, PartialEq, Debug)]
pub struct CombatScreenState {
    /// What was chosen. It doesn't change during a fight, so it isn't saved with it.
    pub parameters: GameParameters,
    pub fight: FightState,
    /// The computer players of the fight, which hold the buttons of the root players no person
    /// plays.
    pub computers: ComputerSeats,
    /// Whether Pause has stopped the fight.
    pub paused: bool,
    /// Whose pad paused it with its Start, by player: while it stays paused, East on that pad
    /// leaves the fight, and on no other. Nobody's when the keyboard's Pause, the
    /// host's menu button or a pad no player holds paused it, and while it isn't paused.
    pub paused_by_pad_of: [bool; 2],
    /// `[Input] AnyKeyUnpauses`: whether any button unpauses, as well as Pause.
    any_key_unpauses: bool,
    /// The slot of the player whose clipboard the debug display shows, when it shows. Ctrl+D
    /// shows it and moves it on. It is this player's own, so it isn't saved with
    /// the fight.
    pub debug_display: Option<usize>,
    /// `mugen.cfg` allows the debug display.
    allows_debug_display: bool,
    /// In training, the menu shown in place of the word PAUSE.
    pub training_menu: Option<TrainingMenu>,
    /// What plays on the stage once the match is over, if anything.
    pub scene: Option<CombatScene>,
    /// What makes it a demo, when it is one.
    pub demo: Option<DemoFight>,
    pub fade: Fade,
    shown_fade: Fade,
    carried_out: CarriedOutRequests,
    /// When the fight is played online, what runs it under the rollback session: the other
    /// seat's buttons come from the other peer, and pause is off.
    pub online: Option<Box<OnlineCombat>>,
}

impl CombatScreenState {
    /// Starts a fight, which holds `random` until it ends, with `mugen.cfg`'s round time and
    /// rules.
    pub fn new(
        data: FightData,
        parameters: GameParameters,
        random: Random,
        round_time: i32,
        rules: FightRules,
    ) -> Self {
        let fight = FightState::new(data, random, round_time).with_rules(data, rules);
        let computers = ComputerSeats::for_state(&fight, &data, Policy::Adaptive);
        Self {
            parameters,
            fight,
            computers,
            paused: false,
            paused_by_pad_of: [false; 2],
            any_key_unpauses: false,
            debug_display: None,
            allows_debug_display: false,
            training_menu: rules.training.map(|_| TrainingMenu::default()),
            scene: None,
            demo: None,
            fade: Fade::None,
            shown_fade: Fade::None,
            carried_out: CarriedOutRequests::default(),
            online: None,
        }
    }

    /// The same fight, played online under `online`'s session.
    pub fn played_online(mut self, online: OnlineCombat) -> Self {
        self.online = Some(Box::new(online));
        self
    }

    /// Makes it a demo fight, ending at `end_time`.
    pub fn as_demo(mut self, end_time: u32, shows_bars: bool) -> Self {
        self.demo = Some(DemoFight {
            end_time,
            shows_bars,
            fought: 0,
            cut: false,
        });
        self
    }

    /// The same fight, unpaused by any button as well as Pause when `any_key_unpauses`, as
    /// `[Input] AnyKeyUnpauses` says.
    pub fn with_any_key_unpausing(mut self, any_key_unpauses: bool) -> Self {
        self.any_key_unpauses = any_key_unpauses;
        self
    }

    /// The same fight, where Ctrl+D shows the debug display when `allowed`, as `mugen.cfg`'s
    /// `[Debug]` says.
    pub fn with_debug_display(mut self, allowed: bool) -> Self {
        self.allows_debug_display = allowed;
        self
    }

    /// Whether the bars and the rest of the fight screen show: not in a demo whose motif hides
    /// them.
    pub fn shows_bars(&self) -> bool {
        self.demo.is_none_or(|demo| demo.shows_bars)
    }

    /// Runs one tick of `data`, whose characters' briefs are `briefs`, handing what it asks of
    /// the host to `requests`.
    pub fn tick(
        &mut self,
        data: FightData,
        briefs: &CharacterBriefs,
        input: &TickInput,
        requests: &mut dyn FightRequests,
    ) -> Option<CombatScreenEvent> {
        if let Some(demo) = self.demo {
            return self.tick_demo(data, briefs, input, demo, requests);
        }
        // Esc's fade-out has run: the fight is left before it runs again.
        if self.fade.is_fading_out() && self.fade.is_finished() {
            return Some(CombatScreenEvent::Cancelled);
        }
        if self.allows_debug_display && input.debug.pressed {
            self.debug_display = self.next_debug_display();
        }
        if self.online.is_some() {
            return self.tick_online(data, briefs, input, requests);
        }
        // Leaving unpauses: the fight runs on under its fade-out.
        if self.leaves(input) {
            self.fade = Fade::fade_out(CANCEL_FADE_TIME);
            self.unpause();
        }
        if self.follow_pause(input) {
            self.shown_fade = self.fade;
            return None;
        }
        self.run_fight_tick(data, briefs, input.players.map(|player| player.held), requests);
        self.shown_fade = self.fade;
        self.fade.step();
        self.fight.score.is_over().then_some(CombatScreenEvent::MatchOver)
    }

    /// A tick of an online fight. Pause never applies: the other peer's fight doesn't stop.
    /// Esc doesn't leave by itself either: it is noted, for the game to ask first. The match is
    /// over only once the tick it ended on is confirmed, as a correction can undo a predicted
    /// knockout.
    fn tick_online(
        &mut self,
        data: FightData,
        briefs: &CharacterBriefs,
        input: &TickInput,
        requests: &mut dyn FightRequests,
    ) -> Option<CombatScreenEvent> {
        let leave_pressed = self.leaves(input);
        let online = self.online.as_mut()?;
        online.leave_pressed = leave_pressed;
        online.tick(
            input.players[LOCAL_PERSON_DEVICE].held,
            FightTick {
                fight: &mut self.fight,
                computers: &mut self.computers,
                data,
                briefs,
                carried_out: &mut self.carried_out,
                requests,
            },
        );
        self.shown_fade = self.fade;
        self.fade.step();
        online.fight.match_is_over().map(|_| CombatScreenEvent::MatchOver)
    }

    /// Runs one tick of the fight with the buttons each person holds, through the one path
    /// online play and its replayed ticks take too.
    fn run_fight_tick(
        &mut self,
        data: FightData,
        briefs: &CharacterBriefs,
        held: [ButtonSet; PERSON_COUNT],
        requests: &mut dyn FightRequests,
    ) {
        FightTick {
            fight: &mut self.fight,
            computers: &mut self.computers,
            data,
            briefs,
            carried_out: &mut self.carried_out,
            requests,
        }
        .run(held);
    }

    /// Where Ctrl+D moves the debug display: to the player in use that comes next after the one
    /// it shows, by player number, then by `ID`, so each player's helpers come right after it,
    /// and hidden after the last. From hidden, to the first. Follows Ikemen-GO.
    fn next_debug_display(&self) -> Option<usize> {
        let players = &self.fight.players;
        let order = |slot: usize| {
            let player = &players[slot];
            (player.player_number, player.id(), slot)
        };
        // A helper shown that has gone still says where it was.
        let after = self.debug_display.filter(|slot| *slot < players.len()).map(order);
        players
            .in_use()
            .filter(|slot| after.is_none_or(|after| order(*slot) > after))
            .min_by_key(|slot| order(*slot))
    }

    /// Whether this tick leaves the fight: Esc or the host's back button, or, while it is
    /// paused, East on the pad whose Start paused it, so a player with only a pad can leave
    /// too. Whoever paused is the one who leaves: with two people on a pad each,
    /// the other's East, which is their fighter's button, mustn't end the fight for both.
    /// Unpaused, East is the fighter's button it is bound to.
    fn leaves(&self, input: &TickInput) -> bool {
        let pad_leaves = self.paused
            && self
                .paused_by_pad_of
                .iter()
                .zip(&input.pad_back)
                .any(|(paused, east)| *paused && east.pressed);
        (input.exit.pressed || pad_leaves) && !self.fade.is_fading_out()
    }

    /// Pauses the fight on a tick Pause was pressed on, and keeps whose pad's Start it was.
    fn pause(&mut self, input: &TickInput) {
        self.paused = true;
        self.paused_by_pad_of = input.pad_pause.map(|start| start.pressed);
        // Training's menu opens on its first row, minimized if it was minimized.
        if let Some(menu) = &mut self.training_menu {
            menu.reopen();
        }
    }

    /// Lets the fight go on. Whoever pauses it next is the one who can leave it then.
    fn unpause(&mut self) {
        self.paused = false;
        self.paused_by_pad_of = [false; 2];
    }

    /// A tick on which the fight can't run, as survival's waits for its next member to be read,
    /// and says whether it leaves the fight. Pause still pauses and unpauses it, and East on
    /// the pad that paused it leaves it, as on a tick that runs, so a player with only a pad
    /// can leave a wait that never ends. A fade-out already under way leaves at once,
    /// since it can't go on while the fight doesn't run. Nothing else moves.
    pub fn follow_input_while_waiting(&mut self, input: &TickInput) -> bool {
        if self.fade.is_fading_out() || self.leaves(input) {
            return true;
        }
        if input.pause.pressed {
            if self.paused {
                self.unpause();
            } else {
                self.pause(input);
            }
        }
        false
    }

    /// Pauses or unpauses with this tick's input, and says whether the fight stands still on it.
    ///
    /// Pause pauses, and the tick it is pressed on doesn't run. While paused, Pause unpauses and
    /// that tick runs; so does any button when `[Input] AnyKeyUnpauses` says, unless training's
    /// menu shows, as `mugen.cfg` says of a menu. Scroll Lock runs one tick and it stays paused.
    /// Follows Ikemen-GO, but for the fight's first tick, on which Pause doesn't pause: Ikemen-GO
    /// starts a fight on the frame after the screen before it ended, so a press that ended that
    /// screen can't pause it, and here the first tick runs on that same frame.
    ///
    /// In training, the menu shows in place of the word PAUSE and follows the keys of the person
    /// who chose training: what it sets is how the dummy is played from then on, and a button
    /// that closes it unpauses as Pause does. Minimized, it leaves the word PAUSE.
    fn follow_pause(&mut self, input: &TickInput) -> bool {
        if !self.paused {
            let first_tick = self.fight.tick == 0;
            if input.pause.pressed && !first_tick {
                self.pause(input);
                return true;
            }
            return false;
        }
        if input.pause.pressed {
            self.unpause();
            return false;
        }
        let menu_shows = match self.follow_training_menu(input) {
            Some(TrainingMenuMove::Closed) => {
                self.unpause();
                return false;
            }
            Some(TrainingMenuMove::Toggled) => return true,
            Some(_) => self.training_menu.is_some_and(|menu| menu.shown),
            None => false,
        };
        let any_button = input.players.iter().any(|player| !player.pressed.is_empty());
        if self.any_key_unpauses && !menu_shows && any_button {
            self.unpause();
            return false;
        }
        !input.step.pressed
    }

    /// While a fight of training is paused, its menu follows the trainee's keys, and the dummy
    /// is played as it then says. What the menu did, in training.
    fn follow_training_menu(&mut self, input: &TickInput) -> Option<TrainingMenuMove> {
        let trainee = self.trainee()?;
        let menu = self.training_menu.as_mut()?;
        let mut dummy = self.fight.training_dummy()?;
        let moved = menu.follow_input(&input.players[trainee], input.minimize.pressed, &mut dummy);
        self.fight.set_training_dummy(dummy);
        Some(moved)
    }

    /// In training, the person who chose it: the one whose side the dummy isn't on.
    fn trainee(&self) -> Option<usize> {
        let training = self.fight.training?;
        Some(1 - self.fight.players[training.dummy_slot].side)
    }

    /// A tick of a demo fight.
    fn tick_demo(
        &mut self,
        data: FightData,
        briefs: &CharacterBriefs,
        input: &TickInput,
        demo: DemoFight,
        requests: &mut dyn FightRequests,
    ) -> Option<CombatScreenEvent> {
        // Its fade-out has run, or its match has ended by itself.
        if self.fade.is_fading_out() && self.fade.is_finished() {
            return Some(CombatScreenEvent::DemoOver { completed: !demo.cut });
        }
        if self.fight.score.is_over() {
            return Some(CombatScreenEvent::DemoOver { completed: true });
        }
        let mut demo = demo;
        // Follows Ikemen-GO: Esc ends it at once, any other press with the demo's fade-out, as
        // its time does.
        if !self.fade.is_fading_out() {
            if input.exit.pressed {
                demo.cut = true;
                self.fade = Fade::fade_out(CANCEL_FADE_TIME);
            } else if anyone_pressed(input) {
                demo.cut = true;
                self.fade = Fade::fade_out(DEMO_FADE_TIME);
            } else if demo.fought >= demo.end_time {
                self.fade = Fade::fade_out(DEMO_FADE_TIME);
            }
        }
        self.run_fight_tick(data, briefs, input.players.map(|player| player.held), requests);
        demo.fought = demo.fought.saturating_add(1);
        self.demo = Some(demo);
        self.shown_fade = self.fade;
        self.fade.step();
        None
    }

    /// Starts the continue screen on the stage, for the player on `side`.
    pub fn begin_continue(&mut self, data: FightData, side: usize, definitions: SceneDefinitions) {
        self.fight.begin_stage_scene(
            data,
            StageScene {
                side,
                kind: StageSceneKind::Continue,
            },
        );
        self.scene = Some(CombatScene::Continue {
            side,
            state: ContinueScreenState::new(definitions.continue_screen),
            elements: ElementAnimations::default(),
        });
        self.step_scene_elements(definitions);
    }

    /// Starts the win screen on the stage, for the player on `side`.
    pub fn begin_win_screen(&mut self, data: FightData, side: usize, definitions: SceneDefinitions) {
        self.fight.begin_stage_scene(
            data,
            StageScene {
                side,
                kind: StageSceneKind::WinPose,
            },
        );
        self.scene = Some(CombatScene::WinScreen {
            state: WinScreenState::new(definitions.win_screen),
            elements: ElementAnimations::default(),
        });
        self.step_scene_elements(definitions);
    }

    /// Starts survival's results on the stage, for the people's team on `side`, which won
    /// `rounds_won` rounds: they pose as winners if that is what the motif asks for, else as
    /// losers.
    pub fn begin_survival_results(
        &mut self,
        data: FightData,
        side: usize,
        definitions: SceneDefinitions,
        rounds_won: i32,
    ) {
        let definition = definitions.survival_results;
        self.fight.begin_stage_scene(
            data,
            StageScene {
                side,
                kind: StageSceneKind::SurvivalResults {
                    survived: definition.survived(rounds_won),
                },
            },
        );
        self.scene = Some(CombatScene::SurvivalResults {
            state: SurvivalResultsState::new(definition),
            rounds_won,
            elements: ElementAnimations::default(),
        });
        self.step_scene_elements(definitions);
    }

    /// What the scene's elements do on the tick it starts: they step once, so the scene's first
    /// frame, that tick's, shows each element's first frame with its first tick counted, as any
    /// later frame shows the ticks run until it.
    ///
    /// Our own rule, as on the select screen: Ikemen-GO's post-fight screens are built otherwise.
    fn step_scene_elements(&mut self, definitions: SceneDefinitions) {
        if let Some(scene) = &mut self.scene {
            scene.step_elements(definitions);
        }
    }

    /// Runs one tick of the scene on the stage: its player goes on moving with `input`, a
    /// fight's, and the screen waits for its answer, from `menu_input`, or its time. The
    /// continue screen reads whose pad's East answers it, so its back button is the host's
    /// alone. What the fight's tick asks of the host goes to `requests`.
    pub fn tick_scene(
        &mut self,
        data: FightData,
        briefs: &CharacterBriefs,
        input: &TickInput,
        menu_input: &TickInput,
        definitions: SceneDefinitions,
        requests: &mut dyn FightRequests,
    ) -> Option<CombatScreenEvent> {
        // No scene on the stage pauses: the continue and survival results screens don't, as the
        // 1.1 history says, and nor does the win screen, as Ikemen-GO opens no pause menu
        // until the screens after a match are over.
        self.run_fight_tick(data, briefs, input.players.map(|player| player.held), requests);
        let scene = self.scene.as_mut()?;
        let event = match scene {
            CombatScene::Continue { side, state, .. } => {
                let fight = &self.fight;
                state
                    .tick(&menu_input.with_exit_of(input), *side, || {
                        continue_answer_wait(fight, data)
                    })
                    .map(CombatScreenEvent::Continue)
            }
            CombatScene::WinScreen { state, .. } => state
                .tick(definitions.win_screen, menu_input)
                .then_some(CombatScreenEvent::WinScreenOver),
            CombatScene::SurvivalResults { state, .. } => state
                .tick(definitions.survival_results, menu_input)
                .then_some(CombatScreenEvent::SurvivalResultsOver),
        };
        step_elements_in_tick(scene, definitions);
        event
    }

    /// How dark the screen is. A scene on the stage shows its own fades. Otherwise it is the
    /// darker of Esc's fade and the round's fade to black: that one covers the frame by the share
    /// of it gone, cut to a whole level, as Ikemen-GO draws its fades. The bars of a skipped
    /// intro aren't a darkness: the fight screen draws them.
    pub fn screen_fade(&self) -> ScreenFade {
        if let Some(scene) = &self.scene {
            return scene.fade();
        }
        let level = f32::from(UNFADED_LEVEL);
        let cover = (level * self.fight.round.darkness()).floor().clamp(0.0, level);
        let round_level = UNFADED_LEVEL - cover as u16;
        ScreenFade {
            level: self.shown_fade.level().min(round_level),
            color: Color::BLACK,
        }
    }
}

/// What a post-fight scene's elements do on each of its ticks: they step once, after the tick's
/// choice, so a continue answer chosen on a tick starts its animation from its first frame on
/// that tick's frame, and the one it replaced goes on out of sight. Our own rule, as
/// [`CombatScreenState::step_scene_elements`] says.
fn step_elements_in_tick(scene: &mut CombatScene, definitions: SceneDefinitions) {
    scene.step_elements(definitions);
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_characters::{CharacterData, CharacterSize};
    use mugen_fight::{
        DummyControl, FightRumble, FightScreenDefinition, FightSound, FightSoundPan, FightSoundStop, GuardMode,
        TrainingRules,
    };
    use mugen_geometry::Size;
    use mugen_input::{FrameInput, PlayerButton};
    use mugen_screens::{
        CharacterReference, PlayedBy, SelectedCharacter, SelectedMember, SelectedTeam, StageReference, UNFADED_LEVEL,
    };
    use mugen_sprites::SpriteId;
    use mugen_stages::StageDefinition;
    use mugen_text::TextFile;

    use super::*;
    use crate::fight_requests::CarriedOut;
    use crate::{GameEvent, SoundRequest, TickRate};

    /// Where the requests of ticks go that a test doesn't listen to.
    struct Unheard;

    impl FightRequests for Unheard {
        fn stop_every_sound(&mut self) {}

        fn stop_sound(&mut self, _: &FightSoundStop) {}

        fn sound(&mut self, _: SoundRequest) {}

        fn rumble(&mut self, _: &FightRumble) {}
    }

    fn parameters() -> GameParameters {
        let team = |side: usize| {
            SelectedTeam::single(SelectedMember {
                character: SelectedCharacter {
                    reference: CharacterReference(0),
                    palette: 0,
                },
                played_by: PlayedBy::Person { input: side },
            })
        };
        GameParameters {
            teams: [team(0), team(1)],
            selected_stage: StageReference(0),
            home_side: 0,
            match_number: None,
            music_from: None,
        }
    }

    #[test]
    fn a_rumble_a_tick_asks_for_again_is_carried_out_once() {
        let rumble = FightRumble {
            tick: 5,
            pad: 0,
            strong: 1.0,
            weak: 0.0,
            time: 10,
        };
        let mut carried = CarriedOut::default();
        let mut carried_out = 0;
        carried.carry_out_new(&[rumble], 5, |_| carried_out += 1);
        // A rollback runs the tick again, which asks again.
        carried.carry_out_new(&[rumble], 5, |_| carried_out += 1);
        assert_eq!(carried_out, 1);
        let next = FightRumble { tick: 6, ..rumble };
        carried.carry_out_new(&[next], 6, |_| carried_out += 1);
        assert_eq!(carried_out, 2);
        let duration = |rate| {
            let event = GameEvent::rumble(&FightRumble { time: 60, ..rumble }, rate);
            let GameEvent::Rumble(pad) = event else {
                panic!("a rumble: {event:?}");
            };
            pad.duration
        };
        assert_eq!(duration(TickRate::NORMAL), crate::TICK * 60, "a second");
        assert_eq!(
            duration(TickRate::new(120)),
            crate::TICK * 30,
            "60 ticks of a fight twice as fast: half a second"
        );
    }

    /// A fight of two standing characters on an empty stage.
    struct Definitions {
        stage: StageDefinition,
        fight_screen: FightScreenDefinition,
        character: CharacterData,
    }

    impl Definitions {
        fn new() -> Self {
            Self {
                stage: StageDefinition::from_text("a.def", &TextFile::default(), mugen_text::NO_LANGUAGE),
                fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
                character: CharacterData::standing(
                    Size::new(320, 240),
                    CharacterSize::default(),
                    AnimationFile::from_text(&TextFile::parse("[Begin Action 0]\n0,0, 0,0, 1\n")),
                    320,
                )
                .unwrap(),
            }
        }

        fn data(&self) -> FightData<'_> {
            FightData::versus(
                &self.stage,
                &self.fight_screen,
                [&self.character, &self.character],
                Size::new(320, 240),
            )
        }
    }

    fn pause() -> TickInput {
        TickInput::default().next_frame(FrameInput {
            pause_held: true,
            ..FrameInput::default()
        })
    }

    /// M's press, which minimizes training's menu.
    fn minimize() -> TickInput {
        TickInput::default().next_frame(FrameInput {
            minimize_held: true,
            ..FrameInput::default()
        })
    }

    fn press(button: PlayerButton) -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)], false)
    }

    /// The first person's press of `button`.
    fn press_first(button: PlayerButton) -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY.with(button), ButtonSet::EMPTY], false)
    }

    #[test]
    fn a_pan_between_two_sounds_reaches_the_first_and_is_carried_out_once() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        let tick = state.fight.tick;
        let asking = mugen_fight::PlayerInSlot { slot: 0, id: 0 };
        let sound = |order: u16, low_priority: bool| FightSound {
            tick,
            file: mugen_fight::FightSoundFile::Common,
            sound: mugen_sounds::SoundId::new(1, 0),
            channel: Some(mugen_fight::FightSoundChannel {
                player: asking,
                number: 1,
            }),
            low_priority,
            volume: 1.0,
            frequency_multiplier: 1.0,
            looping: true,
            screen_x: 0,
            source: mugen_fight::SoundSource::Screen,
            order,
        };
        // A plays, the pan moves it right, and B, low priority, gives way to it.
        let (first, second) = (sound(0, false), sound(2, true));
        let pan = FightSoundPan {
            tick,
            player: asking,
            channel: Some(1),
            screen_x: 100,
            source: mugen_fight::SoundSource::Screen,
            order: 1,
        };
        state.fight.sounds = vec![first, second];
        state.fight.sound_pans = vec![pan];
        let mut carried_out = Vec::new();
        for _ in 0..2 {
            // The second time, a rollback ran the tick again, which asked the same.
            state.carried_out.take_new_sounds_and_pans(&state.fight, |request| {
                carried_out.push(match request {
                    SoundRequest::Play(sound) => sound.order,
                    SoundRequest::Pan(pan) => pan.order,
                })
            });
        }
        assert_eq!(carried_out, [0, 1, 2], "A, its pan, then B; each once");

        // Run again after a late input, another player asks for C first, so the rest come one
        // place later: only C is new.
        let other = FightSound {
            channel: None,
            looping: false,
            ..sound(0, false)
        };
        state.fight.sounds = vec![other, sound(1, false), sound(3, true)];
        state.fight.sound_pans = vec![FightSoundPan { order: 2, ..pan }];
        let mut heard = Vec::new();
        state.carried_out.take_new_sounds_and_pans(&state.fight, |request| {
            heard.push(match request {
                SoundRequest::Play(sound) => (sound.looping, sound.order),
                SoundRequest::Pan(pan) => (true, pan.order),
            })
        });
        assert_eq!(heard, [(false, 0)], "where a request comes isn't what tells it apart");

        // Two pans alike in a tick are two.
        state.fight.tick += 1;
        let next = state.fight.tick;
        state.fight.sounds = Vec::new();
        let again = FightSoundPan { tick: next, ..pan };
        state.fight.sound_pans = vec![FightSoundPan { order: 0, ..again }, FightSoundPan { order: 1, ..again }];
        let mut pans = 0;
        state.carried_out.take_new_sounds_and_pans(&state.fight, |_| pans += 1);
        assert_eq!(pans, 2);
    }

    fn step() -> TickInput {
        TickInput::default().next_frame(FrameInput {
            step_held: true,
            ..FrameInput::default()
        })
    }

    fn debug_key() -> TickInput {
        TickInput::default().next_frame(FrameInput {
            debug_held: true,
            ..FrameInput::default()
        })
    }

    #[test]
    fn scroll_lock_runs_one_tick_of_a_paused_fight_and_it_stays_paused() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        for _ in 0..10 {
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        }
        let unpaused = state.fight.tick;
        assert_eq!(state.tick(data, &briefs, &step(), &mut Unheard), None);
        assert_eq!(state.fight.tick, unpaused + 1, "unpaused, it is just a tick");
        state.tick(data, &briefs, &pause(), &mut Unheard);
        let paused = state.fight.tick;
        for steps in 1..=3 {
            state.tick(data, &briefs, &step(), &mut Unheard);
            assert!(state.paused);
            assert_eq!(state.fight.tick, paused + steps, "one tick for each press");
            // Held, or not pressed again, it runs no more.
            state.tick(
                data,
                &briefs,
                &step().next_frame(FrameInput {
                    step_held: true,
                    ..FrameInput::default()
                }),
                &mut Unheard,
            );
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
            assert_eq!(state.fight.tick, paused + steps);
        }
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(!state.paused);
        assert_eq!(state.fight.tick, paused + 4, "and Pause lets it go on");
    }

    #[test]
    fn a_sound_of_a_stepped_tick_is_heard_once_through_resuming_and_pausing_again() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        for _ in 0..10 {
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        }
        state.tick(data, &briefs, &pause(), &mut Unheard);
        state.tick(data, &briefs, &step(), &mut Unheard);
        // What the stepped tick asked to hear, as a character's PlaySnd would.
        state.fight.sounds = vec![FightSound {
            tick: state.fight.tick,
            file: mugen_fight::FightSoundFile::Common,
            sound: mugen_sounds::SoundId::new(1, 0),
            channel: None,
            low_priority: false,
            volume: 1.0,
            frequency_multiplier: 1.0,
            looping: false,
            screen_x: 0,
            source: mugen_fight::SoundSource::Screen,
            order: 0,
        }];
        let mut heard = 0;
        state.carried_out.take_new_sounds_and_pans(&state.fight, |_| heard += 1);
        for input in [TickInput::default(), pause(), TickInput::default(), pause(), step()] {
            let sounds = state.fight.sounds.clone();
            state.tick(data, &briefs, &input, &mut Unheard);
            // A tick that ran asked for nothing new; one that didn't still holds the step's.
            if state.fight.sounds.is_empty() {
                state.fight.sounds = sounds;
            }
            state.carried_out.take_new_sounds_and_pans(&state.fight, |_| heard += 1);
        }
        assert_eq!(heard, 1, "the step's sound, once");
    }

    #[test]
    fn ctrl_d_moves_the_debug_display_through_the_players_in_use_then_hides_it() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let new = || CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        let mut not_allowed = new();
        not_allowed.tick(data, &briefs, &debug_key(), &mut Unheard);
        assert_eq!(not_allowed.debug_display, None, "as mugen.cfg doesn't allow it");
        let mut state = new().with_debug_display(true);
        state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        let mut shown = Vec::new();
        for _ in 0..3 {
            state.tick(data, &briefs, &debug_key(), &mut Unheard);
            shown.push(state.debug_display);
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        }
        assert_eq!(shown, [Some(0), Some(1), None]);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        state.tick(data, &briefs, &debug_key(), &mut Unheard);
        assert_eq!(state.debug_display, Some(0), "while paused too");
    }

    #[test]
    fn pause_stops_the_fight_until_it_is_pressed_again() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        // The fight's first tick runs on the frame of the press that may have ended the screen
        // before it.
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(!state.paused, "not on the fight's first tick");
        assert_eq!(state.fight.tick, 1);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(state.paused);
        assert_eq!(state.fight.tick, 1, "the tick Pause is pressed on doesn't run");
        for _ in 0..5 {
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        }
        let held = pause().next_frame(FrameInput {
            pause_held: true,
            ..FrameInput::default()
        });
        state.tick(data, &briefs, &held, &mut Unheard);
        assert!(state.paused, "held, it is no new press");
        assert_eq!(state.fight.tick, 1, "and the fight stands still");
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(!state.paused);
        assert_eq!(state.fight.tick, 2, "the tick it is pressed on again runs");
    }

    #[test]
    fn any_button_unpauses_when_the_config_says_and_esc_always() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut any_key = running_fight(data).with_any_key_unpausing(true);
        any_key.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(any_key.paused);
        let tick = any_key.fight.tick;
        any_key.tick(data, &briefs, &press(PlayerButton::A), &mut Unheard);
        assert!(!any_key.paused, "a button unpauses");
        assert_eq!(any_key.fight.tick, tick + 1, "and its tick runs");

        let mut only_pause = running_fight(data);
        only_pause.tick(data, &briefs, &pause(), &mut Unheard);
        let tick = only_pause.fight.tick;
        only_pause.tick(data, &briefs, &press(PlayerButton::A), &mut Unheard);
        assert!(only_pause.paused, "without AnyKeyUnpauses, a button doesn't");
        assert_eq!(only_pause.fight.tick, tick);
        only_pause.tick(data, &briefs, &esc(), &mut Unheard);
        assert!(
            !only_pause.paused && only_pause.fade.is_fading_out(),
            "Esc unpauses and leaves"
        );
        assert_eq!(only_pause.fight.tick, tick + 1, "the fight runs on as it fades out");
        // The fade-out lasts no tick (`CANCEL_FADE_TIME`), so the next tick leaves.
        assert_eq!(
            only_pause.tick(data, &briefs, &TickInput::default(), &mut Unheard),
            Some(CombatScreenEvent::Cancelled)
        );
    }

    /// The Start of `player`'s own pad, as a frame reads it: it pauses, and says whose it is.
    fn pad_start(player: usize) -> TickInput {
        let mut pad_pause_held = [false; 2];
        pad_pause_held[player] = true;
        TickInput::default().next_frame(FrameInput {
            pause_held: true,
            pad_pause_held,
            ..FrameInput::default()
        })
    }

    /// The East of `player`'s own pad, as a frame reads it: B in a fight on the default
    /// layout, the back button of menus, and whose it is.
    fn pad_east(player: usize) -> TickInput {
        let mut held = [ButtonSet::EMPTY; 2];
        held[player] = ButtonSet::EMPTY.with(PlayerButton::B);
        let mut pad_back_held = [false; 2];
        pad_back_held[player] = true;
        TickInput::default().next_frame(FrameInput {
            held,
            menu_back_held: true,
            pad_back_held,
            ..FrameInput::default()
        })
    }

    /// The Start, then the East, of a pad no player holds: a third pad.
    fn nobodys_pad_start() -> TickInput {
        pause()
    }

    fn nobodys_pad_east() -> TickInput {
        TickInput::default().next_frame(FrameInput {
            menu_back_held: true,
            ..FrameInput::default()
        })
    }

    fn esc() -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY], true)
    }

    /// A fight that has run a tick.
    fn running_fight(data: FightData) -> CombatScreenState {
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        state.tick(
            data,
            &CharacterBriefs::of_fight(&data),
            &TickInput::default(),
            &mut Unheard,
        );
        state
    }

    /// A player with only a pad leaves with Start, then East: one person with one
    /// pad, whichever player it drives.
    #[test]
    fn a_pads_east_leaves_a_paused_fight_and_only_a_paused_one() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        for player in [0, 1] {
            let mut state = running_fight(data);
            state.tick(data, &briefs, &pad_east(player), &mut Unheard);
            assert!(!state.fade.is_fading_out(), "unpaused, East is a fighter's button");
            state.tick(data, &briefs, &pad_start(player), &mut Unheard);
            assert!(state.paused);
            let tick = state.fight.tick;
            state.tick(data, &briefs, &pad_east(player), &mut Unheard);
            assert!(
                !state.paused && state.fade.is_fading_out(),
                "paused, it leaves as Esc does"
            );
            assert_eq!(state.fight.tick, tick + 1, "the fight goes on as it fades out");
            let mut ended = None;
            for _ in 0..=CANCEL_FADE_TIME {
                ended = state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
            }
            assert_eq!(ended, Some(CombatScreenEvent::Cancelled));
        }
    }

    /// Two people with a pad each: whoever paused is the one whose East leaves. The other's
    /// East, their fighter's B, leaves nothing and the fight stays paused.
    #[test]
    fn only_the_pad_that_paused_a_fight_leaves_it_with_east() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        for (pauser, other) in [(0, 1), (1, 0)] {
            let mut state = running_fight(data);
            state.tick(data, &briefs, &pad_start(pauser), &mut Unheard);
            assert!(state.paused);
            let before = state.fight.clone();
            state.tick(data, &briefs, &pad_east(other), &mut Unheard);
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
            state.tick(data, &briefs, &nobodys_pad_east(), &mut Unheard);
            assert!(
                state.paused && !state.fade.is_fading_out(),
                "player {other}'s East doesn't leave what player {pauser} paused"
            );
            assert_eq!(state.fight, before, "and the fight stands still");
            state.tick(data, &briefs, &pad_east(pauser), &mut Unheard);
            assert!(!state.paused && state.fade.is_fading_out(), "the one who paused leaves");
        }
    }

    /// Any Start unpauses, and whoever pauses next is the one who leaves then.
    #[test]
    fn any_start_unpauses_and_the_next_to_pause_is_the_one_who_leaves() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = running_fight(data);
        state.tick(data, &briefs, &pad_start(0), &mut Unheard);
        assert_eq!(state.paused_by_pad_of, [true, false]);
        state.tick(data, &briefs, &pad_start(1), &mut Unheard);
        assert!(!state.paused, "the other person's Start unpauses");
        assert_eq!(state.paused_by_pad_of, [false, false]);
        state.tick(data, &briefs, &pad_start(1), &mut Unheard);
        assert!(state.paused);
        state.tick(data, &briefs, &pad_east(0), &mut Unheard);
        assert!(
            state.paused && !state.fade.is_fading_out(),
            "the first to pause no longer leaves"
        );
        state.tick(data, &briefs, &pad_east(1), &mut Unheard);
        assert!(state.fade.is_fading_out());
    }

    /// The other person's B unpauses when any button does, as `AnyKeyUnpauses` says, and
    /// still doesn't leave.
    #[test]
    fn the_other_pads_east_unpauses_when_any_button_does_and_never_leaves() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = running_fight(data).with_any_key_unpausing(true);
        state.tick(data, &briefs, &pad_start(0), &mut Unheard);
        assert!(state.paused);
        state.tick(data, &briefs, &pad_east(1), &mut Unheard);
        assert!(!state.paused && !state.fade.is_fading_out());
    }

    /// A fight paused by the keyboard's Pause, a host's menu button or a pad no player holds
    /// is nobody's pad's to leave: Esc and the host's back button still leave it.
    #[test]
    fn a_fight_no_players_pad_paused_is_left_by_esc_alone() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        for pausing in [pause(), nobodys_pad_start()] {
            let mut state = running_fight(data);
            state.tick(data, &briefs, &pausing, &mut Unheard);
            assert!(state.paused);
            assert_eq!(state.paused_by_pad_of, [false, false]);
            for east in [pad_east(0), pad_east(1), nobodys_pad_east()] {
                state.tick(data, &briefs, &east, &mut Unheard);
                state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
                assert!(state.paused && !state.fade.is_fading_out());
            }
            state.tick(data, &briefs, &esc(), &mut Unheard);
            assert!(!state.paused && state.fade.is_fading_out(), "Esc leaves as ever");
        }
    }

    /// While the fight can't run, as survival waits for its next member, Start still pauses and
    /// East on the same pad then leaves, and the fight doesn't move. The other person's East
    /// doesn't leave the wait, nor does anyone's when the keyboard's Pause paused it.
    #[test]
    fn a_pad_leaves_a_fight_that_waits_with_start_then_east() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let mut state = running_fight(data);
        let tick = state.fight.tick;
        assert!(
            !state.follow_input_while_waiting(&pad_east(0)),
            "unpaused, East doesn't leave"
        );
        assert!(!state.follow_input_while_waiting(&pad_start(0)));
        assert!(state.paused, "Start pauses while it waits");
        assert!(
            !state.follow_input_while_waiting(&pad_east(1)),
            "the other person's East doesn't leave"
        );
        assert!(state.paused);
        assert!(state.follow_input_while_waiting(&pad_east(0)), "then East leaves");
        assert_eq!(state.fight.tick, tick, "the fight never ran");

        let mut paused_by_a_key = running_fight(data);
        assert!(!paused_by_a_key.follow_input_while_waiting(&pause()));
        assert!(paused_by_a_key.paused);
        assert!(!paused_by_a_key.follow_input_while_waiting(&pad_east(0)));
        assert!(!paused_by_a_key.follow_input_while_waiting(&pad_start(1)));
        assert!(!paused_by_a_key.paused, "any Start unpauses the wait");
        assert!(!paused_by_a_key.follow_input_while_waiting(&pad_start(1)));
        assert!(paused_by_a_key.follow_input_while_waiting(&pad_east(1)));

        let mut unpaused = running_fight(data);
        assert!(unpaused.follow_input_while_waiting(&esc()), "Esc leaves at any time");
    }

    /// The level the training dummy's menu starts its AI page at in these tests.
    const DUMMY_LEVEL: i32 = 4;

    /// A fight of training, the dummy on the second side, that has run a tick.
    fn running_training(data: FightData) -> CombatScreenState {
        let rules = FightRules {
            training: Some(TrainingRules {
                dummy_side: 1,
                dummy_level: DUMMY_LEVEL,
            }),
            ..FightRules::default()
        };
        let mut state =
            CombatScreenState::new(data, parameters(), Random::new(1), 99, rules).with_any_key_unpausing(true);
        state.tick(
            data,
            &CharacterBriefs::of_fight(&data),
            &TickInput::default(),
            &mut Unheard,
        );
        state
    }

    #[test]
    fn in_training_pausing_shows_the_menu_which_the_chooser_follows_and_closes() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = running_training(data);
        let as_started = mugen_fight::DummySettings::at_start(DUMMY_LEVEL);
        assert_eq!(
            state.fight.training_dummy(),
            Some(as_started),
            "until its menu shows, the dummy is played as it started"
        );
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(state.paused && state.training_menu.unwrap().shown);
        // The menu follows the chooser's keys, the first person's: Right gives its first row,
        // who plays the dummy, its next value, Down moves to its next row, and any button
        // doesn't unpause while it shows. Its rows come in Ikemen-GO's training menu order: who
        // plays the dummy, the AI level, the dummy's stance, then its guard, where Right guards.
        state.tick(data, &briefs, &press_first(PlayerButton::Right), &mut Unheard);
        assert_eq!(state.fight.training_dummy().unwrap().control, DummyControl::Computer);
        state.tick(data, &briefs, &press_first(PlayerButton::Down), &mut Unheard);
        assert!(state.paused, "a menu shows: AnyKeyUnpauses doesn't apply");
        assert_eq!(state.training_menu.unwrap().cursor, 1);
        state.tick(data, &briefs, &press_first(PlayerButton::Down), &mut Unheard);
        state.tick(data, &briefs, &press_first(PlayerButton::Down), &mut Unheard);
        let menu = state.training_menu.unwrap();
        assert_eq!(menu.items()[menu.cursor], mugen_fight::TrainingMenuItem::GuardMode);
        state.tick(data, &briefs, &press_first(PlayerButton::Right), &mut Unheard);
        assert_eq!(state.fight.training_dummy().unwrap().guard, GuardMode::Auto);
        assert!(state.paused);
        state.tick(data, &briefs, &press(PlayerButton::Down), &mut Unheard);
        assert_eq!(
            state.training_menu.unwrap().cursor,
            menu.cursor,
            "the other person's keys aren't its"
        );
        // M minimizes it: the word PAUSE shows, and with no menu any button unpauses.
        state.tick(data, &briefs, &minimize(), &mut Unheard);
        assert!(state.paused && !state.training_menu.unwrap().shown);
        let tick = state.fight.tick;
        state.tick(data, &briefs, &press_first(PlayerButton::Down), &mut Unheard);
        assert!(!state.paused);
        assert_eq!(state.fight.tick, tick + 1);
        // Shown again, a button that closes it unpauses, and its tick runs.
        state.tick(data, &briefs, &pause(), &mut Unheard);
        state.tick(data, &briefs, &minimize(), &mut Unheard);
        assert!(state.paused && state.training_menu.unwrap().shown);
        let tick = state.fight.tick;
        state.tick(data, &briefs, &press_first(PlayerButton::A), &mut Unheard);
        assert!(!state.paused);
        assert_eq!(state.fight.tick, tick + 1);
    }

    /// Follows Ikemen-GO: each pause opens the menu on its first row; what it set stays. A menu
    /// minimized on one pause stays so on the next, until M brings it back.
    #[test]
    fn each_pause_opens_the_training_menu_on_its_first_row_hidden_if_it_was() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = running_training(data);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        for _ in 0..2 {
            state.tick(data, &briefs, &press_first(PlayerButton::Down), &mut Unheard);
        }
        state.tick(data, &briefs, &press_first(PlayerButton::Right), &mut Unheard);
        let set = state.fight.training_dummy();
        assert_eq!(state.training_menu.unwrap().cursor, 2, "on the third row");
        state.tick(data, &briefs, &press_first(PlayerButton::A), &mut Unheard);
        assert!(!state.paused);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        let menu = state.training_menu.unwrap();
        assert!(state.paused && menu.shown);
        assert_eq!(menu.cursor, 0, "back on the first row");
        assert_eq!(state.fight.training_dummy(), set, "what it set stays");
        state.tick(data, &briefs, &minimize(), &mut Unheard);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(!state.paused);
        state.tick(data, &briefs, &pause(), &mut Unheard);
        assert!(state.paused && !state.training_menu.unwrap().shown, "still hidden");
    }

    #[test]
    fn a_pads_east_leaves_training_from_its_menu() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = running_training(data);
        state.tick(data, &briefs, &pad_start(0), &mut Unheard);
        assert!(state.paused && state.training_menu.unwrap().shown);
        // East is B, which would close the menu: on the pad that paused, it leaves first.
        state.tick(data, &briefs, &pad_east(0), &mut Unheard);
        assert!(!state.paused && state.fade.is_fading_out());
    }

    #[test]
    fn its_rounds_fade_in_from_black_then_esc_ends_it_after_a_short_fade() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        let mut levels = Vec::new();
        for _ in 0..200 {
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
            levels.push(state.screen_fade().level);
        }
        assert_eq!(levels[0], 0, "a round starts fully dark");
        assert!(levels.is_sorted(), "then brightens: {levels:?}");
        assert_eq!(levels.last(), Some(&UNFADED_LEVEL));
        assert_eq!(state.tick(data, &briefs, &esc(), &mut Unheard), None);
        // The fade-out lasts no tick (`CANCEL_FADE_TIME`), so the next tick leaves.
        assert_eq!(
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard),
            Some(CombatScreenEvent::Cancelled)
        );
    }

    #[test]
    fn the_bars_of_a_skipped_intro_dont_darken_the_screen_and_escs_fade_does() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut state = CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default());
        while state.screen_fade().level < UNFADED_LEVEL {
            state.tick(data, &briefs, &TickInput::default(), &mut Unheard);
        }
        state.fight.skip_intro();
        assert_eq!(state.fight.round.bars_closed(), Some(1.0));
        assert_eq!(state.screen_fade().level, UNFADED_LEVEL, "only the bars cover it");
        state.shown_fade = Fade::Out {
            duration: 4,
            elapsed: 2,
        };
        assert_eq!(
            state.screen_fade(),
            ScreenFade {
                level: UNFADED_LEVEL / 2,
                color: Color::BLACK
            }
        );
    }

    /// A demo fight of `end_time` ticks.
    fn demo(data: FightData, end_time: u32) -> CombatScreenState {
        CombatScreenState::new(data, parameters(), Random::new(1), 99, FightRules::default()).as_demo(end_time, false)
    }

    /// Runs `state` with no input until it says something, at most `ticks` ticks: what it said,
    /// and after how many.
    fn run_demo(state: &mut CombatScreenState, data: FightData, ticks: u32) -> Option<(CombatScreenEvent, u32)> {
        let briefs = CharacterBriefs::of_fight(&data);
        (1..=ticks).find_map(|tick| {
            state
                .tick(data, &briefs, &TickInput::default(), &mut Unheard)
                .map(|event| (event, tick))
        })
    }

    #[test]
    fn a_demo_fades_out_after_its_time_and_a_press_cuts_it() {
        const END_TIME: u32 = 30;
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let mut whole = demo(data, END_TIME);
        let (event, ticks) = run_demo(&mut whole, data, 1000).expect("it ends");
        assert_eq!(event, CombatScreenEvent::DemoOver { completed: true });
        assert!(ticks > END_TIME, "its fade-out comes after its time: {ticks}");
        assert!(ticks <= END_TIME + DEMO_FADE_TIME + 1, "{ticks}");
        assert!(whole.demo.unwrap().fought >= END_TIME);

        let mut cut = demo(data, END_TIME);
        cut.tick(data, &briefs, &press(PlayerButton::A), &mut Unheard);
        assert!(cut.fade.is_fading_out() && cut.demo.unwrap().cut);
        let (event, ticks) = run_demo(&mut cut, data, 1000).expect("it ends");
        assert_eq!(event, CombatScreenEvent::DemoOver { completed: false });
        assert!(ticks <= DEMO_FADE_TIME + 1, "{ticks}");

        let mut left = demo(data, END_TIME);
        left.tick(data, &briefs, &esc(), &mut Unheard);
        assert_eq!(
            run_demo(&mut left, data, 1000),
            Some((CombatScreenEvent::DemoOver { completed: false }, CANCEL_FADE_TIME + 1)),
            "Esc ends it at once"
        );
    }

    /// The motif's scenes, whose elements given here play action 900: two frames of two ticks.
    struct Scenes {
        continue_screen: ContinueScreenDefinition,
        win_screen: WinScreenDefinition,
        survival_results: SurvivalResultsDefinition,
        animations: AnimationFile,
    }

    impl Scenes {
        fn new(motif: &str) -> Self {
            let text = TextFile::parse(&format!("{motif}[Begin Action 900]\n1,0, 0,0, 2\n1,1, 0,0, 2\n"));
            Self {
                continue_screen: ContinueScreenDefinition::from_text(&text, "en"),
                win_screen: WinScreenDefinition::from_text(&text, "en"),
                survival_results: SurvivalResultsDefinition::from_text(&text, "en"),
                animations: AnimationFile::from_text(&text),
            }
        }

        fn definitions(&self) -> SceneDefinitions<'_> {
            SceneDefinitions {
                continue_screen: &self.continue_screen,
                win_screen: &self.win_screen,
                survival_results: &self.survival_results,
                motif_animations: &self.animations,
                fight_animations: &self.animations,
            }
        }

        /// The sprite each of the scene's elements shows, `None` for one without an action.
        fn sprites(&self, scene: &Option<CombatScene>) -> Vec<Option<SpriteId>> {
            let frames = match scene {
                Some(CombatScene::Continue { elements, .. }) => elements
                    .frames(self.continue_screen.elements(), &self.animations)
                    .to_vec(),
                Some(CombatScene::WinScreen { elements, .. }) => {
                    elements.frames([&self.win_screen.text], &self.animations).to_vec()
                }
                Some(CombatScene::SurvivalResults { elements, .. }) => elements
                    .frames([&self.survival_results.text], &self.animations)
                    .to_vec(),
                None => Vec::new(),
            };
            frames
                .into_iter()
                .map(|frame| frame.map(|frame| frame.sprite))
                .collect()
        }
    }

    const FIRST: Option<SpriteId> = Some(SpriteId::new(1, 0));
    const SECOND: Option<SpriteId> = Some(SpriteId::new(1, 1));

    /// Runs `ticks` ticks of the scene with `menu_input` each, and gives the sprites its elements
    /// show after each.
    fn scene_sprites(
        state: &mut CombatScreenState,
        data: FightData,
        scenes: &Scenes,
        menu_inputs: &[TickInput],
    ) -> Vec<Vec<Option<SpriteId>>> {
        let briefs = CharacterBriefs::of_fight(&data);
        menu_inputs
            .iter()
            .map(|menu_input| {
                state.tick_scene(
                    data,
                    &briefs,
                    &TickInput::default(),
                    menu_input,
                    scenes.definitions(),
                    &mut Unheard,
                );
                scenes.sprites(&state.scene)
            })
            .collect()
    }

    #[test]
    fn a_post_fight_scene_shows_its_first_frame_with_its_first_tick() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let scenes = Scenes::new("[Win Screen]\nwintext.anim = 900\n[Survival Results Screen]\nwinstext.anim = 900\n");
        let mut win = running_fight(data);
        win.begin_win_screen(data, 0, scenes.definitions());
        // The scene's first frame shows the first sprite, a tick of its two counted.
        assert_eq!(scenes.sprites(&win.scene), [FIRST]);
        let after: Vec<Option<SpriteId>> = scene_sprites(&mut win, data, &scenes, &[TickInput::default(); 4])
            .into_iter()
            .map(|sprites| sprites[0])
            .collect();
        assert_eq!(
            after,
            [FIRST, SECOND, SECOND, FIRST],
            "two ticks a frame, then round again"
        );

        let mut results = running_fight(data);
        results.begin_survival_results(data, 0, scenes.definitions(), 3);
        assert_eq!(scenes.sprites(&results.scene), [FIRST]);
        let after = scene_sprites(&mut results, data, &scenes, &[TickInput::default(); 2]);
        assert_eq!(after, [vec![FIRST], vec![SECOND]]);
    }

    #[test]
    fn a_continue_answer_starts_when_it_is_first_chosen() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let scenes = Scenes::new(
            "[Continue Screen]\nyes.anim = 900\nyes.active.anim = 900\nno.anim = 900\nno.active.anim = 900\n",
        );
        let mut state = running_fight(data);
        state.begin_continue(data, 0, scenes.definitions());
        // By element: the question, Yes, Yes chosen, No and No chosen.
        const YES_CHOSEN: usize = 2;
        const NO_CHOSEN: usize = 4;
        assert_eq!(
            scenes.sprites(&state.scene)[YES_CHOSEN],
            FIRST,
            "Yes is chosen as it opens"
        );
        let idle = TickInput::default();
        let inputs = [idle, idle, press_first(PlayerButton::Right), idle, idle];
        let sprites = scene_sprites(&mut state, data, &scenes, &inputs);
        let chosen: Vec<(Option<SpriteId>, Option<SpriteId>)> = sprites
            .iter()
            .map(|sprites| (sprites[YES_CHOSEN], sprites[NO_CHOSEN]))
            .collect();
        assert_eq!(
            chosen,
            [
                (FIRST, FIRST),
                (SECOND, FIRST),
                // No is chosen: it starts from its first frame on this tick's frame, and Yes
                // chosen goes on out of sight.
                (SECOND, FIRST),
                (FIRST, FIRST),
                (FIRST, SECOND),
            ]
        );
        assert_eq!(
            state.scene.as_ref().map(|scene| match scene {
                CombatScene::Continue { state, .. } => state.choice,
                _ => panic!("the continue screen"),
            }),
            Some(mugen_screens::ContinueChoice::No)
        );
    }

    #[test]
    fn pause_pauses_no_scene_on_the_stage() {
        let definitions = Definitions::new();
        let data = definitions.data();
        let briefs = CharacterBriefs::of_fight(&data);
        let scenes = Scenes::new("");
        let begins: [fn(&mut CombatScreenState, FightData, SceneDefinitions); 3] = [
            |state, data, definitions| state.begin_win_screen(data, 0, definitions),
            |state, data, definitions| state.begin_continue(data, 0, definitions),
            |state, data, definitions| state.begin_survival_results(data, 0, definitions, 0),
        ];
        for begin in begins {
            let mut state = running_fight(data);
            begin(&mut state, data, scenes.definitions());
            let tick = state.fight.tick;
            state.tick_scene(
                data,
                &briefs,
                &pause(),
                &TickInput::default(),
                scenes.definitions(),
                &mut Unheard,
            );
            assert!(!state.paused);
            assert_eq!(state.fight.tick, tick + 1, "the stage goes on");
        }
    }
}
