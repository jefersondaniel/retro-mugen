//! [`StageScene`]: what a fight shows on its stage once its match is over.

use mugen_expressions::cell;

use crate::{FightData, FightPauses, FightState};

/// The states the continue screen asks of its side, the first its character has: `Continue?`'s,
/// which the stock common states play as a dizzy animation, then the dizzy state itself. Follows
/// Ikemen-GO's default motif.
const CONTINUE_STATES: [i32; 2] = [5500, 5300];
/// The win pose's state, which the win screen and a survived survival ask of their side.
/// Follows Ikemen-GO's default motif.
const WIN_POSE_STATES: [i32; 1] = [180];
/// The draw pose's state, then the lose pose's, the first its character has, which survival's
/// results ask of a side that didn't survive. Follows Ikemen-GO's default motif.
const LOST_SURVIVAL_STATES: [i32; 2] = [175, 170];

/// Which scene plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StageSceneKind {
    /// Arcade mode's continue screen, after a lost match.
    Continue,
    /// Arcade mode's win screen, after its last match, for a character without an ending.
    WinPose,
    /// Survival's results, once its run is over: a win pose when it `survived` the rounds the
    /// motif asks for, else a lose pose.
    SurvivalResults { survived: bool },
}

/// A fight's match is over, and the stage shows one scene for `side`, its players in the
/// scene's state, with nobody to fight. The round's timer and rules stop, and the stage shows
/// dimmed, without the bars.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StageScene {
    pub side: usize,
    pub kind: StageSceneKind,
}

impl StageSceneKind {
    /// The states the scene asks of its side's players, in the order they are tried.
    fn states(self) -> &'static [i32] {
        match self {
            StageSceneKind::Continue => &CONTINUE_STATES,
            StageSceneKind::WinPose | StageSceneKind::SurvivalResults { survived: true } => &WIN_POSE_STATES,
            StageSceneKind::SurvivalResults { survived: false } => &LOST_SURVIVAL_STATES,
        }
    }
}

impl FightState {
    /// Starts `scene`. It only changes states.
    ///
    /// Follows Ikemen-GO: each root player of the scene's side goes, with the ordinary change of
    /// state, in its own states, to the first of the scene's states it has; one with none of them
    /// stays as it is. Where they stand, which way they face, their life, their variables and
    /// their helpers are kept, and the camera stays where it is. Every root player of the other
    /// side, which the scene gives no state, is taken out with what it made: its helpers, its
    /// projectiles and their after-images. Ikemen-GO's own states for the continue screen's
    /// answers are left out.
    pub fn begin_stage_scene(&mut self, data: FightData, scene: StageScene) {
        for slot in self.players.helper_slots() {
            let player = &mut self.players[slot];
            if player.in_use && player.side != scene.side {
                self.after_images.release_owned_by(player);
                player.in_use = false;
            }
        }
        self.players.freed();
        let states = scene.kind.states();
        for slot in 0..self.players.root_count() {
            if self.players[slot].side == scene.side {
                self.enter_scene_state(&data, slot, states);
                continue;
            }
            let player = &mut self.players[slot];
            self.after_images.release_owned_by(player);
            player.projectiles.clear();
            player.in_use = false;
        }
        self.end_round_for_scene(scene);
    }

    /// The root player in `slot`, when it is in the fight, goes to the first of `states` its
    /// character has, back in its own states, as any change of state moves it: only its number,
    /// its previous one and `Time` now, and what the state's `[Statedef]` says once it runs.
    fn enter_scene_state(&mut self, data: &FightData, slot: usize, states: &[i32]) {
        let player = &mut self.players[slot];
        if !player.in_use {
            return;
        }
        let own_states = &data.characters.get(player.character).states;
        let Some((number, index)) = states
            .iter()
            .find_map(|&number| own_states.index_of(number).map(|index| (number, index)))
        else {
            return;
        };
        player.state_owner = player.character;
        player.cells[cell::PREVIOUS_STATE_NUMBER] = player.cells[cell::STATE_NUMBER];
        player.cells[cell::STATE_NUMBER] = number;
        player.cells[cell::TIME] = 0;
        player.cells[cell::STATE_TICKS] = 0;
        player.state_index = Some(index);
    }

    /// The round stops for the scene: no fade, pause, spark, explod or announcement is left.
    fn end_round_for_scene(&mut self, scene: StageScene) {
        self.round.fade = None;
        self.round.bars = None;
        self.pauses = FightPauses::default();
        self.game_animations.clear();
        self.explods.clear();
        self.announcements.clear();
        self.stage_scene = Some(scene);
    }
}

/// Which scene, then whether survival was survived.
impl crate::StateDigest for StageSceneKind {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::Continue => hasher.write_word(0),
            Self::WinPose => hasher.write_word(1),
            Self::SurvivalResults { survived } => {
                hasher.write_word(2);
                crate::StateDigest::digest_into(survived, hasher);
            }
        }
    }
}
crate::digest_fields!(StageScene { side, kind });
