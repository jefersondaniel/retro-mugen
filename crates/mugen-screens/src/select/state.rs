//! [`SelectScreenState`]: the running select screen, and the logic that moves it
//! from tick to tick.
//!
//! Nothing here sees files, a clock or whether a portrait has arrived, so the same
//! inputs give the same states on every host, however fast its files come.

use mugen_animations::AnimationFile;
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_elements::{ElementAnimations, ElementState};
use mugen_input::{PlayerButton, PlayerInput, TickInput};
use mugen_random::Random;
use mugen_sounds::SoundId;

use crate::choose_buttons::is_choosing;
use crate::select::palette_reservation::PaletteReservations;
use crate::select::random_pick::RandomPick;
use crate::select::select_character::FIRST_PALETTE;
use crate::select::team_menu::{TeamMenuMove, TEAM_MENU_ELEMENTS};
use crate::{
    ArcadeMatch, ArcadeRun, CellPosition, CharacterCursor, CharacterReference, ComputerSettings, Fade, GameParameters,
    LargePortraitPlace, LargePortraitPlaces, PlayerSelectDefinition, SelectCell, SelectData, SelectMemory, SelectMode,
    SelectScreenDefinition, SelectedCharacter, SelectedMember, SelectedTeam, StageChoice, StageSelectState,
    SurvivalRoster, TeamChoice, TeamMenuState, TeamMenuTitle, TeamMode, MOST_TEAM_MEMBERS,
};

/// The first row of the grid, and its first column.
const FIRST_GRID_PLACE: usize = 0;
/// The side whose active cursor blinks out on a cell it shares with the other side's.
pub(crate) const BLINKING_SIDE: usize = 1;
/// How many ticks the second side's cursor shows, then hides, in turn while it shares a cell with
/// the first side's: Ikemen-GO's default for its own `p2.cursor.switchtime`, which counts one
/// tick fewer than this.
const SHARED_CURSOR_BLINK_TICKS: u32 = 4;
/// The buttons that choose a character and its palette, in order: the first of them pressed
/// counts when several are on one tick, as in Ikemen-GO.
const PALETTE_BUTTONS: [PlayerButton; 6] = [
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
];
/// Holding Start moves a button to its second palette.
const START_PALETTE_OFFSET: usize = PALETTE_BUTTONS.len();

/// Who chooses the stage, when the mode lets a person choose it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StageChooser {
    /// The people choosing, as the mode says.
    #[default]
    People,
    /// The game from outside the screen, with [`SelectScreenState::move_stage_from_outside`] and
    /// [`SelectScreenState::choose_stage_from_outside`]: no input here moves it, and it shows
    /// once someone could choose it.
    Outside,
    /// Nobody: it is left to chance once every side is done, and never shows.
    Nobody,
}

/// Something the select screen asks the host to do.
// The teams it finishes with are a plain copy, made once a visit: a box would only allocate.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectScreenEvent {
    PlaySound(SoundId),
    /// Plays a sound from its start, what still plays of it stopped: a random move sound, with
    /// `random.move.snd.cancel`. Follows Ikemen-GO: it is the sound that stops, whichever side
    /// played it before.
    RestartSound(SoundId),
    /// The fade-out has ended and every choice is made.
    Finished(GameParameters),
    /// The fade-out after Esc has ended: back to the title.
    Cancelled,
}

/// A character a side picked, and the cell its done box stays on: the one the cursor was on, a
/// random cell's included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pick {
    pub character: SelectedCharacter,
    pub cell: CellPosition,
    /// The palette the side asked for, before another pick of the same character could move it:
    /// what the character's palette is in a match where both sides pick elsewhere.
    pub asked_palette: u8,
}

/// Where a person's choosing has got to. Each person goes through their steps in order: the team
/// menu and the characters of each side they choose, then the stage. In team co-op the other
/// person picks the partner in the middle of the first person's script, which waits for it. A
/// person moves on by one step a tick at most, and the stage comes once every side is done, as in
/// Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SelectStep {
    TeamMenu { side: usize },
    Characters { side: usize },
    Stage,
}

/// What one side is doing: its team menu, then its picks, with one cursor that goes from one
/// pick to the next.
#[derive(Clone, PartialEq, Debug)]
pub struct PlayerSelectionState {
    pub cursor: CharacterCursor,
    /// The side's team menu as it stands, until `team` is chosen.
    pub team_menu: TeamMenuState,
    /// How the side's team fights and how many characters it picks: from its team menu once
    /// confirmed, and at once for a side without one.
    pub team: Option<TeamChoice>,
    /// What the side has picked, in order. The first `pick_count` are there.
    picks: [Option<Pick>; MOST_TEAM_MEMBERS],
    pub(crate) random_pick: RandomPick,
    pub(crate) active_cursor: ElementState,
    pub(crate) done_cursor: ElementState,
    /// The team menu's elements, as [`TeamMenuDefinition::elements`] lists them.
    pub(crate) team_menu_elements: ElementAnimations<TEAM_MENU_ELEMENTS>,
    /// How many ticks the team menu has shown, which its highlighted item's fonts take turns by.
    pub(crate) team_menu_shown_ticks: u32,
    /// What shows in place of the large portrait until it arrives.
    pub(crate) face_loading: ElementState,
}

