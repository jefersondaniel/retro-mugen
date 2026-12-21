//! [`PlayerLook`]: what a player shows on the output, worked out from plain values.
//!
//! Only what draws it reads this: nothing here goes back into a tick, so what the
//! output's size does to it can't make peers differ.

use mugen_animations::{AnimationFrame, Flip};
use mugen_characters::CharacterData;
use mugen_geometry::{GameVector, IVec2, Vec2};
use mugen_sprites::{Blending, Color, SpriteId, FULL_WEIGHT};
use mugen_stages::{CameraView, PlayerSpace, StageDefinition};
use mugen_states::Shadow;

use crate::hit_definition::REFERENCE_GAME_WIDTH;
use crate::{Facing, PaletteColors, Player, FULL_CHANNEL};

/// A sprite placed on the output.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpritePlacement {
    /// Where the sprite's axis goes, in output pixels.
    pub position: Vec2,
    /// Output pixels per sprite pixel.
    pub scale: Vec2,
    pub flip: Flip,
    /// In degrees.
    pub angle: f32,
    pub blending: Blending,
    /// How far it is turned in depth after `angle`, in degrees: about its upright axis (`y`), then
    /// its horizontal one (`x`), turning towards the viewer as `yangle` and `xangle` do. Zero draws
    /// it flat. How they turn with the sprite's mirroring is [`turned`](Self::turned)'s to say.
    pub depth_angles: Vec2,
    /// How far each point moves right per pixel below the axis, scaled and flipped but not yet
    /// turned: what leans a shadow on a stage with an `xshear`. Zero for anything else.
    pub shear: f32,
    /// What scales it after all its turns, about where its axis lands: what mirrors a shadow or a
    /// reflection on the floor and flattens a shadow, only once it is turned. One for
    /// anything else.
    pub scale_after_turn: Vec2,
}

impl SpritePlacement {
    /// `frame` with its axis at `axis` on the output, `scale` output pixels per unit of its
    /// file, turned as `turn` says: a turned frame's offset, flip and angle turn with it.
    pub fn of_frame(frame: &AnimationFrame, axis: Vec2, scale: Vec2, turn: Flip) -> Self {
        let sign = |turned: bool| if turned { -1.0 } else { 1.0 };
        let signs = Vec2::new(sign(turn.horizontal), sign(turn.vertical));
        Self {
            position: axis + frame.offset * scale * signs,
            scale: scale * frame.scale,
            flip: frame.flip.combined(turn),
            angle: frame.angle * signs.x * signs.y,
            blending: frame.blending,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        }
    }

    /// The same placement drawn by its scale, flip and angle alone, when they can draw it: when
    /// it isn't sheared or turned in depth, and what scales it after its turn scales both ways
    /// alike or comes after no turn. `None` when only its corners, placed one by one, can.
    pub fn as_flat_sprite(&self) -> Option<Self> {
        let after = self.scale_after_turn;
        let alike = after.x.abs() == after.y.abs();
        if self.shear != 0.0 || self.depth_angles != Vec2::ZERO || !(alike || self.angle == 0.0) {
            return None;
        }
        let mirrored = Flip {
            horizontal: after.x < 0.0,
            vertical: after.y < 0.0,
        };
        Some(Self {
            scale: self.scale * after.abs(),
            flip: self.flip.combined(mirrored),
            // Mirrored once after its turn, it turns the other way.
            angle: if mirrored.horizontal != mirrored.vertical {
                -self.angle
            } else {
                self.angle
            },
            scale_after_turn: Vec2::ONE,
            ..*self
        })
    }

    /// The same placement turned by what draws it: by `angle` about its axis and by
    /// `axis_angles` (`xangle`, `yangle`) in depth, mirrored as `turn` says. An explod's and a
    /// screen element's are turned this way. Mirrored once, facing left or upside down but not
    /// both, its `angle` and `yangle` turn the other way; its `xangle` never does. Follows
    /// Ikemen-GO.
    pub fn turned(self, angle: f32, axis_angles: Vec2, turn: Flip) -> Self {
        let sign = if turn.horizontal != turn.vertical { -1.0 } else { 1.0 };
        Self {
            angle: self.angle + angle * sign,
            depth_angles: self.depth_angles + Vec2::new(axis_angles.x, axis_angles.y * sign),
            ..self
        }
    }
}

/// A sprite, and where it goes on the output.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpriteLook {
    pub sprite: SpriteId,
    pub placement: SpritePlacement,
}

/// What a player shows now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlayerLook {
    pub sprite: SpriteId,
    pub body: SpritePlacement,
    /// The sprite mirrored on the floor, in the stage's shadow colour. `None` when it can't be
    /// seen.
    pub shadow: Option<CastShadow>,
    /// The sprite mirrored on the floor, in its colours. `None` when it can't be seen.
    pub reflection: Option<SpritePlacement>,
    /// How much of its colours the reflection is drawn with, out of [`FULL_WEIGHT`]: the stage's
    /// intensity for a subtractive body, whose subtraction has no weights to scale, and all of
    /// them otherwise, as its blending already weighs them.
    pub reflection_color_weight: u16,
}

impl PlayerLook {
    /// Where everything goes for `player`, a `character`, on `stage` as `view` sees it, zoomed with it. What it
    /// shows is from the character whose action it plays, `animation_owner`, its own unless a
    /// state played another's: KFM's throw shows the thrown player in KFM's action.
    pub fn new(
        player: &Player,
        character: &CharacterData,
        animation_owner: &CharacterData,
        stage: &StageDefinition,
        view: &CameraView,
        space: &PlayerSpace,
    ) -> Self {
        let frame = player
            .animation
            .frame(animation_owner.animations.at(player.animation_index));
        let shown_at = player.position + player.draw_offset + shake_offset(player, space.game_width);
        let mut body = SpritePlacement::of_frame(
            &frame,
            space.to_output(shown_at, view),
            player.size.scale * character.local_scale_in(space.game_width).factor() * view.scale,
            facing_turn(player.facing),
        );
        let drawing = player.drawing;
        if let Some(blending) = drawing.blending {
            body.blending = blending;
        }
        if drawing.turned {
            body.scale *= drawing.scale;
            // Counter-clockwise for a player facing right, mirrored for one facing left, as a
            // frame's own angle is, and added to it: the frame is turned from the player's turn.
            body.angle += drawing.angle * player.facing.sign();
        }
        let mirror = floor_mirror(character, player.size.shadow_offset, view, space);
        Self {
            sprite: frame.sprite,
            // A player is never turned upside down: only its frames can be.
            shadow: shadow_on(
                mirror,
                &body,
                stage,
                space,
                player.position.y as f32,
                Shadow::StageColor,
            ),
            reflection: reflection(&body, stage.reflection_intensity, mirror),
            reflection_color_weight: reflection_color_weight(&body, stage.reflection_intensity),
            body,
        }
    }

