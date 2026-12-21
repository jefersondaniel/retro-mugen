//! What a fight answers when state code asks: the [`TriggerSource`] of a tick.

use mugen_expressions::cell;
use mugen_expressions::{
    Axis, MoveType, NameOwner, PlayerIndex, ProjectileContact as ProjectileContactTrigger, Redirection, ScreenAxis,
    StageKey, StoredValue, Trigger, TriggerSource, Unit, Value,
};

use mugen_geometry::GameVector;

use crate::being_hit::KNOCKED_OUT_STATE;
use crate::explod::EVERY_EXPLOD;
use crate::fight_tick::FightWorld;
use crate::hit_controllers::EVERY_TARGET;
use crate::opponent::{behind_extra_distance, ordering_distance};
use crate::projectile::{ProjectileContact, ProjectileContactKind};
use crate::team::teammate_number;

/// The highest number `Random` answers with; the lowest is 0.
const HIGHEST_RANDOM: i32 = 999;
/// `ProjContactTime` and the like when there has been no such thing.
const NEVER: i32 = -1;
/// What `Const240p`, `Const480p` and `Const720p` are written for.
pub(crate) const WIDTH_OF_240P: f64 = 320.0;
const WIDTH_OF_480P: f64 = 640.0;
const WIDTH_OF_720P: f64 = 1280.0;
/// Where `P4Name`'s player is among the enemies when the player has no `P2`: second.
const SECOND: usize = 1;
/// Where `P4Name`'s player is among the enemies other than the player's `P2`: first.
const FIRST: usize = 0;

fn float(value: f64) -> StoredValue {
    StoredValue::Float(value)
}

fn int(value: i32) -> StoredValue {
    StoredValue::Int(value)
}

fn truth(value: bool) -> StoredValue {
    StoredValue::Int(value as i32)
}