impl PlayerSelectionState {
    /// What the side has picked so far, in order.
    pub fn picks(&self) -> impl Iterator<Item = Pick> + '_ {
        self.picks.iter().flatten().copied()
    }

    pub fn pick_count(&self) -> usize {
        self.picks.iter().flatten().count()
    }

    /// The side's first pick, if any.
    pub fn first_pick(&self) -> Option<Pick> {
        self.picks().next()
    }

    /// The side's last pick, if any.
    pub fn last_pick(&self) -> Option<Pick> {
        self.picks().last()
    }

    /// Whether the side's team is chosen and every character of it picked.
    pub fn is_done(&self) -> bool {
        self.team.is_some_and(|team| self.pick_count() >= team.character_count)
    }

    /// Whether the side's team is chosen and characters are still to pick.
    fn is_picking(&self) -> bool {
        self.team.is_some_and(|team| self.pick_count() < team.character_count)
    }

    fn add_pick(&mut self, pick: Pick) {
        let count = self.pick_count();
        self.picks[count] = Some(pick);
    }
}

/// How the screen ends, once its fade-out has run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Leaving {
    Proceeding,
    Cancelling,
}

/// Everything about the select screen that changes over time.
#[derive(Clone, PartialEq, Debug)]
pub struct SelectScreenState {
    pub tick: u32,
    pub fade: Fade,
    /// The fade as the frame of this tick shows it.
    pub(crate) shown_fade: Fade,
    pub background: BackgroundState,
    /// By side.
    pub players: [PlayerSelectionState; 2],
    pub stage: StageSelectState,
    /// Whether the stage text shows: from once every side is done, where someone chooses the
    /// stage, and on once it is chosen.
    pub(crate) stage_shown: bool,
    /// How many ticks the stage text has shown while the stage is chosen, which its two active
    /// fonts take turns by.
    pub(crate) stage_choosing_ticks: u32,
    /// Whether the second side's cursor is blinked out on the frame of this tick, on a cell it
    /// shares with the first side's.
    pub(crate) second_cursor_blinked_out: bool,
    /// What shows in place of each small portrait until it arrives.
    pub(crate) portrait_loading: ElementState,
    /// `cell.bg` and `cell.random`, the same on every cell.
    pub(crate) cell_background: ElementState,
    pub(crate) cell_random: ElementState,
    palettes: PaletteReservations,
    leaving: Option<Leaving>,
    pub mode: SelectMode,
    computer: ComputerSettings,
    /// What this session's earlier visits left, which cursors and team menus start from.
    memory: SelectMemory,
    /// After a continue, each team menu confirms what it last chose by itself.
    continued: bool,
    /// The run of team arcade or team co-op, drawn here once the computer's team is chosen when
    /// the screen started without one.
    drawn_run: Option<ArcadeRun>,
    /// In survival and survival co-op, the roster the computer's first member was drawn from,
    /// which the run goes on drawing from: made as that member is drawn.
    survival_roster: Option<SurvivalRoster>,
    /// The match a demo's select screen picks by itself, drawn before it starts: see
    /// [`SelectScreenState::showing_demo`].
    pub(crate) demo: Option<GameParameters>,
    /// By side, whether its cursor and picks are set from outside the screen
    /// ([`SelectScreenState::with_side_chosen_from_outside`]): no input here moves them.
    chosen_from_outside: [bool; 2],
    stage_chooser: StageChooser,
}

impl SelectScreenState {
    /// The screen as it starts, for `mode`. Each cursor starts on the cell its side's first pick
    /// was on in this session's last visit, else on the motif's start cell; each team menu on
    /// what its layout side last chose, else on the mode's first item.
    pub fn new(
        definition: &SelectScreenDefinition,
        background: &BackgroundDefinition,
        memory: SelectMemory,
        mode: SelectMode,
        computer: ComputerSettings,
    ) -> Self {
        let player = |side: usize| {
            let start = memory.cells[side][0].unwrap_or(definition.players[side].start_cell);
            let first_item = mode.first_team_item().filter(|_| mode.team_chooser(side).is_some());
            PlayerSelectionState {
                cursor: CharacterCursor::new(within_the_grid(definition, start)),
                team_menu: {
                    let menu = TeamMenuState::new(memory.team_menus[side], first_item.unwrap_or(TeamMode::Single));
                    match memory.team_menu_turns[side] {
                        Some(kept) => menu.with_kept_turns_members(kept),
                        None => menu,
                    }
                },
                team: match first_item {
                    Some(_) => None,
                    None => Some(mode.fixed_team(side)),
                },
                picks: [None; MOST_TEAM_MEMBERS],
                random_pick: memory.random_picks[side].for_the_next_visit(),
                active_cursor: ElementState::new(),
                done_cursor: ElementState::new(),
                team_menu_elements: ElementAnimations::default(),
                team_menu_shown_ticks: 0,
                face_loading: ElementState::new(),
            }
        };
        Self {
            tick: 0,
            fade: Fade::fade_in(definition.fade_in_time),
            shown_fade: Fade::fade_in(definition.fade_in_time),
            background: BackgroundState::new(background),
            players: [player(0), player(1)],
            stage: stage_cursor_at_visit_start(&memory),
            stage_shown: false,
            stage_choosing_ticks: 0,
            second_cursor_blinked_out: false,
            portrait_loading: ElementState::new(),
            cell_background: ElementState::new(),
            cell_random: ElementState::new(),
            palettes: PaletteReservations::default(),
            leaving: None,
            mode,
            computer,
            memory,
            continued: false,
            drawn_run: None,
            survival_roster: None,
            demo: None,
            chosen_from_outside: [false; 2],
            stage_chooser: StageChooser::People,
        }
    }

    /// Makes `side`'s cursor and picks set from outside the screen, before its first tick, as by
    /// someone who chooses elsewhere: no input here moves them, and
    /// [`SelectScreenState::move_cursor_from_outside`] and
    /// [`SelectScreenState::pick_from_outside`] do.
    pub fn with_side_chosen_from_outside(mut self, side: usize) -> Self {
        self.chosen_from_outside[side] = true;
        self
    }