    /// The colours the reflection is drawn with, from the body's `colors`: scaled by
    /// [`reflection_color_weight`](Self::reflection_color_weight).
    pub fn reflection_colors(&self, colors: PaletteColors) -> PaletteColors {
        let share = i32::from(self.reflection_color_weight) * FULL_CHANNEL / i32::from(FULL_WEIGHT);
        colors.multiplied([share; 3])
    }
}

/// Output pixels per pixel of `character`'s sprites: its `xscale` and `yscale` in a game
/// `game_width` wide.
pub fn character_scale(character: &CharacterData, game_width: u32) -> Vec2 {
    character.size.scale * character.local_scale_in(game_width).factor()
}

/// How what faces `facing` is turned from how its sprites are drawn.
pub(crate) fn facing_turn(facing: Facing) -> Flip {
    Flip {
        horizontal: facing.is_left(),
        vertical: false,
    }
}

/// Where a shadow and a reflection are mirrored on the output, and how far down they then go.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FloorMirror {
    /// Where the floor is drawn, in output pixels: what is on it is mirrored about it.
    line: f32,
    /// How far below where it is mirrored to it is drawn, in output pixels: a character's
    /// `shadowoffset`, which the stage's `yscale` doesn't flatten.
    drop: f32,
}

/// Where `character`'s shadow and reflection are mirrored on the output as `view` sees the
/// floor, and how far down its `shadowoffset`, in its own units, moves both after that.
/// Follows Ikemen-GO.
fn floor_mirror(character: &CharacterData, shadow_offset: f32, view: &CameraView, space: &PlayerSpace) -> FloorMirror {
    FloorMirror {
        drop: shadow_offset * character.local_scale_in(space.game_width).factor() * view.scale,
        ..mirror_without_offset(view, space)
    }
}

/// Where a shadow or a reflection is mirrored on the output, with nothing moving it down.
fn mirror_without_offset(view: &CameraView, space: &PlayerSpace) -> FloorMirror {
    FloorMirror {
        line: space.to_output(GameVector::ZERO, view).y,
        drop: 0.0,
    }
}

/// A shadow on the floor, drawn twice, as Ikemen-GO draws it: once darkening what is under it by
/// the stage's intensity, then once subtracting its colour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CastShadow {
    /// Where it lies drawn in [`color`](Self::color) over what is under it, keeping what the
    /// stage's intensity leaves of that. `None` where it darkens nothing.
    pub darkening: Option<SpritePlacement>,
    /// Where it lies subtracting [`color`](Self::color) from what is under it. `None` for a black
    /// shadow, which subtracts nothing.
    pub subtracting: Option<SpritePlacement>,
    /// What both draw it in, wherever its body isn't see-through.
    pub color: Color,
}

/// The shadow `body` casts as `cast` says, for what a player makes, like a projectile or an
/// explod: `height` game units above the floor (negative up). `None` where nothing of it is
/// drawn. It lies on the floor as a player's does ([`shadow_on`]), but with no `shadowoffset`,
/// which only a player's has. Whose sprites its body shows, its character's or the fight's own,
/// doesn't change it. Follows Ikemen-GO.
pub fn shadow_of(
    body: &SpritePlacement,
    stage: &StageDefinition,
    view: &CameraView,
    space: &PlayerSpace,
    height: f64,
    cast: Shadow,
) -> Option<CastShadow> {
    shadow_on(
        mirror_without_offset(view, space),
        body,
        stage,
        space,
        height as f32,
        cast,
    )
}

/// The shadow `body` casts as `cast` says on the floor `mirror` says, `height` game units above
/// it. `None` where nothing of it is drawn.
///
/// It is the body mirrored about the floor and flattened by the stage's `yscale`, then moved down
/// by the `drop` of `mirror`, which isn't flattened. The stage's `xshear` leans it, about the
/// floor. The lean is the stage's alone: a body turned upside down, by an explod's `vfacing` or by
/// its frame's own flip, casts a shadow that leans the same way on the screen as an upright one,
/// with its axis landing at the same place, as the [`shear`](SpritePlacement::shear) is taken
/// on the body as it is drawn, flipped.
///
/// Nothing is drawn at or above `fade.range`'s high level. A shadow in the stage's colour darkens
/// by the stage's intensity as much as its body hides of the screen and `fade.range` leaves of it:
/// a body that subtracts or adds all it is over casts none. One in a colour of its own darkens by
/// the stage's intensity whatever its body hides. Either is in its colour scaled by how much its
/// body hides and `fade.range` leaves, and subtracts that colour after, whatever the intensity:
/// on a stage whose shadows have no intensity, it still subtracts its colour.
///
/// Follows Ikemen-GO.
fn shadow_on(
    mirror: FloorMirror,
    body: &SpritePlacement,
    stage: &StageDefinition,
    space: &PlayerSpace,
    height: f32,
    cast: Shadow,
) -> Option<CastShadow> {
    if !cast.is_drawn() {
        return None;
    }
    let shown = shown_at_height(stage.shadow.fade_range, height, space);
    if shown <= 0.0 {
        return None;
    }
    let seen = opacity(body.blending) * shown;
    let (strength, whole_color) = match cast {
        Shadow::None => return None,
        Shadow::StageColor => (intensity_strength(stage) * seen, stage.shadow.color),
        Shadow::Color { red, green, blue } => (intensity_strength(stage), Color::new(red, green, blue)),
    };
    // Each channel's part, cut to a whole level as Ikemen-GO cuts it.
    let part = |channel: u8| (f32::from(channel) * seen) as u8;
    let color = Color::new(part(whole_color.red), part(whole_color.green), part(whole_color.blue));
    let darkening = darkening_blending(strength).map(|blending| on_floor(body, stage, mirror, blending));
    let subtracting = (color != Color::BLACK).then(|| on_floor(body, stage, mirror, Blending::Subtract));
    (darkening.is_some() || subtracting.is_some()).then_some(CastShadow {
        darkening,
        subtracting,
        color,
    })
}