impl FightWorld<'_> {
    /// How far `other` is from `slot`, axis to axis: along where `slot` faces for `X`, as the states
    /// it runs read it ([`distance_read_by`](Self::distance_read_by)).
    ///
    /// Older characters read a whole number of units across and a fraction up and down, as authors
    /// found: <https://w.atwiki.jp/mugencns/pages/171.html> and
    /// <https://w.atwiki.jp/mugencns/pages/175.html>. Ikemen-GO cuts both.
    fn distance_between(&self, slot: usize, other: usize, axis: Axis) -> f64 {
        let player = &self.players[slot];
        let other = &self.players[other];
        match axis {
            Axis::X => {
                let ahead = (other.position.x - player.position.x) * player.facing.sign() as f64;
                self.distance_read_by(slot, ahead)
            }
            Axis::Y => other.position.y - player.position.y,
            // The fight has no depth.
            Axis::Z => 0.0,
        }
    }

    /// `Pos Z`, in game units: the fight has no depth, so it is where the stage starts the player
    /// in depth, its `p<n>startz`, that of its root for a helper. Follows Ikemen-GO, which places
    /// every character at its `startz` across the stage's coordinates, and the documentation,
    /// which gives the `startz` to characters older than 1.0 that read it.
    fn depth_of(&self, slot: usize) -> f64 {
        let start = self.data.stage_start(self.players[slot].player_number);
        self.data.stage_scale().length_to_game(start.start_z as f64)
    }

    /// Where the left edge of the screen is, in game units.
    fn screen_left(&self) -> f64 {
        self.camera.position().x - self.camera.half_width(self.data.game_width)
    }

    /// Where the right edge of the screen is, in game units.
    fn screen_right(&self) -> f64 {
        self.camera.position().x + self.camera.half_width(self.data.game_width)
    }

    /// Whether the name `owner` picks for `slot` is `wanted`, in lower case, any case.
    fn name_matches(&self, slot: usize, owner: NameOwner, wanted: &str) -> bool {
        let character = self.character_of(slot);
        let name = match owner {
            NameOwner::Player => Some(character.name.as_str()),
            NameOwner::Author => Some(character.author.as_str()),
            NameOwner::Opponent => self
                .opponent_of(slot)
                .map(|opponent| self.character_of(opponent).name.as_str()),
            NameOwner::Partner => self
                .teammate_of(slot)
                .map(|teammate| self.character_of(teammate).name.as_str()),
            NameOwner::OpponentPartner => self
                .other_opponent_of(slot)
                .map(|other| self.character_of(other).name.as_str()),
        };
        name.is_some_and(|name| name.eq_ignore_ascii_case(wanted))
    }

    /// The slot of the root player numbered `player_number`, if one fights.
    fn root_numbered(&self, player_number: usize) -> Option<usize> {
        self.players
            .roots()
            .iter()
            .position(|root| root.player_number == player_number)
    }

    /// Whom `P3Name` names for `slot`: its root's teammate, P3 for P1 and P1 for P3, P4 for P2 and
    /// P2 for P4.
    fn teammate_of(&self, slot: usize) -> Option<usize> {
        self.root_numbered(teammate_number(self.players[slot].player_number))
    }

    /// Whom `P4Name` names for `slot`: its secondary opponent, if present, and never its `P2`.
    /// Follows Ikemen-GO: of the other side's players that fight as players do, helpers of the
    /// `player` type too, but those lying knocked out, the nearest after `P2`; one behind `slot`
    /// counts as [`behind_extra_distance`] further. `P2` is chosen by rules of its own, so it is
    /// left out and the nearest of the others named; with no `P2`, the second nearest.
    fn other_opponent_of(&self, slot: usize) -> Option<usize> {
        let behind = behind_extra_distance(self.data.game_width);
        let opponent_id = self.opponent_of(slot).map(|opponent| self.players[opponent].id());
        let rank = if opponent_id.is_some() { FIRST } else { SECOND };
        self.nth_nearest_enemy(slot, rank, behind, |enemy| {
            let like_a_player = enemy.helper.is_none_or(|helper| helper.is_player_type());
            let lying_knocked_out = enemy.state_number() == KNOCKED_OUT_STATE && enemy.time() != 0;
            let is_opponent = opponent_id == Some(enemy.id());
            like_a_player && !lying_knocked_out && !is_opponent
        })
    }

    /// The `n`th, from 0, of the other side's players in the fight that `counts`, the nearest
    /// first along x from `slot`, one behind it `behind` further, the lower `ID` first when as
    /// near. Follows Ikemen-GO.
    fn nth_nearest_enemy(
        &self,
        slot: usize,
        n: usize,
        behind: f64,
        counts: impl Fn(&crate::Player) -> bool,
    ) -> Option<usize> {
        let player = &self.players[slot];
        let mut found = [(0.0, 0, 0); crate::MOST_PLAYER_SLOTS];
        let mut count = 0;
        for other in 0..self.players.reach() {
            let enemy = &self.players[other];
            if !enemy.in_use || enemy.side == player.side || !counts(enemy) {
                continue;
            }
            let ahead = (enemy.position.x - player.position.x) * player.facing.sign() as f64;
            found[count] = (ordering_distance(ahead, behind), enemy.id(), other);
            count += 1;
        }
        let found = &mut found[..count];
        found.sort_unstable_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
        found.get(n).map(|(_, _, other)| *other)
    }

    /// `partner(n)`: the `n`th of the root players of `slot`'s side other than itself and its
    /// root, in the order of their player numbers.
    fn partner_of(&self, slot: usize, n: usize) -> Option<usize> {
        let side = self.players[slot].side;
        let root = self.players.root_slot_of(slot);
        (0..self.players.root_count())
            .filter(|other| {
                let player = &self.players[*other];
                player.in_use && player.side == side && *other != slot && *other != root
            })
            .nth(n)
    }

    /// `enemy(n)`: the `n`th of the other side's root players, knocked out or not, in the order of
    /// their player numbers.
    fn enemy_of(&self, slot: usize, n: usize) -> Option<usize> {
        let side = self.players[slot].side;
        (0..self.players.root_count())
            .filter(|other| {
                let player = &self.players[*other];
                player.in_use && player.side != side
            })
            .nth(n)
    }

    /// `enemynear(n)`: the `n`th-nearest opponent of `slot`. Follows Ikemen-GO: of the other
    /// side's root players, knocked out or not, by how far they are along x, the lower `ID` first
    /// when as near; past the last, nobody.
    fn near_enemy_of(&self, slot: usize, n: usize) -> Option<usize> {
        self.nth_nearest_enemy(slot, n, 0.0, |enemy| enemy.helper.is_none())
    }

    /// Where a position on the stage, in game units, is on the screen, measured as on the stage:
    /// from the screen's top left corner, at the scale of the stage. Follows Ikemen-GO.
    fn on_screen_unscaled(&self, position: GameVector) -> GameVector {
        let scale = self.camera_view().scale as f64;
        let on_screen = self.on_screen(position);
        GameVector::new(on_screen.x / scale, on_screen.y / scale)
    }

    /// Whether the stage's `[Info]` `key` is `wanted`, in lower case, any case.
    fn stage_text_matches(&self, key: StageKey, wanted: &str) -> bool {
        let stage = self.data.stage;
        let value = match key {
            StageKey::Name => &stage.name,
            StageKey::DisplayName => &stage.display_name,
            StageKey::Author => &stage.author,
        };
        value.eq_ignore_ascii_case(wanted)
    }
}