    /// Says who chooses the stage, before the first tick.
    pub fn with_stage_chooser(mut self, chooser: StageChooser) -> Self {
        self.stage_chooser = chooser;
        self
    }

    /// Moves `side`'s cursor to `cell`, brought into the grid, while the side picks: the drawn
    /// cursor eases there as it does after a move. Says whether the cell changed.
    pub fn move_cursor_from_outside(
        &mut self,
        side: usize,
        cell: CellPosition,
        definition: &SelectScreenDefinition,
    ) -> bool {
        let player = &mut self.players[side];
        let cell = within_the_grid(definition, cell);
        let moved = player.is_picking() && player.cursor.current_cell != cell;
        if moved {
            player.cursor.current_cell = cell;
        }
        moved
    }

    /// `side` picks `character` with `palette`, or the next free one when it is taken on this
    /// screen, as a pick made here would: the side's done sound is given back to
    /// play. Nothing happens when the side isn't picking or the character isn't one of
    /// `data`'s.
    pub fn pick_from_outside(
        &mut self,
        side: usize,
        character: CharacterReference,
        palette: u8,
        definition: &SelectScreenDefinition,
        data: &SelectData,
    ) -> Option<SoundId> {
        if !self.players[side].is_picking() || self.leaving.is_some() {
            return None;
        }
        let profile = data.characters.get(character.0)?;
        let asked_palette = palette;
        let palette = self.palettes.reserve_for(character, profile, asked_palette);
        self.add_pick(side, character, palette, asked_palette, definition);
        definition.players[side].cursor_done_sound
    }

    /// The stage cursor moves to `choice`, set from outside; it shows from now on. Gives back the
    /// stage's move sound when it moved.
    pub fn move_stage_from_outside(
        &mut self,
        choice: StageChoice,
        definition: &SelectScreenDefinition,
    ) -> Option<SoundId> {
        if self.stage.done {
            return None;
        }
        self.stage_shown = true;
        let moved = self.stage.choice != choice;
        self.stage.choice = choice;
        moved.then_some(definition.stage_move_sound).flatten()
    }

    /// The stage is chosen from outside: `choice`. Gives back the stage's done sound.
    pub fn choose_stage_from_outside(
        &mut self,
        choice: StageChoice,
        definition: &SelectScreenDefinition,
    ) -> Option<SoundId> {
        if self.stage.done {
            return None;
        }
        self.stage_shown = true;
        self.stage.choice = choice;
        self.stage.done = true;
        definition.stage_done_sound
    }

    /// Makes it a demo's select screen, before its first tick, as `[Demo Mode] select.enabled`
    /// asks: it reads no input, picks the characters of `demo`, a versus match drawn before
    /// ([`demo_parameters`](crate::demo_parameters)), by itself, and hands that match on. Its
    /// stage isn't chosen in sight: no sound, and no text.
    pub fn showing_demo(mut self, demo: GameParameters) -> Self {
        self.demo = Some(demo);
        self
    }

    /// Whether it is a demo's, which picks by itself.
    pub fn plays_itself(&self) -> bool {
        self.demo.is_some()
    }

    /// Leaves for the title once the fade-out has run, as Esc does, even when the screen was
    /// already leaving for the fight: a demo's select screen ends so at any button.
    pub fn cancel(&mut self, definition: &SelectScreenDefinition) {
        match self.leaving {
            Some(_) => self.leaving = Some(Leaving::Cancelling),
            None => self.leave(Leaving::Cancelling, definition),
        }
    }

    /// Makes it the screen after a continue, before its first tick: each team menu confirms by
    /// itself, without its sound, what it chose last, and only the characters are picked again.
    pub fn continue_run(&mut self) {
        self.continued = true;
    }

    /// The run this screen drew for team arcade or team co-op, once the computer's team was
    /// chosen, when it started without one.
    pub fn drawn_run(&self) -> Option<&ArcadeRun> {
        self.drawn_run.as_ref()
    }

    /// In survival and survival co-op, the roster the computer's first member was drawn from,
    /// once it has been: the run draws its next members from it, so that each character comes
    /// once before any comes again.
    pub fn survival_roster(&self) -> Option<&SurvivalRoster> {
        self.survival_roster.as_ref()
    }

    /// The match the computer's team fights: the one it was given, else the one it drew.
    fn arcade_match(&self) -> Option<ArcadeMatch> {
        self.computer
            .arcade_match
            .or(self.drawn_run.as_ref().map(|run| run.current))
    }