/// How far from its position a player is drawn while it shakes from a hit: a unit of a game 320
/// wide back from where it faces, on the odd ticks of its state. What its after-image records
/// isn't moved. Follows Ikemen-GO.
fn shake_offset(player: &Player, game_width: u32) -> GameVector {
    if player.get_hit.shake_time > 0 && player.time() % 2 != 0 {
        let unit = f64::from(game_width) / REFERENCE_GAME_WIDTH;
        GameVector::new(-f64::from(player.facing.sign()) * unit, 0.0)
    } else {
        GameVector::ZERO
    }
}

/// How much of what is behind it `blending` hides: all of it with none, less as what is added
/// keeps more of the screen, and nothing with subtraction, which keeps it all. Follows Ikemen-GO.
fn opacity(blending: Blending) -> f32 {
    match blending {
        Blending::None => 1.0,
        Blending::Add { destination_weight, .. } => {
            1.0 - (f32::from(destination_weight) / f32::from(FULL_WEIGHT)).min(1.0)
        }
        Blending::Subtract => 0.0,
    }
}

/// How much of a shadow shows `height` game units above the floor (negative up), as the stage's
/// `fade.range` says: none at or above its high level, all of it below its middle level and in
/// between, as far as it has come down. Both levels are in the stage's coordinates. A range
/// written the wrong way round fades nothing. Follows Ikemen-GO.
fn shown_at_height(fade_range: Option<IVec2>, height: f32, space: &PlayerSpace) -> f32 {
    let Some(range) = fade_range else {
        return 1.0;
    };
    let high = space.stage_scale.length_to_game(f64::from(range.x)) as f32;
    let middle = space.stage_scale.length_to_game(f64::from(range.y)) as f32;
    if high >= middle || height >= middle {
        1.0
    } else if height <= high {
        0.0
    } else {
        (height - high) / (middle - high)
    }
}

/// The blending that draws what is drawn over the screen weighted by `source`, keeping `kept`
/// of the screen.
fn blending_that_keeps(kept: f32, source: f32) -> Blending {
    let weight = |part: f32| (part * FULL_WEIGHT as f32) as u16;
    Blending::Add {
        source_weight: weight(source),
        destination_weight: weight(kept),
    }
}

/// How much of what is under them the stage's shadows darken, out of 1: its intensity.
fn intensity_strength(stage: &StageDefinition) -> f32 {
    stage.shadow.intensity as f32 / f32::from(FULL_WEIGHT)
}

/// The blending of a shadow that darkens by `strength` out of 1: it is drawn weighted by that,
/// keeping the rest of the screen. `None` for a strength of nothing.
fn darkening_blending(strength: f32) -> Option<Blending> {
    if strength <= 0.0 {
        return None;
    }
    let strength = strength.min(1.0);
    Some(blending_that_keeps(1.0 - strength, strength))
}

/// `body` as its shadow lies on the floor `mirror` says, drawn with `blending`, as
/// [`shadow_on`] places it.
fn on_floor(
    body: &SpritePlacement,
    stage: &StageDefinition,
    mirror: FloorMirror,
    blending: Blending,
) -> SpritePlacement {
    let stage_shadow = &stage.shadow;
    let shear = stage_shadow.horizontal_shear;
    let above_floor = mirror.line - body.position.y;
    SpritePlacement {
        position: Vec2::new(
            body.position.x - shear * above_floor,
            mirror.line + above_floor * stage_shadow.vertical_scale + mirror.drop,
        ),
        blending,
        shear,
        scale_after_turn: Vec2::new(1.0, -stage_shadow.vertical_scale),
        ..*body
    }
}

/// The reflection: turned as the body is, then mirrored on the floor at its full height and moved
/// down by the `drop` of `mirror`, as the shadow is. It is added over what is behind it: what the
/// body draws, weighted by the stage's intensity, keeping what the body keeps and the rest of what
/// the intensity leaves. A subtractive body's reflection subtracts its colours scaled by the
/// intensity ([`reflection_color_weight`]). Follows Ikemen-GO.
fn reflection(body: &SpritePlacement, intensity: i32, mirror: FloorMirror) -> Option<SpritePlacement> {
    if intensity <= 0 {
        return None;
    }
    let strength = (intensity as f32 / f32::from(FULL_WEIGHT)).min(1.0);
    let weight = |weight: u16| f32::from(weight) / f32::from(FULL_WEIGHT);
    let blending = match body.blending {
        Blending::Subtract => Blending::Subtract,
        Blending::None => blending_that_keeps(1.0 - strength, strength),
        Blending::Add {
            source_weight,
            destination_weight,
        } => blending_that_keeps(
            1.0 - (1.0 - weight(destination_weight).min(1.0)) * strength,
            weight(source_weight) * strength,
        ),
    };
    Some(SpritePlacement {
        position: Vec2::new(body.position.x, 2.0 * mirror.line - body.position.y + mirror.drop),
        blending,
        scale_after_turn: Vec2::new(1.0, -1.0),
        ..*body
    })
}