/// Whether what a player's projectiles last did is `contact`, by the projectile `id`, or any for 0.
fn contact_matches(record: ProjectileContact, contact: ProjectileContactTrigger, id: i32) -> bool {
    let kind_matches = matches!(
        (record.kind, contact),
        (
            Some(ProjectileContactKind::Hit),
            ProjectileContactTrigger::Hit | ProjectileContactTrigger::Either
        ) | (
            Some(ProjectileContactKind::Guarded),
            ProjectileContactTrigger::Guarded | ProjectileContactTrigger::Either
        )
    );
    kind_matches && (id == 0 || id == record.id)
}

impl TriggerSource for FightWorld<'_> {
    #[inline(always)]
    fn cells(&self, player: PlayerIndex) -> &[i32] {
        &self.players[player].cells
    }

    fn read(&mut self, target: PlayerIndex, trigger: &Trigger, argument: Value) -> StoredValue {
        let player = &self.players[target];
        let character = self.character_of(target);
        let scale = self.scale_of(target);
        let camera = self.camera.position();
        match *trigger {
            Trigger::Random => int(self.random.new_int(0, HIGHEST_RANDOM)),
            Trigger::FloatVariable => match player.float_variables.get(argument.to_int() as usize) {
                Some(value) => float(*value as f64),
                None => StoredValue::Bottom,
            },
            Trigger::SystemFloatVariable => match player.system_float_variables.get(argument.to_int() as usize) {
                Some(value) => float(*value as f64),
                None => StoredValue::Bottom,
            },
            Trigger::Position(Axis::X) => float(player.position.x - camera.x),
            Trigger::Position(Axis::Y) => float(player.position.y),
            Trigger::Velocity(Axis::X) => float(player.velocity.x * player.facing.sign() as f64),
            Trigger::Velocity(Axis::Y) => float(player.velocity.y),
            Trigger::Position(Axis::Z) => float(self.depth_of(target)),
            Trigger::Velocity(Axis::Z) => float(0.0),
            // Follows Ikemen-GO: from the screen's left and top, as far as on the stage.
            Trigger::ScreenPosition(axis) => {
                let on_screen = self.on_screen_unscaled(player.position);
                float(match axis {
                    ScreenAxis::X => on_screen.x,
                    ScreenAxis::Y => on_screen.y,
                })
            }
            Trigger::CameraPosition(ScreenAxis::X) => float(camera.x),
            // Follows Ikemen-GO: the camera's height, with what the stage's top cut off or left
            // over on the screen.
            Trigger::CameraPosition(ScreenAxis::Y) => float(camera.y - self.data.player_space.top),
            Trigger::CameraZoom => float(self.camera.zoom as f64),
            Trigger::OpponentDistance(axis) | Trigger::OpponentBodyDistance(axis) => {
                let Some(opponent) = self.opponent_of(target) else {
                    return StoredValue::Bottom;
                };
                match (trigger, axis) {
                    (Trigger::OpponentBodyDistance(_), Axis::X) => float(self.body_distance_x_to(target, opponent)),
                    _ => float(self.distance_between(target, opponent, axis)),
                }
            }
            Trigger::ParentDistance(axis) => match self.parent_of(target) {
                Some(parent) => float(self.distance_between(target, parent, axis)),
                None => StoredValue::Bottom,
            },
            Trigger::RootDistance(axis) => match self.root_of(target) {
                Some(root) => float(self.distance_between(target, root, axis)),
                None => StoredValue::Bottom,
            },
            Trigger::FrontEdgeDistance => float(self.edge_distance(target, false, true)),
            Trigger::BackEdgeDistance => float(self.edge_distance(target, false, false)),
            Trigger::FrontEdgeBodyDistance => float(self.edge_distance(target, true, true)),
            Trigger::BackEdgeBodyDistance => float(self.edge_distance(target, true, false)),
            Trigger::LeftEdge => float(self.screen_left()),
            Trigger::RightEdge => float(self.screen_right()),
            Trigger::BackEdge if player.facing.is_left() => float(self.screen_right()),
            Trigger::BackEdge => float(self.screen_left()),
            Trigger::FrontEdge if player.facing.is_left() => float(self.screen_left()),
            Trigger::FrontEdge => float(self.screen_right()),
            // Follows Ikemen-GO: where the screen's top is on the stage, `Pos Y` less `ScreenPos Y`,
            // and its bottom the screen's height on the stage below it.
            Trigger::TopEdge | Trigger::BottomEdge => {
                let top = -self.on_screen_unscaled(GameVector::ZERO).y;
                if matches!(*trigger, Trigger::TopEdge) {
                    float(top)
                } else {
                    let scale = self.camera_view().scale as f64;
                    float(top + self.data.game_height as f64 / scale)
                }
            }
            // What the camera shows, at its zoom, and the screen, whatever it is.
            Trigger::GameWidth => float(self.data.game_width as f64 / self.camera.zoom as f64),
            Trigger::GameHeight => float(self.data.game_height as f64 / self.camera.zoom as f64),
            Trigger::ScreenWidth => float(self.data.game_width as f64),
            Trigger::ScreenHeight => float(self.data.game_height as f64),
            Trigger::Const240p => float(argument.to_float() as f64 * self.data.game_width as f64 / WIDTH_OF_240P),
            Trigger::Const480p => float(argument.to_float() as f64 * self.data.game_width as f64 / WIDTH_OF_480P),
            Trigger::Const720p => float(argument.to_float() as f64 * self.data.game_width as f64 / WIDTH_OF_720P),
            Trigger::Const(key) => {
                // A helper's size can differ from its character's.
                let value = player
                    .size
                    .constant(key)
                    .unwrap_or_else(|| character.constants.value(key));
                let info = key.info();
                if info.unit != Unit::None {
                    float(value as f64 * scale)
                } else if info.is_float {
                    float(value as f64)
                } else {
                    int(value as i32)
                }
            }
            Trigger::HitVariable(key) => {
                let is_bound = self.holder_of_target(target).is_some();
                player.get_hit.value(key, is_bound)
            }
            // As the player faces, which `GetHitVar(xvel)` isn't.
            Trigger::HitVelocity(Axis::X) => float(player.get_hit.velocity.x * player.facing.sign() as f64),
            Trigger::HitVelocity(Axis::Y) => float(player.get_hit.velocity.y),
            // The fight has no depth, so no hit pushes along it.
            Trigger::HitVelocity(Axis::Z) => float(0.0),
            Trigger::AnimationElement { element, time } => {
                let animation = self.animation_of(target);
                int(player
                    .animation
                    .element_time(animation, element)
                    .is_some_and(|elapsed| time.contains(elapsed)) as i32)
            }
            Trigger::AnimationElementTime => {
                let animation = self.animation_of(target);
                match player.animation.element_time(animation, argument.to_int()) {
                    Some(elapsed) => int(elapsed),
                    None => StoredValue::Bottom,
                }
            }
            Trigger::AnimationElementNumber => {
                let animation = self.animation_of(target);
                match player.animation.element_number_at(animation, argument.to_int()) {
                    Some(number) => int(number),
                    None => StoredValue::Bottom,
                }
            }
            // The docs: SelfAnimExist always checks the player's own animation data.
            Trigger::SelfAnimationExists => truth(character.animations.index_of(argument.to_int()).is_some()),
            // Follows Ikemen-GO: among the actions of the character whose action it plays, so in
            // a custom state that plays its attacker's actions, the attacker's.
            Trigger::AnimationExists => truth(
                self.data.characters[player.animation_owner]
                    .animations
                    .index_of(argument.to_int())
                    .is_some(),
            ),
            // Follows Ikemen-GO: what the last tick's look for hits found.
            Trigger::InGuardDistance => truth(player.in_guard_distance),
            Trigger::TimeModulo { divisor, remainder } => truth(remainder.contains(player.time() % divisor)),
            // Without an argument, `-1`, every target.
            Trigger::TargetCount => int(self.targets_with_hit_id(target, argument.to_int()).count() as i32),
            Trigger::ProjectileCountById => {
                if argument.is_bottom() {
                    return StoredValue::Bottom;
                }
                let id = argument.to_int().max(0);
                int(player
                    .projectiles
                    .iter()
                    .filter(|projectile| projectile.is_live() && projectile.id == id)
                    .count() as i32)
            }
            // Without an argument, `-1`, every explod.
            Trigger::ExplodCount => int(self.explod_count(target, argument.to_int().max(EVERY_EXPLOD)) as i32),
            // Any for none, 0 or less, as 1.1's documentation says.
            Trigger::HelperCount => {
                let id = if argument.is_bottom() {
                    0
                } else {
                    argument.to_int().max(0)
                };
                int(self.family_helpers(target, id).count() as i32)
            }
            Trigger::IsHelper => truth(player.helper.is_some()),
            Trigger::IsHelperWithId => truth(player.helper.is_some_and(|helper| helper.id == argument.to_int())),
            Trigger::PlayerIdExists => truth(self.player_with_id(argument.to_int()).is_some()),
            Trigger::ProjectileContact {
                contact,
                id,
                expected,
                time,
            } => {
                let record = player.projectile_contact;
                let matches = contact_matches(record, contact, id) && time.contains(record.time);
                truth(matches == expected)
            }
            Trigger::ProjectileContactTime(contact) => {
                if argument.is_bottom() {
                    return StoredValue::Bottom;
                }
                let record = player.projectile_contact;
                int(if contact_matches(record, contact, argument.to_int().max(0)) {
                    record.time
                } else {
                    NEVER
                })
            }
            Trigger::ProjectileCancelTime => {
                if argument.is_bottom() {
                    return StoredValue::Bottom;
                }
                let record = player.projectile_contact;
                let id = argument.to_int().max(0);
                let cancelled = record.kind == Some(ProjectileContactKind::Cancelled) && (id == 0 || id == record.id);
                int(if cancelled { record.time } else { NEVER })
            }
            // Only while attacking, with the attack's state letters as its attacker was in when it
            // touched.
            Trigger::HitDefinitionAttribute { attributes, negated } => {
                let matches = player.move_type() == MoveType::Attack
                    && player
                        .attack
                        .definition
                        .is_some_and(|definition| definition.attributes.shares_with(attributes));
                truth(matches != negated)
            }
            Trigger::TeamMode { value, negated } => truth((self.data.teams.mode_of(player.side) == value) != negated),
            _ => int(0),
        }
    }

    fn text_matches(&self, target: PlayerIndex, trigger: &Trigger, text: &str) -> bool {
        match *trigger {
            Trigger::Name { owner, negated, .. } => self.name_matches(target, owner, text) != negated,
            Trigger::StageVariable { key, negated, .. } => self.stage_text_matches(key, text) != negated,
            _ => false,
        }
    }

    #[inline(always)]
    fn opponent(&self, player: PlayerIndex) -> Option<PlayerIndex> {
        self.opponent_of(player)
    }

    /// Follows Ikemen-GO, which finds a command by its name in the list of the character whose
    /// state code runs: the redirected player's progress on that list, which it steps as it
    /// steps every root player's, whatever list it shows itself. So a character's own -2 reads
    /// its helper's commands by its own list, even in another's states. `recovery` is read by
    /// the redirected player's own list, as Ikemen-GO reads it.
    #[inline]
    fn redirected_command(&self, home: PlayerIndex, target: PlayerIndex, index: u16) -> i32 {
        let read = match self.working_code {
            Some(code) if code.player == home => code.character,
            // Nothing evaluates state code outside a walk; the state it is in, if anything did.
            _ => self.players[home].state_owner,
        };
        let target = &self.players[target];
        target.commands.time_of(read, target.character, usize::from(index))
    }

    fn redirect(&self, from: PlayerIndex, redirection: Redirection, argument: Option<i32>) -> Option<PlayerIndex> {
        // Follows Ikemen-GO: a negative enemy or near enemy is nobody, and a negative partner is
        // the first.
        let nth = argument.unwrap_or(0);
        match redirection {
            Redirection::Enemy => self.enemy_of(from, usize::try_from(nth).ok()?),
            Redirection::EnemyNear => self.near_enemy_of(from, usize::try_from(nth).ok()?),
            Redirection::Partner => self.partner_of(from, nth.max(0) as usize),
            Redirection::PlayerId => self.player_with_id(argument?),
            Redirection::Target => self.targets_with_hit_id(from, argument.unwrap_or(EVERY_TARGET)).next(),
            Redirection::Parent => self.parent_of(from),
            Redirection::Root => self.root_of(from),
            Redirection::Helper => self.first_family_helper(from, argument.unwrap_or(0).max(0)),
        }
    }

    #[inline(always)]
    fn scale(&self, player: PlayerIndex) -> f64 {
        self.running_scale(player)
    }

    fn set_variable(&mut self, player: PlayerIndex, index: usize, value: i32) {
        self.players[player].cells[cell::FIRST_VARIABLE + index] = value;
    }

    fn set_float_variable(&mut self, player: PlayerIndex, index: usize, value: f32) {
        self.players[player].float_variables[index] = value;
    }
}