    /// Runs one tick. Team menus, the stage and Esc read `input`, the menus' input with the
    /// host's back button alone in its `exit`, as whose pad's East goes back depends on the
    /// mode ([`SelectMode::pads_going_back`]); characters are picked with `picking_input`,
    /// where every button a person holds picks its palette. The two differ only where a host
    /// reads a device's buttons otherwise in menus, as it does a pad's.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        definition: &SelectScreenDefinition,
        background: &BackgroundDefinition,
        animations: &AnimationFile,
        data: &SelectData,
        input: &TickInput,
        picking_input: &TickInput,
        random: &mut Random,
    ) -> Vec<SelectScreenEvent> {
        let mut events = Vec::new();
        if let Some(leaving) = self.leaving {
            if self.goes_back(input) {
                // Leaving for the title instead of the fight plays cancel.snd, as Esc does.
                if leaving == Leaving::Proceeding {
                    events.extend(definition.cancel_sound.map(SelectScreenEvent::PlaySound));
                }
                self.cancel_while_leaving(definition);
            }
            if self.fade.is_finished() {
                events.push(match self.leaving.unwrap_or(leaving) {
                    Leaving::Cancelling => SelectScreenEvent::Cancelled,
                    Leaving::Proceeding => SelectScreenEvent::Finished(self.game_parameters(data, random)),
                });
                return events;
            }
        } else if self.goes_back(input) {
            // As in Ikemen-GO, leaving for the title plays cancel.snd.
            events.extend(definition.cancel_sound.map(SelectScreenEvent::PlaySound));
            self.leave(Leaving::Cancelling, definition);
        } else {
            self.update_choices(definition, data, input, picking_input, random, &mut events);
            if self.all_chosen() {
                self.leave(Leaving::Proceeding, definition);
            }
        }
        self.update_shared_cursor_blink(definition);
        if self.stage_shown && !self.stage.done {
            self.stage_choosing_ticks += 1;
        }
        self.background.step(background, animations);
        self.step_elements(definition, animations);
        self.shown_fade = self.fade;
        self.fade.step();
        self.tick += 1;
        events
    }

    /// Whether this tick's input goes back to the title: Esc or the host's back button, or a
    /// pad's East. Where two people pick on one side, in team co-op and survival co-op, only
    /// East on the pad of the one who leads it does: the partner's East, which is their
    /// fighter's button and picks nothing here, mustn't take both back.
    fn goes_back(&self, input: &TickInput) -> bool {
        self.mode.pads_going_back().goes_back(input)
    }

    /// Going back while the screen already fades out: during the fade-out to the fight, a new
    /// fade-out to the title starts from the beginning; during one to the title, nothing more
    /// happens. Follows Ikemen-GO, which goes back once and starts its fade-out again.
    fn cancel_while_leaving(&mut self, definition: &SelectScreenDefinition) {
        if self.leaving == Some(Leaving::Proceeding) {
            self.leave(Leaving::Cancelling, definition);
        }
    }

    fn leave(&mut self, leaving: Leaving, definition: &SelectScreenDefinition) {
        self.leaving = Some(leaving);
        self.fade = Fade::fade_out(definition.fade_out_time);
    }

    fn all_chosen(&self) -> bool {
        self.stage.done && self.players.iter().all(PlayerSelectionState::is_done)
    }

    /// Whether the second side's cursor is blinked out on the frame of this tick. With
    /// `p2.cursor.blink`, while both sides' active cursors are on one cell, it goes out and comes
    /// back in turn on every tick counted from the screen's start that is a multiple of
    /// [`SHARED_CURSOR_BLINK_TICKS`], from showing as they meet; the first side's always shows,
    /// and the second's shows again once they part. Follows Ikemen-GO.
    fn update_shared_cursor_blink(&mut self, definition: &SelectScreenDefinition) {
        let other = 1 - BLINKING_SIDE;
        let shared = definition.cursors_blink_when_shared
            && self.shows_cursor(other)
            && self.shows_cursor(BLINKING_SIDE)
            && self.players[other].cursor.current_cell == self.players[BLINKING_SIDE].cursor.current_cell;
        // The frame of this tick: the tick counts up once it has run.
        let frame = self.tick + 1;
        let turns = frame.is_multiple_of(SHARED_CURSOR_BLINK_TICKS);
        self.second_cursor_blinked_out = shared && (self.second_cursor_blinked_out != turns);
    }

    /// Whether every side has its team and all its characters.
    fn every_side_is_done(&self) -> bool {
        self.players.iter().all(PlayerSelectionState::is_done)
    }

    /// Whether a person chooses the stage, here or from outside: not against a run, nor when
    /// nobody does, nor in a demo.
    fn someone_chooses_the_stage(&self) -> bool {
        self.mode.chooses_stage() && self.stage_chooser != StageChooser::Nobody && self.demo.is_none()
    }

    /// The stage text shows from once every side is done, where someone chooses the stage.
    fn show_stage_once_every_side_is_done(&mut self) {
        self.stage_shown |= self.someone_chooses_the_stage() && self.every_side_is_done();
    }

    /// What the screen hands on: a demo's match as it was drawn, else what was chosen. A stage
    /// left to Random is drawn from the session's [`StageBag`](crate::StageBag), kept in
    /// [`SelectMemory`].
    fn game_parameters(&mut self, data: &SelectData, random: &mut Random) -> GameParameters {
        if let Some(demo) = self.demo {
            return demo;
        }
        let arcade_match = self.arcade_match();
        GameParameters {
            teams: [self.selected_team(0), self.selected_team(1)],
            selected_stage: match arcade_match {
                Some(arcade_match) => arcade_match.stage,
                None => self.stage.resolve(data, &mut self.memory.stage_bag, random),
            },
            home_side: self.mode.home_side(),
            match_number: arcade_match.map(|arcade_match| arcade_match.number),
            music_from: arcade_match.map(|arcade_match| arcade_match.opponent),
        }
    }

    /// The level every character the computer plays in the match plays at: against a run, by
    /// how the computer's team fights.
    fn computer_level(&self) -> i32 {
        let computer_team = self.mode.arcade_side().and_then(|people| self.players[1 - people].team);
        match computer_team {
            Some(team) if team.mode != TeamMode::Single => self.computer.team_level,
            _ => self.computer.level,
        }
    }

    /// `side`'s team as picked, with who plays each character.
    fn selected_team(&self, side: usize) -> SelectedTeam {
        let player = &self.players[side];
        let team = player.team.expect("every side has chosen its team");
        let count = player.pick_count();
        let members: [SelectedMember; MOST_TEAM_MEMBERS] = std::array::from_fn(|index| {
            let pick = player.picks[index.min(count - 1)].expect("every side has picked");
            SelectedMember {
                character: pick.character,
                played_by: self.mode.played_by(side, index, team.mode, self.computer_level()),
            }
        });
        SelectedTeam::new(team.mode, &members[..count])
    }

    /// Where `person`'s choosing has got to: `None` once they have nothing left to choose, choose
    /// nothing, or wait for the other person to pick their partner.
    pub(crate) fn step_of(&self, person: usize) -> Option<SelectStep> {
        let mut chooses_a_side = false;
        for side in self.mode.sides_in_order() {
            let player = &self.players[side];
            let chooses = self.mode.chooser(side) == Some(person);
            chooses_a_side |= chooses;
            if player.team.is_none() {
                if self.mode.team_chooser(side) == Some(person) {
                    return Some(SelectStep::TeamMenu { side });
                }
                if chooses {
                    return None;
                }
                continue;
            }
            if player.is_picking() {
                if self.mode.picker(side, player.pick_count()) == Some(person) {
                    return Some(SelectStep::Characters { side });
                }
                if chooses {
                    return None;
                }
            }
        }
        // The stage comes once every side is done, the other's too.
        (chooses_a_side && self.someone_chooses_the_stage() && !self.stage.done && self.every_side_is_done())
            .then_some(SelectStep::Stage)
    }

    /// Whether someone is picking `side`'s characters now.
    pub(crate) fn is_picking_for(&self, side: usize) -> bool {
        let next = self.players[side].pick_count();
        self.mode
            .picker(side, next)
            .is_some_and(|person| self.step_of(person) == Some(SelectStep::Characters { side }))
    }

    /// Whether someone is choosing `side`'s team now.
    pub(crate) fn is_choosing_team_for(&self, side: usize) -> bool {
        self.mode
            .team_chooser(side)
            .is_some_and(|person| self.step_of(person) == Some(SelectStep::TeamMenu { side }))
    }

    /// Which of `side`'s [`TeamMenuDefinition::elements`] show now: none but while its team is
    /// chosen; of the titles the one [`SelectMode::team_menu_title`] picks, the same one
    /// [`Self::team_menu_look`] draws, so that the title drawn is the one that plays its
    /// animation, as in Ikemen-GO; and the value icons, the empty one when an item shows it.
    fn team_menu_shown_elements(&self, side: usize) -> [bool; TEAM_MENU_ELEMENTS] {
        if !self.is_choosing_team_for(side) {
            return [false; TEAM_MENU_ELEMENTS];
        }
        let own = self.mode.team_menu_title(side) == TeamMenuTitle::OwnTeam;
        let menu = &self.players[side].team_menu;
        [
            true,
            own,
            !own,
            true,
            // Simul's are always filled.
            true,
            menu.shows_empty_value_icons(),
        ]
    }

    /// The side whose cursor sprites `side`'s box for its pick at `index` shows: the side's own,
    /// whoever's input picks for it, as in Ikemen-GO, where the second side shows the second
    /// player's cursor even while the first player picks for it; but a co-op partner's box shows
    /// the cursor of the person who picks it. Its sounds are that layout's too.
    pub fn box_layout_side(&self, side: usize, index: usize) -> usize {
        match self.mode.cooperative_side() {
            Some(cooperative) if cooperative == side => self.mode.picker(side, index).unwrap_or(side),
            _ => side,
        }
    }

    /// Moves each person's choosing on with their input, by the step each was on as the tick
    /// began: their team menu, their cursor (a demo's cursor picks by itself), or the stage cursor,
    /// which the people on it move together, as Ikemen-GO reads anyone's input there. Steps chosen
    /// from outside are skipped. Characters are picked with `picking_input`, the rest with
    /// `input`. Then the computer fills the sides no one chooses, and a stage nobody chooses is
    /// left to chance once every side is done.
    fn update_choices(
        &mut self,
        definition: &SelectScreenDefinition,
        data: &SelectData,
        input: &TickInput,
        picking_input: &TickInput,
        random: &mut Random,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        let steps = [self.step_of(0), self.step_of(1)];
        let mut stage_input: Option<PlayerInput> = None;
        for (person, step) in steps.into_iter().enumerate() {
            let Some(step) = step.filter(|&step| self.is_chosen_here(step)) else {
                continue;
            };
            match step {
                SelectStep::TeamMenu { side } => {
                    self.update_team_menu(side, definition, &input.players[person], events)
                }
                SelectStep::Characters { side } if self.demo.is_some() => {
                    self.update_demo_cursor(side, definition, data, events)
                }
                SelectStep::Characters { side } => {
                    self.update_cursor(side, definition, data, &picking_input.players[person], random, events)
                }
                SelectStep::Stage => {
                    let own = input.players[person];
                    stage_input = Some(stage_input.map_or(own, |others| either_input(others, own)));
                }
            }
        }
        if let Some(stage_input) = stage_input {
            self.update_stage(definition, data, &stage_input, events);
        }
        self.draw_for_the_computer(data, random);
        if !self.someone_chooses_the_stage() && self.every_side_is_done() {
            self.stage.done = true;
        }
    }

    /// Whether what `step` chooses is chosen with this screen's input, not from outside.
    fn is_chosen_here(&self, step: SelectStep) -> bool {
        match step {
            SelectStep::TeamMenu { side } | SelectStep::Characters { side } => !self.chosen_from_outside[side],
            SelectStep::Stage => self.stage_chooser == StageChooser::People,
        }
    }

    /// A team menu follows its person's directions and is confirmed by any choose button. Which
    /// way changes the value is the side's layout's. After a continue it confirms at once what it
    /// was on, without a sound.
    fn update_team_menu(
        &mut self,
        side: usize,
        definition: &SelectScreenDefinition,
        input: &PlayerInput,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        let look = &definition.players[side].team_menu;
        let player = &mut self.players[side];
        if self.continued {
            player.team = Some(player.team_menu.choice());
            return;
        }
        let sound = match player
            .team_menu
            .follow_input(input, definition.team_menu_wrapping, side)
        {
            TeamMenuMove::Item => look.move_sound,
            TeamMenuMove::Value => look.value_sound,
            TeamMenuMove::Stayed => None,
        };
        events.extend(sound.map(SelectScreenEvent::PlaySound));
        if confirms_team_menu_or_stage(input) {
            player.team = Some(player.team_menu.choice());
            events.extend(look.done_sound.map(SelectScreenEvent::PlaySound));
        }
    }

    /// Once every side someone chooses is done, the computer picks for each side no one chooses
    /// whose team is known. Against a run it takes the match's opponents: the match it was given,
    /// else, in team arcade and team co-op, the first of a run drawn now that the computer's team
    /// is known. In survival, the first of the run's members, from the [`SurvivalRoster`] made
    /// now. Otherwise, as in arcade mode without a match, characters drawn at random from the side's
    /// shuffled bag, every character once before any again. Each takes the palette [`PaletteReservations::reserve_for_computer`] gives.
    fn draw_for_the_computer(&mut self, data: &SelectData, random: &mut Random) {
        let people_are_done = (0..self.players.len())
            .filter(|&side| self.mode.chooser(side).is_some())
            .all(|side| self.players[side].is_done());
        if !people_are_done || data.characters.is_empty() {
            return;
        }
        for side in 0..self.players.len() {
            let player = &self.players[side];
            let Some(team) = player.team else {
                continue;
            };
            if self.mode.chooser(side).is_some() || player.is_done() {
                continue;
            }
            let draws_a_run = matches!(self.mode, SelectMode::TeamArcade { .. } | SelectMode::TeamCoop { .. });
            if let (true, None, Some(people)) = (draws_a_run, self.arcade_match(), self.mode.arcade_side()) {
                self.drawn_run = ArcadeRun::against(people, team, data, random);
            }
            let arcade_match = self.arcade_match();
            for index in self.players[side].pick_count()..team.character_count {
                let opponent = arcade_match.and_then(|arcade_match| {
                    let opponents = arcade_match.opponents();
                    opponents.get(index % opponents.len().max(1)).copied()
                });
                let character = match opponent {
                    Some(opponent) => opponent,
                    None if self.mode.survival_side().is_some() => {
                        let mut taken = [CharacterReference(0); MOST_TEAM_MEMBERS];
                        for (place, pick) in taken.iter_mut().zip(self.players[side].picks()) {
                            *place = pick.character.reference;
                        }
                        self.survival_roster
                            .get_or_insert_with(|| SurvivalRoster::new(data))
                            .draw(data, &taken[..index], random)
                            .expect("there are characters to draw")
                    }
                    None => random_character_for_the_computer(data, &mut self.players[side].random_pick, random),
                };
                let profile = &data.characters[character.0];
                let palette =
                    self.palettes
                        .reserve_for_computer(character, profile, self.computer.random_palette, random);
                self.players[side].add_pick(Pick {
                    character: SelectedCharacter {
                        reference: character,
                        palette,
                    },
                    cell: data.cell_of(character).unwrap_or_default(),
                    asked_palette: palette,
                });
            }
        }
        self.show_stage_once_every_side_is_done();
    }

    fn update_cursor(
        &mut self,
        side: usize,
        definition: &SelectScreenDefinition,
        data: &SelectData,
        input: &PlayerInput,
        random: &mut Random,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        // The sounds of the person picking, whose cursor the box shows, as in Ikemen-GO.
        let layout = self.box_layout_side(side, self.players[side].pick_count());
        let look: &PlayerSelectDefinition = &definition.players[layout];
        let player = &mut self.players[side];
        let moved = player
            .cursor
            .follow_input(input, data, definition.wrapping, definition.move_over_empty_boxes);
        if moved {
            events.extend(look.cursor_move_sound.map(SelectScreenEvent::PlaySound));
        }
        let cell = data.cell(player.cursor.current_cell);
        // On a random cell the character shown changes every `cell.random.switchtime` ticks and
        // one more, drawn from the side's bag with its random.move.snd, the first time on the tick
        // the cursor comes. Follows Ikemen-GO.
        if cell == SelectCell::RandomSelect {
            let random_pick = &mut player.random_pick;
            match random_pick.ticks_to_next_draw.checked_sub(1) {
                Some(left) => random_pick.ticks_to_next_draw = left,
                None => {
                    random_pick.draw(data.characters.len(), random);
                    random_pick.ticks_to_next_draw = definition.random_switch_time;
                    events.extend(random_move_sound(definition, layout));
                }
            }
        }
        let Some(button): Option<usize> = PALETTE_BUTTONS.iter().position(|&button| input.was_pressed(button)) else {
            return;
        };
        let chosen = match cell {
            SelectCell::Empty => None,
            SelectCell::Character(character) => Some(character),
            SelectCell::RandomSelect => player.random_pick.current,
        };
        let Some(character) = chosen else { return };
        let palette_button = if input.is_held(PlayerButton::Start) {
            button + START_PALETTE_OFFSET
        } else {
            button
        };
        self.pick(side, character, palette_button, definition, data, events);
        if cell == SelectCell::RandomSelect {
            // The next pick from it draws anew at once, as in Ikemen-GO.
            self.players[side].random_pick.ticks_to_next_draw = 0;
        }
    }

    /// `side` picks `character` with the palette of the button at `palette_button` in
    /// [`PALETTE_BUTTONS`], `START_PALETTE_OFFSET` more with Start held.
    fn pick(
        &mut self,
        side: usize,
        character: CharacterReference,
        palette_button: usize,
        definition: &SelectScreenDefinition,
        data: &SelectData,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        let profile = &data.characters[character.0];
        let wanted = profile.palette_keymap[palette_button];
        let layout = self.box_layout_side(side, self.players[side].pick_count());
        // Every pick of either team takes its palette, so the same character twice differs.
        let palette = self.palettes.reserve_for(character, profile, wanted);
        self.add_pick(side, character, palette, wanted, definition);
        // The done sound of the person picking, as in Ikemen-GO.
        let done_sound: Option<SoundId> = definition.players[layout].cursor_done_sound;
        events.extend(done_sound.map(SelectScreenEvent::PlaySound));
    }

    /// `side` picks `character` with `palette`, already reserved from `asked_palette`. The next
    /// cursor of the team starts where it was remembered.
    pub(crate) fn add_pick(
        &mut self,
        side: usize,
        character: CharacterReference,
        palette: u8,
        asked_palette: u8,
        definition: &SelectScreenDefinition,
    ) {
        let player = &mut self.players[side];
        let picked_on = player.cursor.current_cell;
        player.add_pick(Pick {
            character: SelectedCharacter {
                reference: character,
                palette,
            },
            cell: picked_on,
            asked_palette,
        });
        // The next character starts where its place in the team was picked last time, else where
        // this one was.
        if player.is_picking() {
            if let Some(remembered) = self.memory.cells[side][player.pick_count()] {
                player.cursor.current_cell = within_the_grid(definition, remembered);
            }
        }
        self.show_stage_once_every_side_is_done();
    }

    /// The people choosing the stage move its cursor with `input`, theirs together, with
    /// `stage.move.snd` for each direction that counts, and a choose button confirms it, with
    /// `stage.done.snd`, as in Ikemen-GO.
    fn update_stage(
        &mut self,
        definition: &SelectScreenDefinition,
        data: &SelectData,
        input: &PlayerInput,
        events: &mut Vec<SelectScreenEvent>,
    ) {
        if self.stage.follow_input(input, data) {
            events.extend(definition.stage_move_sound.map(SelectScreenEvent::PlaySound));
        }
        if confirms_team_menu_or_stage(input) {
            self.stage.done = true;
            events.extend(definition.stage_done_sound.map(SelectScreenEvent::PlaySound));
        }
    }

    fn step_elements(&mut self, definition: &SelectScreenDefinition, animations: &AnimationFile) {
        definition
            .portrait_loading
            .step_animation(animations, &mut self.portrait_loading);
        definition
            .cell_background
            .step_animation(animations, &mut self.cell_background);
        definition.cell_random.step_animation(animations, &mut self.cell_random);
        let team_menus_shown = [0, 1].map(|side| self.team_menu_shown_elements(side));
        let team_menus_chosen = [0, 1].map(|side| self.is_choosing_team_for(side));
        let active_cursors_shown = [0, 1].map(|layout| self.active_cursor_shown(layout));
        let done_cursors_shown = [0, 1].map(|layout| self.done_cursor_shown(layout));
        let cursors_visible = [0, 1].map(|side| self.cursor_visible(side));
        for (side, player) in self.players.iter_mut().enumerate() {
            if team_menus_chosen[side] {
                player.team_menu_shown_ticks += 1;
            }
            let look = &definition.players[side];
            look.cursor_active
                .step(animations, &mut player.active_cursor, active_cursors_shown[side]);
            look.cursor_done
                .step(animations, &mut player.done_cursor, done_cursors_shown[side]);
            player
                .team_menu_elements
                .step(look.team_menu.elements(), team_menus_shown[side], animations);
            look.face_loading.step_animation(animations, &mut player.face_loading);
            // Follows Ikemen-GO, whose cursor slides only on the frames it is drawn.
            if cursors_visible[side] {
                player
                    .cursor
                    .ease_to(definition.cell_position(player.cursor.current_cell));
            }
        }
    }

    /// What the session's next visit starts from: where each side someone chooses picked each
    /// character, what its team menu chose and left Turns' value at, the stage someone chose,
    /// and what random draws have still to give, over what earlier visits left.
    pub fn memory(&self) -> SelectMemory {
        let mut memory = self.memory.clone();
        for (side, player) in self.players.iter().enumerate() {
            if self.mode.chooser(side).is_some() {
                for (index, pick) in player.picks().enumerate() {
                    memory.cells[side][index] = Some(pick.cell);
                }
            }
            if self.mode.team_chooser(side).is_some() {
                memory.team_menus[side] = player.team.or(memory.team_menus[side]);
                if player.team.is_some() {
                    memory.team_menu_turns[side] = Some(player.team_menu.turns_members);
                }
            }
            memory.random_picks[side] = player.random_pick.for_the_next_visit();
        }
        if self.stage.done && self.someone_chooses_the_stage() {
            memory.stage = match self.stage.choice {
                StageChoice::Stage(stage) => Some(stage),
                StageChoice::Random => None,
            };
        }
        memory
    }

    /// Whether the active cursor of the side whose layout is `layout` is drawn on the frame this
    /// tick ends with: for a side picking whose next box takes that layout, not while it is
    /// blinked out on a cell the two share.
    fn active_cursor_shown(&self, layout: usize) -> bool {
        (0..self.players.len()).any(|side| {
            self.cursor_visible(side) && self.box_layout_side(side, self.players[side].pick_count()) == layout
        })
    }

    /// Whether the done box of the side whose layout is `layout` is drawn now: for any pick drawn
    /// with that layout, of a side someone chooses, as [`Self::done_box_look`] draws one on every
    /// pick.
    fn done_cursor_shown(&self, layout: usize) -> bool {
        (0..self.players.len()).any(|side| {
            self.mode.chooser(side).is_some()
                && (0..self.players[side].pick_count()).any(|index| self.box_layout_side(side, index) == layout)
        })
    }

    /// Whether `side`'s cursor shows: while someone picks for it.
    pub fn shows_cursor(&self, side: usize) -> bool {
        self.is_picking_for(side)
    }

    /// Whether every pick is final and the screen is on its way to the match.
    pub fn picks_are_final(&self) -> bool {
        self.leaving == Some(Leaving::Proceeding)
    }

    /// The large portraits that may still come to show another character, on this screen and on the
    /// versus screen after it: the face of a side someone still picks for, and the versus screen's
    /// of a side with no first pick yet. None once the screen is leaving.
    pub fn portraits_that_may_change(&self) -> LargePortraitPlaces {
        let may_change = |place: &LargePortraitPlace| match *place {
            LargePortraitPlace::Face(side) => self.mode.chooser(side).is_some() && !self.players[side].is_done(),
            LargePortraitPlace::Versus(side) => self.players[side].first_pick().is_none(),
        };
        let places = LargePortraitPlace::ALL.into_iter().filter(may_change);
        places.filter(|_| self.leaving.is_none()).collect()
    }

    /// The character `side`'s large portrait shows: the one under its cursor while it picks, else
    /// its last pick. None for a side no one chooses.
    pub fn shown_character(&self, side: usize, data: &SelectData) -> Option<CharacterReference> {
        self.mode.chooser(side)?;
        let state = &self.players[side];
        if !self.is_picking_for(side) {
            return state.last_pick().map(|pick| pick.character.reference);
        }
        match data.cell(state.cursor.current_cell) {
            SelectCell::Character(character) => Some(character),
            SelectCell::RandomSelect => state.random_pick.current,
            SelectCell::Empty => None,
        }
    }
}