/// How much of its colours a reflection of `body` at the stage's `intensity` is drawn with, out of
/// [`FULL_WEIGHT`]. Follows Ikemen-GO: a subtractive body's reflection stays subtractive, its
/// source weighed by the intensity, which here, with no weights to subtraction, scales its
/// colours; any other's blending weighs it already.
fn reflection_color_weight(body: &SpritePlacement, intensity: i32) -> u16 {
    match body.blending {
        Blending::Subtract => intensity.clamp(0, i32::from(FULL_WEIGHT)) as u16,
        Blending::None | Blending::Add { .. } => FULL_WEIGHT,
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::{AnimationFile, AnimationState};
    use mugen_characters::CharacterSize;
    use mugen_geometry::Size;
    use mugen_text::TextFile;

    use crate::player::character_draw_offset;

    use super::*;

    const ACTIONS: &str = "[Begin Action 0]\n3,4, 5,-6, 2, H\n";
    const STAGE: &str = "\
[StageInfo]
zoffset = 200
[Shadow]
intensity = 128
yscale = .5
[Camera]
startx = 10
starty = 20
";

    struct Scene {
        stage: StageDefinition,
        camera: CameraView,
        space: PlayerSpace,
    }

    fn scene(stage: &str, output: Size) -> Scene {
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(stage), mugen_text::NO_LANGUAGE);
        Scene {
            camera: mugen_stages::Camera::new(&stage.camera, stage.local_scale_in(output.width), output.width).view(),
            space: stage.player_space(output),
            stage,
        }
    }

    fn character(local_width: u32, size: CharacterSize) -> CharacterData {
        let animations = AnimationFile::from_text(&TextFile::parse(ACTIONS));
        CharacterData::standing(Size::new(local_width, 240), size, animations, 320).unwrap()
    }

    fn step_animation(player: &mut Player, character: &CharacterData) {
        player.animation.step(character.animations.at(player.animation_index));
    }

    fn player(facing: Facing) -> Player {
        let mut player = Player {
            // 70 to the left on a stage of 320, in a game of 640.
            position: GameVector::new(-140.0, 0.0),
            facing,
            animation: AnimationState::new(),
            ..Player::default()
        };
        step_animation(&mut player, &character(320, CharacterSize::default()));
        player
    }

    /// What `player` shows as a player of `character`, with its size.
    fn look(player: &Player, character: &CharacterData, scene: &Scene) -> PlayerLook {
        let mut player = player.clone();
        player.size = crate::PlayerSize::of(character);
        PlayerLook::new(&player, character, character, &scene.stage, &scene.camera, &scene.space)
    }

    /// A stage that starts zoomed in twice, read through the stage's reader.
    const ZOOMED_STAGE: &str = "\
[StageInfo]
zoffset = 200
[Shadow]
intensity = 128
yscale = .5
[Camera]
startx = 10
starty = 20
startzoom = 2
zoomin = 2
";

    #[test]
    fn a_zoomed_camera_draws_players_bigger_from_the_middle_and_the_floor() {
        let unit = scene(STAGE, Size::new(640, 480));
        let zoomed = scene(ZOOMED_STAGE, Size::new(640, 480));
        assert_eq!(zoomed.camera.scale, 2.0);
        let character = character(320, CharacterSize::default());
        let standing = player(Facing::Right);
        let flat = look(&standing, &character, &unit);
        let close = look(&standing, &character, &zoomed);
        assert_eq!(close.body.scale, flat.body.scale * 2.0);
        // Across, twice as far from the middle of the screen; down, the floor stays and the
        // camera's height counts twice.
        let middle = 320.0;
        let camera_x = unit.camera.position.x as f32;
        let floor = zoomed.space.floor_on_screen() as f32;
        let axis_x = |look: &PlayerLook| look.body.position.x - 5.0 * look.body.scale.x;
        assert_eq!(axis_x(&flat) - middle, -140.0 - camera_x);
        assert_eq!(axis_x(&close) - middle, 2.0 * (-140.0 - camera_x));
        let axis_y = |look: &PlayerLook| look.body.position.y + 6.0 * look.body.scale.y;
        assert_eq!(axis_y(&flat), floor - 40.0);
        assert_eq!(axis_y(&close), floor - 80.0);
        // The shadow is mirrored about the floor as the camera draws it.
        let shadow = darkening_of(&close).unwrap();
        assert_eq!(
            shadow.position.y,
            ((floor - 80.0) - close.body.position.y) * 0.5 + floor - 80.0
        );
    }

    #[test]
    fn a_turned_frame_turns_its_offset_flip_and_angle() {
        let frame = AnimationFrame {
            sprite: SpriteId::new(1, 0),
            offset: Vec2::new(5.0, -6.0),
            flip: Flip::default(),
            blending: Blending::None,
            scale: Vec2::new(1.0, 0.5),
            angle: 30.0,
        };
        let axis = Vec2::new(100.0, 200.0);
        let scale = Vec2::splat(2.0);
        let upright = SpritePlacement::of_frame(&frame, axis, scale, Flip::default());
        assert_eq!(upright.position, Vec2::new(110.0, 188.0));
        assert_eq!(upright.scale, Vec2::new(2.0, 1.0));
        assert_eq!(upright.angle, 30.0);
        let sideways = Flip {
            horizontal: true,
            vertical: false,
        };
        let turned = SpritePlacement::of_frame(&frame, axis, scale, sideways);
        assert_eq!(turned.position, Vec2::new(90.0, 188.0));
        assert_eq!(turned.flip, sideways);
        assert_eq!(turned.angle, -30.0);
        let both = Flip {
            horizontal: true,
            vertical: true,
        };
        let upside_down = SpritePlacement::of_frame(&frame, axis, scale, both);
        assert_eq!(upside_down.position, Vec2::new(90.0, 212.0));
        assert_eq!(upside_down.angle, 30.0, "turned twice, it turns the same way");
    }

    #[test]
    fn what_is_mirrored_once_turns_its_angle_and_yangle_the_other_way() {
        let placement = SpritePlacement {
            position: Vec2::ZERO,
            scale: Vec2::ONE,
            flip: Flip::default(),
            angle: 5.0,
            blending: Blending::None,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        let turn = |horizontal, vertical| {
            let turned = placement.turned(30.0, Vec2::new(10.0, 20.0), Flip { horizontal, vertical });
            (turned.angle, turned.depth_angles)
        };
        assert_eq!(turn(false, false), (35.0, Vec2::new(10.0, 20.0)));
        assert_eq!(turn(true, false), (-25.0, Vec2::new(10.0, -20.0)), "facing left");
        assert_eq!(turn(false, true), (-25.0, Vec2::new(10.0, -20.0)), "upside down");
        assert_eq!(turn(true, true), (35.0, Vec2::new(10.0, 20.0)), "both");
    }

    #[test]
    fn an_explod_on_the_screen_stays_where_it_is_and_one_on_the_stage_follows_the_camera() {
        use crate::{Explod, ExplodAnimations};
        use mugen_states::ExplodSpace;
        let scene = scene(STAGE, Size::new(640, 480));
        let animations = AnimationFile::from_text(&TextFile::parse(ACTIONS));
        let mut explod = Explod::of_the_fight(
            ExplodAnimations::Fight,
            0,
            GameVector::new(30.0, 40.0),
            Facing::Left,
            2.0,
        );
        explod.animation.step(animations.at(0));
        explod.space = ExplodSpace::Screen;
        let on_screen = explod.look(&animations, &scene.camera, &scene.space);
        // Facing left, it is drawn turned: its offset of 5 twice the size goes left.
        assert_eq!(on_screen.placement.position, Vec2::new(30.0 - 10.0, 40.0 - 12.0));
        assert!(!on_screen.placement.flip.horizontal, "the element's flip, turned");
        explod.space = ExplodSpace::Stage;
        let on_stage = explod.look(&animations, &scene.camera, &scene.space);
        let axis = scene.space.to_output(explod.position, &scene.camera);
        assert_eq!(on_stage.placement.position, axis + Vec2::new(-10.0, -12.0));
    }

    #[test]
    fn it_stands_on_the_floor_where_the_stage_says() {
        let scene = scene(STAGE, Size::new(640, 480));
        let look = look(
            &player(Facing::Right),
            &character(320, CharacterSize::default()),
            &scene,
        );
        assert_eq!(look.sprite, SpriteId::new(3, 4));
        // The middle of the output, 150 game units left, then the element's offset of 20 at twice
        // the size, with the camera starting at 20 and 40, what the stage says at twice the size.
        assert_eq!(look.body.position, Vec2::new(320.0 - 150.0 + 20.0 - 20.0, 360.0 - 12.0));
        assert_eq!(look.body.scale, Vec2::splat(2.0));
        assert!(look.body.flip.horizontal, "the element's flip");
    }

    #[test]
    fn looking_left_mirrors_its_offsets_and_flip() {
        let scene = scene(STAGE, Size::new(640, 480));
        let size = CharacterSize {
            draw_offset: Vec2::new(1.0, 1.0),
            ..CharacterSize::default()
        };
        let mut player = player(Facing::Left);
        let character = character(320, size);
        player.draw_offset = character_draw_offset(&character, Facing::Left, character.local_scale_in(640));
        let look = look(&player, &character, &scene);
        assert_eq!(look.body.position.x, 320.0 - 150.0 - 20.0 - 2.0);
        assert_eq!(look.body.position.y, 360.0 - 12.0 + 2.0);
        assert!(!look.body.flip.horizontal, "the element's flip, mirrored");
    }

    #[test]
    fn its_size_follows_its_own_localcoord_and_not_the_stages() {
        let scene = scene(STAGE, Size::new(1280, 960));
        let size = CharacterSize {
            scale: Vec2::new(0.5, 0.25),
            ..CharacterSize::default()
        };
        let look = look(&player(Facing::Right), &character(1280, size), &scene);
        assert_eq!(look.body.scale, Vec2::new(0.5, 0.25));
    }

    /// Where `look`'s shadow darkens the floor.
    fn darkening_of(look: &PlayerLook) -> Option<SpritePlacement> {
        look.shadow.and_then(|shadow| shadow.darkening)
    }

    #[test]
    fn its_shadow_is_mirrored_on_the_floor_and_flattened() {
        let scene = scene(STAGE, Size::new(640, 480));
        let look = look(
            &player(Facing::Right),
            &character(320, CharacterSize::default()),
            &scene,
        );
        let shadow = darkening_of(&look).unwrap();
        // The axis is 12 above the floor, so it lands 6 under it.
        assert_eq!(shadow.position, Vec2::new(look.body.position.x, 360.0 + 6.0));
        assert_eq!(shadow.scale_after_turn, Vec2::new(1.0, -0.5));
        // Not turned, it is drawn as a sprite flattened and upside down.
        let drawn = shadow.as_flat_sprite().unwrap();
        assert_eq!(drawn.scale, Vec2::new(2.0, 1.0));
        assert!(drawn.flip.vertical && drawn.flip.horizontal);
        assert_eq!(
            shadow.blending,
            Blending::Add {
                source_weight: 128,
                destination_weight: 128
            }
        );
    }

    #[test]
    fn angle_draw_adds_to_the_frames_own_angle() {
        let scene = scene(STAGE, Size::new(640, 480));
        for (facing, angle) in [(Facing::Right, 50.0), (Facing::Left, -50.0)] {
            let (player, character) = turned_player(facing, "", 30.0);
            assert_eq!(look(&player, &character, &scene).body.angle, angle, "{facing:?}");
        }
    }

    /// A player of a frame turned 20 with `AngleDraw` turning it 30, facing `facing`.
    fn turned_player(facing: Facing, frame_flip: &str, angle_draw: f32) -> (Player, CharacterData) {
        let action = format!("[Begin Action 0]\n3,4, 0,0, 2, {frame_flip}, , 1,1, 20\n");
        let animations = AnimationFile::from_text(&TextFile::parse(&action));
        let character =
            CharacterData::standing(Size::new(320, 240), CharacterSize::default(), animations, 320).unwrap();
        let mut player = player(facing);
        step_animation(&mut player, &character);
        player.drawing.turned = true;
        player.drawing.angle = angle_draw;
        player.drawing.scale = Vec2::ONE;
        (player, character)
    }

    #[test]
    fn a_frames_flips_dont_change_how_angle_draw_and_its_angle_add() {
        let scene = scene(STAGE, Size::new(640, 480));
        for frame_flip in ["", "H", "V", "HV"] {
            for (facing, angle) in [(Facing::Right, 50.0), (Facing::Left, -50.0)] {
                let (player, character) = turned_player(facing, frame_flip, 30.0);
                assert_eq!(
                    look(&player, &character, &scene).body.angle,
                    angle,
                    "{frame_flip} {facing:?}"
                );
            }
        }
    }

    #[test]
    fn an_angle_draw_of_zero_keeps_the_frames_angle() {
        let (player, character) = turned_player(Facing::Right, "", 0.0);
        assert_eq!(
            look(&player, &character, &scene(STAGE, Size::new(640, 480))).body.angle,
            20.0
        );
    }

    #[test]
    fn an_after_image_is_turned_as_its_player_was() {
        let scene = scene(STAGE, Size::new(640, 480));
        for (facing, angle) in [(Facing::Right, 50.0), (Facing::Left, -50.0)] {
            let (player, character) = turned_player(facing, "", 30.0);
            let record = crate::AfterImageRecord {
                position: player.position,
                facing: player.facing,
                animation: player.animation,
                scale: character_scale(&character, scene.space.game_width),
                drawing: player.drawing,
                ..crate::AfterImageRecord::default()
            };
            let image = record.look(&character, &scene.camera, &scene.space);
            assert_eq!(image.placement.angle, angle, "{facing:?}");
            assert_eq!(image.placement.angle, look(&player, &character, &scene).body.angle);
        }
    }

    #[test]
    fn an_after_image_is_drawn_with_the_view_of_now() {
        let character = character(320, CharacterSize::default());
        let standing = player(Facing::Right);
        // Taken with no close-up or in one, it keeps nothing of the view.
        let record = crate::AfterImageRecord {
            position: standing.position,
            facing: standing.facing,
            animation: standing.animation,
            scale: character_scale(&character, 640),
            ..crate::AfterImageRecord::default()
        };
        for scene in [
            scene(STAGE, Size::new(640, 480)),
            scene(ZOOMED_STAGE, Size::new(640, 480)),
        ] {
            let image = record.look(&character, &scene.camera, &scene.space).placement;
            let body = look(&standing, &character, &scene).body;
            // Its size and its frame's offset follow the view it is drawn in, as its player's do.
            assert_eq!(image.scale, body.scale, "zoomed {}", scene.camera.scale);
            assert_eq!(image.position, body.position, "zoomed {}", scene.camera.scale);
        }
    }

    #[test]
    fn a_turned_body_is_turned_before_it_is_mirrored_on_the_floor() {
        let (player, character) = turned_player(Facing::Right, "", 30.0);
        let shadowed = look(&player, &character, &scene(STAGE, Size::new(640, 480)));
        assert_eq!(shadowed.body.angle, 50.0);
        // Turned as the body is, then flattened: no sprite turned and scaled can draw that.
        let shadow = darkening_of(&shadowed).unwrap();
        assert_eq!((shadow.angle, shadow.scale_after_turn), (50.0, Vec2::new(1.0, -0.5)));
        assert_eq!(shadow.as_flat_sprite(), None);
        let reflecting = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 0\n[Reflection]\nintensity = 64\n",
            Size::new(640, 480),
        );
        // Mirrored at full height, it is the body upside down, turning the other way.
        let reflection = look(&player, &character, &reflecting).reflection.unwrap();
        let drawn = reflection.as_flat_sprite().unwrap();
        assert_eq!(drawn.angle, -50.0);
        assert!(drawn.flip.vertical);
    }

    #[test]
    fn a_shadow_leans_with_the_stages_shear() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 128\nyscale = .5\nxshear = -.25\n",
            Size::new(640, 480),
        );
        let look = look(&player(Facing::Left), &character(320, CharacterSize::default()), &scene);
        let shadow = darkening_of(&look).unwrap();
        // The same shear whichever way the body faces: it leans the shadow on the screen, after
        // the body is mirrored.
        assert_eq!(shadow.shear, -0.25);
        assert_eq!(shadow.as_flat_sprite(), None, "only its corners can lean it");
    }

    /// Follows Ikemen-GO: the stage's `xshear` leans every shadow alike on the screen, whatever
    /// turns its body upside down.
    #[test]
    fn an_upside_down_body_casts_a_shadow_leaning_as_an_upright_one() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 128\nyscale = .5\nxshear = -.25\n",
            Size::new(640, 480),
        );
        let upright = SpritePlacement {
            position: Vec2::new(100.0, 150.0),
            scale: Vec2::ONE,
            flip: Flip::default(),
            angle: 0.0,
            blending: Blending::None,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        // Turned upside down, by an explod's `vfacing` or by its own frame's flip.
        let flipped = SpritePlacement {
            flip: Flip {
                horizontal: false,
                vertical: true,
            },
            ..upright
        };
        let height = -40.0;
        let shadow = |body: &SpritePlacement| {
            shadow_of(
                body,
                &scene.stage,
                &scene.camera,
                &scene.space,
                height,
                Shadow::StageColor,
            )
            .and_then(|shadow| shadow.darkening)
            .unwrap()
        };
        let upright_shadow = shadow(&upright);
        assert_eq!(upright_shadow.shear, -0.25);
        assert!(
            upright_shadow.position.x > upright.position.x,
            "above the floor, its axis moves along the lean"
        );
        let flipped_shadow = shadow(&flipped);
        assert_eq!(flipped_shadow.shear, upright_shadow.shear);
        assert_eq!(
            flipped_shadow.position, upright_shadow.position,
            "its axis lands at the same place"
        );
    }

    #[test]
    fn what_a_sprite_can_draw_of_a_placement() {
        let placement = SpritePlacement {
            position: Vec2::ZERO,
            scale: Vec2::new(2.0, 3.0),
            flip: Flip::default(),
            angle: 40.0,
            blending: Blending::None,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        assert_eq!(placement.as_flat_sprite(), Some(placement));
        // Scaled alike both ways after its turn, the scale moves before it.
        let halved = SpritePlacement {
            scale_after_turn: Vec2::new(-0.5, 0.5),
            ..placement
        };
        let drawn = halved.as_flat_sprite().unwrap();
        assert_eq!((drawn.scale, drawn.angle), (Vec2::new(1.0, 1.5), -40.0));
        assert!(drawn.flip.horizontal && !drawn.flip.vertical);
        // Squashed one way, only an unturned one can be.
        let squashed = SpritePlacement {
            scale_after_turn: Vec2::new(1.0, -0.5),
            ..placement
        };
        assert_eq!(squashed.as_flat_sprite(), None);
        let unturned = SpritePlacement { angle: 0.0, ..squashed };
        let drawn = unturned.as_flat_sprite().unwrap();
        assert_eq!(drawn.scale, Vec2::new(2.0, 1.5));
        assert!(drawn.flip.vertical);
        for only_corners in [
            SpritePlacement {
                shear: 0.5,
                ..placement
            },
            SpritePlacement {
                depth_angles: Vec2::new(0.0, 10.0),
                ..placement
            },
        ] {
            assert_eq!(only_corners.as_flat_sprite(), None);
        }
    }

    #[test]
    fn a_stage_without_intensity_casts_no_shadow_and_with_it_a_reflection() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 0\n[Reflection]\nintensity = 64\n",
            Size::new(640, 480),
        );
        let look = look(
            &player(Facing::Right),
            &character(320, CharacterSize::default()),
            &scene,
        );
        assert_eq!(look.shadow, None);
        let reflection = look.reflection.unwrap();
        assert_eq!(reflection.scale, look.body.scale);
        assert_eq!(reflection.position.y, 400.0 + 12.0);
        assert_eq!(
            reflection.blending,
            Blending::Add {
                source_weight: 64,
                destination_weight: 192
            }
        );
    }

    #[test]
    fn a_shadow_fades_with_height_where_the_stage_says_in_its_units() {
        // A stage 320 wide in a game 640 wide: its -100 and -20 are -200 and -40 game units.
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 128\nfade.range = -100, -20\n",
            Size::new(640, 480),
        );
        let character = character(320, CharacterSize::default());
        let shadow_at = |height: f64| {
            let mut player = player(Facing::Right);
            player.position.y = height;
            darkening_of(&look(&player, &character, &scene)).map(|shadow| shadow.blending)
        };
        let add = |source_weight, destination_weight| {
            Some(Blending::Add {
                source_weight,
                destination_weight,
            })
        };
        assert_eq!(shadow_at(0.0), add(128, 128));
        assert_eq!(shadow_at(-40.0), add(128, 128), "at the middle level, all of it");
        assert_eq!(shadow_at(-120.0), add(64, 192), "half way up, half of it");
        assert_eq!(shadow_at(-200.0), None, "at the high level, none");
        assert_eq!(shadow_at(-300.0), None);
    }

    #[test]
    fn what_hides_less_of_the_screen_casts_a_lighter_shadow() {
        let scene = scene(STAGE, Size::new(640, 480));
        let body = |blending| SpritePlacement {
            position: Vec2::new(100.0, 300.0),
            scale: Vec2::ONE,
            flip: Flip::default(),
            angle: 0.0,
            blending,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        let shadow = |blending| {
            shadow_of(
                &body(blending),
                &scene.stage,
                &scene.camera,
                &scene.space,
                0.0,
                Shadow::StageColor,
            )
            .and_then(|shadow| shadow.darkening)
            .map(|shadow| shadow.blending)
        };
        let half_seen_through = Blending::Add {
            source_weight: 128,
            destination_weight: 128,
        };
        assert_eq!(
            shadow(half_seen_through),
            Some(Blending::Add {
                source_weight: 64,
                destination_weight: 192
            })
        );
        assert_eq!(shadow(Blending::ADD), None, "what adds all it is over");
        assert_eq!(shadow(Blending::Subtract), None, "what subtracts");
    }

    /// Follows Ikemen-GO: a player's shadow has the stage's colour, scaled by how much of the
    /// screen the player hides and by `fade.range`, as its darkening is.
    #[test]
    fn a_players_shadow_has_the_stages_colour() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 128\ncolor = 100,60,20\nfade.range = -100,-20\n",
            Size::new(640, 480),
        );
        let character = character(320, CharacterSize::default());
        let shadow_at = |height: f64, blending| {
            let mut player = player(Facing::Right);
            player.position.y = height;
            player.drawing.blending = blending;
            look(&player, &character, &scene).shadow
        };
        let standing = shadow_at(0.0, None).unwrap();
        assert_eq!(standing.color, Color::new(100, 60, 20));
        let darkening = standing.darkening.unwrap();
        assert_eq!(
            darkening.blending,
            Blending::Add {
                source_weight: 128,
                destination_weight: 128
            }
        );
        assert_eq!(
            standing.subtracting,
            Some(SpritePlacement {
                blending: Blending::Subtract,
                ..darkening
            }),
            "where the darkening lies"
        );
        assert_eq!(shadow_at(-120.0, None).unwrap().color, Color::new(50, 30, 10));
        let half_seen_through = Blending::Add {
            source_weight: 128,
            destination_weight: 128,
        };
        assert_eq!(
            shadow_at(0.0, Some(half_seen_through)).unwrap().color,
            Color::new(50, 30, 10)
        );
        assert_eq!(shadow_at(-200.0, None), None, "at the high level");
        assert_eq!(shadow_at(0.0, Some(Blending::ADD)), None, "what adds all it is over");
    }

    /// Follows Ikemen-GO: a shadow in a colour of its own darkens by the stage's intensity, in
    /// its colour, and subtracts that colour after, whatever the intensity.
    #[test]
    fn a_shadow_in_its_own_colour_subtracts_it_whatever_the_intensity() {
        let body = |blending| SpritePlacement {
            position: Vec2::new(100.0, 300.0),
            scale: Vec2::ONE,
            flip: Flip::default(),
            angle: 0.0,
            blending,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        let red = Shadow::Color {
            red: 255,
            green: 0,
            blue: 0,
        };
        let cast = |stage: &str, blending, height, cast| {
            let scene = scene(stage, Size::new(640, 480));
            shadow_of(&body(blending), &scene.stage, &scene.camera, &scene.space, height, cast)
        };
        let without_intensity = "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 0\nfade.range = -100, -20\n";
        let shadow = cast(without_intensity, Blending::None, 0.0, red).unwrap();
        assert_eq!(shadow.darkening, None, "nothing to darken with");
        assert_eq!(shadow.subtracting.unwrap().blending, Blending::Subtract);
        assert_eq!(shadow.color, Color::new(255, 0, 0));
        // Both lie where a black one does.
        let both = cast(STAGE, Blending::None, 0.0, red).unwrap();
        let black = cast(STAGE, Blending::None, 0.0, Shadow::StageColor).unwrap();
        let darkening = black.darkening.unwrap();
        assert_eq!(black.subtracting, None);
        assert_eq!(
            both.darkening,
            Some(darkening),
            "an opaque body's darkens as a black one"
        );
        assert_eq!(
            both.subtracting,
            Some(SpritePlacement {
                blending: Blending::Subtract,
                ..darkening
            })
        );
        assert_eq!(
            cast(without_intensity, Blending::None, 0.0, Shadow::StageColor),
            None,
            "the stage's colour, black here, only darkens"
        );

        // With an intensity, it darkens in its colour too, by all of it whatever the body hides;
        // its colour is scaled by how much of the screen the body hides.
        let half_seen_through = Blending::Add {
            source_weight: 128,
            destination_weight: 128,
        };
        let shadow = cast(STAGE, half_seen_through, 0.0, red).unwrap();
        assert_eq!(
            shadow.darkening.map(|darkening| darkening.blending),
            Some(Blending::Add {
                source_weight: 128,
                destination_weight: 128
            })
        );
        assert_eq!(shadow.color, Color::new(127, 0, 0));
        let lost = cast(STAGE, Blending::ADD, 0.0, red).unwrap();
        assert_eq!(lost.color, Color::BLACK);
        assert_eq!(lost.subtracting, None, "nothing of its colour is left");

        // Faded with height as the stage says, and gone at its high level: -100 and -20 of a
        // stage 320 wide are -200 and -40 in a game 640 wide.
        let half_way = cast(without_intensity, Blending::None, -120.0, red).unwrap();
        assert_eq!(half_way.color, Color::new(127, 0, 0));
        assert_eq!(cast(without_intensity, Blending::None, -200.0, red), None);
        assert_eq!(cast(STAGE, Blending::None, 0.0, Shadow::None), None);
    }

    #[test]
    fn a_reflection_keeps_what_its_body_lets_through() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 0\n[Reflection]\nintensity = 64\n",
            Size::new(640, 480),
        );
        let character = character(320, CharacterSize::default());
        let reflected = |blending| {
            let mut player = player(Facing::Right);
            player.drawing.blending = Some(blending);
            look(&player, &character, &scene).reflection.unwrap().blending
        };
        // A quarter of what adds all it is over, keeping all of the screen.
        assert_eq!(
            reflected(Blending::ADD),
            Blending::Add {
                source_weight: 64,
                destination_weight: 256
            }
        );
        assert_eq!(reflected(Blending::Subtract), Blending::Subtract);
    }

    #[test]
    fn a_subtractive_bodys_reflection_subtracts_its_colours_scaled_by_the_intensity() {
        let character = character(320, CharacterSize::default());
        let reflected = |blending, intensity: i32| {
            let scene = scene(
                &format!(
                    "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 0\n[Reflection]\nintensity = {intensity}\n"
                ),
                Size::new(640, 480),
            );
            let mut player = player(Facing::Right);
            player.drawing.blending = Some(blending);
            let look = look(&player, &character, &scene);
            (
                look.reflection.unwrap().blending,
                look.reflection_colors(PaletteColors::IDENTITY).multiply,
            )
        };
        assert_eq!(
            reflected(Blending::Subtract, 128),
            (Blending::Subtract, [128; 3]),
            "half"
        );
        assert_eq!(
            reflected(Blending::Subtract, 256),
            (Blending::Subtract, [256; 3]),
            "all"
        );
        // Any other body's reflection is weighed by its blending, its colours kept.
        assert_eq!(reflected(Blending::ADD, 128).1, [256; 3]);
        assert_eq!(reflected(Blending::None, 128).1, [256; 3]);
    }

    /// A standing frame 100 tall in a 320 character, and four times that in a 1280 one.
    fn sized_character(local_width: u32) -> CharacterData {
        let offset = 10 * local_width / 320;
        let actions = format!("[Begin Action 0]\n0,0, {offset},0, 1\n");
        let animations = AnimationFile::from_text(&TextFile::parse(&actions));
        CharacterData::standing(Size::new(local_width, 240), CharacterSize::default(), animations, 320).unwrap()
    }

    /// Every mix of coordinates the stock files use: where a player lands and how large
    /// it shows depend on the game, the stage and the character, each in its own way.
    #[test]
    fn characters_and_stages_of_any_coordinates_land_alike() {
        for game_width in [640, 1280, 1024] {
            let output = Size::new(game_width, game_width * 3 / 4);
            for (stage_width, stage_height, start, floor) in [(320, 240, 70, 190), (1280, 960, 280, 760)] {
                let stage = format!(
                    "[StageInfo]\nlocalcoord = {stage_width},{stage_height}\nzoffset = {floor}\n\
                     [PlayerInfo]\np1startx = -{start}\np1facing = 1\np2startx = {start}\np2facing = -1\n"
                );
                let scene = scene(&stage, output);
                let scale = scene.stage.local_scale_in(game_width);
                let looks = [320, 1280].map(|local_width| {
                    let character = sized_character(local_width);
                    let mut player = Player::at_start(
                        &crate::RootPlayer::alone_on(0),
                        &character,
                        &scene.stage.players[0],
                        scale,
                        game_width,
                    );
                    step_animation(&mut player, &character);
                    (look(&player, &character, &scene), local_width)
                });
                let unit = game_width as f32 / 320.0;
                let context = format!("game {game_width}, stage {stage_width}");
                for (look, local_width) in &looks {
                    // A stage's 70 of 320 is its 280 of 1280, and 10 is the 320 element's offset.
                    assert_eq!(
                        look.body.position.x,
                        game_width as f32 / 2.0 - 70.0 * unit + 10.0 * unit,
                        "{context}, character {local_width}"
                    );
                    assert_eq!(
                        look.body.position.y, scene.space.floor as f32,
                        "{context}, character {local_width}"
                    );
                    assert_eq!(
                        look.body.scale.x,
                        game_width as f32 / *local_width as f32,
                        "{context}, character {local_width}"
                    );
                }
                // A sprite four times the pixels at a quarter of the scale is the same size.
                assert_eq!(looks[0].0.body.scale, looks[1].0.body.scale * 4.0, "{context}");
                assert_eq!(looks[0].0.body.position, looks[1].0.body.position, "{context}");
            }
        }
    }

    #[test]
    fn the_floor_is_where_the_stage_says_in_game_units_with_nothing_cut() {
        // 191 of a stage 320 wide is 596.875 of a game 1000 wide.
        let scene = scene(
            "[StageInfo]\nlocalcoord = 320,240\nzoffset = 191\n",
            Size::new(1000, 750),
        );
        assert_eq!(scene.space.floor, 596.875);
        let character = sized_character(320);
        let mut player = Player {
            facing: Facing::Right,
            animation: AnimationState::new(),
            ..Player::default()
        };
        step_animation(&mut player, &character);
        let look = look(&player, &character, &scene);
        assert_eq!(look.body.position.y, scene.space.floor_on_screen() as f32);
    }

    #[test]
    fn a_shadow_offset_moves_the_shadow_and_the_reflection_down_in_the_characters_units() {
        let scene = scene(
            "[StageInfo]\nzoffset = 200\n[Shadow]\nintensity = 128\nyscale = .5\n[Reflection]\nintensity = 64\n",
            Size::new(640, 480),
        );
        let offset = CharacterSize {
            shadow_offset: 10.0,
            ..CharacterSize::default()
        };
        let floor_images = |look: PlayerLook| {
            [
                darkening_of(&look).unwrap().position.y,
                look.reflection.unwrap().position.y,
            ]
        };
        // 10 of a character 320 wide is 20 of a game 640 wide, and of one 640 wide, 10. The stage's
        // yscale flattens the shadow, not how far it is moved.
        for (local_width, drop) in [(320, 20.0), (640, 10.0)] {
            let unmoved = floor_images(look(
                &player(Facing::Right),
                &character(local_width, CharacterSize::default()),
                &scene,
            ));
            let moved = floor_images(look(&player(Facing::Right), &character(local_width, offset), &scene));
            assert_eq!(moved.map(|y| y - drop), unmoved, "character {local_width}");
        }
    }
}