/// A character drawn at random for a computer's member outside an arcade-type run and outside
/// survival, from its side's own shuffled bag of every character: each comes up once before any
/// comes up again, and a refilled bag doesn't start with the last one drawn. Follows Ikemen-GO,
/// which draws the computer's random characters from such a bag for each side.
fn random_character_for_the_computer(
    data: &SelectData,
    bag: &mut RandomPick,
    random: &mut Random,
) -> CharacterReference {
    bag.draw(data.characters.len(), random)
        .expect("there are characters to draw")
}

/// The stage cursor as a visit of the screen starts: on the stage chosen on the session's last
/// visit, else on Random, which a fresh session and a last choice of Random start on. Follows
/// Ikemen-GO, which keeps the last chosen stage within a mode and goes back to Random after a
/// random stage.
fn stage_cursor_at_visit_start(memory: &SelectMemory) -> StageSelectState {
    StageSelectState {
        choice: memory.stage.map_or(StageChoice::Random, StageChoice::Stage),
        done: false,
    }
}

/// Whether this player's input confirms a team menu or the stage on this tick: any of the
/// buttons that choose on every screen, the six attack buttons as in Ikemen-GO, and Start (see
/// [`crate::choose_buttons::CHOOSE_BUTTONS`]).
fn confirms_team_menu_or_stage(input: &PlayerInput) -> bool {
    is_choosing(input)
}

/// `cell`, a start cell or a remembered one, as a cell of the grid: a row past the last is the
/// first row, and a column past the last the first column, each on its own. Follows Ikemen-GO.
fn within_the_grid(definition: &SelectScreenDefinition, cell: CellPosition) -> CellPosition {
    let first_if_past = |place: usize, count: usize| if place < count { place } else { FIRST_GRID_PLACE };
    CellPosition {
        row: first_if_past(cell.row, definition.rows),
        column: first_if_past(cell.column, definition.columns),
    }
}

/// A palette drawn at random for a character whose palettes are `palettes`, one bit each: each as
/// likely, whichever picks have them; the first palette when there is none. Callers that keep
/// clear of taken palettes give the free ones alone, as Ikemen-GO draws among the palettes not on
/// screen.
pub(crate) fn random_palette(palettes: u32, random: &mut Random) -> u8 {
    let count = palettes.count_ones();
    if count == 0 {
        return FIRST_PALETTE;
    }
    let drawn = random.new_int(0, count as i32 - 1) as u32;
    // Drop the lowest palettes one at a time, up to the one drawn.
    let mut left = palettes;
    for _ in 0..drawn {
        left &= left - 1;
    }
    left.trailing_zeros() as u8
}

/// The event that plays the `random.move.snd` of the layout of `layout_side`, if it has one. With
/// `random.move.snd.cancel` it starts again: see [`SelectScreenEvent::RestartSound`].
fn random_move_sound(definition: &SelectScreenDefinition, layout_side: usize) -> Option<SelectScreenEvent> {
    let sound = definition.players[layout_side].random_move_sound?;
    Some(if definition.random_move_sound_cancels {
        SelectScreenEvent::RestartSound(sound)
    } else {
        SelectScreenEvent::PlaySound(sound)
    })
}

/// What two people's input reads as together: every button either holds, pressed or let go.
fn either_input(first: PlayerInput, second: PlayerInput) -> PlayerInput {
    PlayerInput {
        held: first.held.union(second.held),
        pressed: first.pressed.union(second.pressed),
        released: first.released.union(second.released),
    }
}
