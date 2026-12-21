//! [`StageDefinition`]: what a stage's `.def` file says.

use mugen_animations::AnimationFile;
use mugen_backgrounds::{
    BackgroundDefinition, BackgroundElement, BackgroundElementState, BackgroundRules, BackgroundZoom, StageVersion,
};
use mugen_file_system::{parent_folder, ContentPath};
use mugen_geometry::{CoordinateSpace, GameVector, LocalScale, Size, StageSpace, Vec2};
use mugen_sounds::MusicDefinition;
use mugen_text::{TextFile, ValueSource};

use crate::default_scale::{scaled_default, DEFAULT_LOCAL_SIZE};
use crate::{CameraCrop, CameraView, OverdrawFill, PlayerSpace, StageCamera, StagePlayer, StageShadow, PLAYER_COUNT};

/// `zoffset` when it isn't given. Follows Ikemen-GO.
const DEFAULT_FLOOR: i32 = 0;
/// `xscale` and `yscale` when `hires` is on and they aren't given: its sprites are
/// twice as large as the stage's coordinates.
const HIRES_SCALE: f32 = 0.5;
/// `leftbound` and `rightbound` when they aren't given, for a stage of the default
/// `localcoord`.
const DEFAULT_LEFT_BOUND: i32 = -1000;
const DEFAULT_RIGHT_BOUND: i32 = 1000;
/// `screenleft` and `screenright` when they aren't given, for a stage of the default
/// `localcoord`.
const DEFAULT_SCREEN_MARGIN: i32 = 15;
/// A stage's `.def` file. It doesn't change once read.
#[derive(Clone, PartialEq, Debug)]
pub struct StageDefinition {
    /// Where the file is, from the content folder.
    pub path: String,
    pub name: String,
    pub display_name: String,
    /// `[Info] author`, which `StageVar(info.author)` reads.
    pub author: String,
    pub camera: StageCamera,
    pub players: [StagePlayer; PLAYER_COUNT],
    /// `leftbound`: how far left players can go.
    pub left_bound: i32,
    /// `rightbound`: how far right players can go.
    pub right_bound: i32,
    /// `screenleft`: how near the screen's left edge players can go.
    pub screen_left: i32,
    /// `screenright`: how near the screen's right edge players can go.
    pub screen_right: i32,
    /// `zoffset`: where the floor is, from the top of the stage.
    pub floor: i32,
    /// `zoffsetlink`: the element the floor moves with. None when it is negative, as when it
    /// isn't given. Follows Ikemen-GO.
    pub floor_link: Option<i32>,
    /// Where the element `zoffsetlink` names is among the background's elements: the first
    /// with that `id`. `None` when no element has it.
    pub floor_link_element: Option<usize>,
    pub auto_turn: bool,
    /// `resetBG`: whether the background starts again each round.
    pub reset_background: bool,
    /// `localcoord`.
    pub local_size: Size,
    pub hires: bool,
    /// `xscale` and `yscale`.
    pub scale: Vec2,
    /// Which rules the stage follows, from `[Info] mugenversion`: the camera scrolls an older
    /// stage's background in whole units.
    pub background_rules: BackgroundRules,
    pub shadow: StageShadow,
    /// `[Reflection] intensity`.
    pub reflection_intensity: i32,
    pub music: Option<MusicDefinition>,
    /// `[BGdef]` and its `[BG …]` elements.
    pub background: BackgroundDefinition,
    /// Every `[Begin Action]` in the file.
    pub animations: AnimationFile,
}

impl StageDefinition {
    /// Reads a stage in `language`: each section is `[<language>.<section>]` where the file has
    /// it, in place of the whole `[<section>]`, as every section looked up by name is read. What
    /// is missing keeps its default. `name`, `displayname` and `author` are taken as written
    /// between their quotes, with no escapes read; a stage without a `name` is called by its
    /// path, and `displayname` is the name when it isn't given. Follows Ikemen-GO.
    pub fn from_text(path: &str, text: &TextFile, language: &str) -> Self {
        let section = |name: &str| text.localized_section_or_empty(name, language);
        let info = section("Info");
        let stage_info = section("StageInfo");
        let player_info = section("PlayerInfo");
        let bound = section("Bound");
        let local_size = read_local_size(stage_info.get("localcoord"));
        let floor = stage_info.get_or("zoffset", DEFAULT_FLOOR);
        let floor_link = stage_info.get::<i32>("zoffsetlink").filter(|&link| link >= 0);
        let hires = stage_info.get_or::<i32>("hires", 0) != 0;
        let default_scale = if hires { HIRES_SCALE } else { 1.0 };
        let scale = Vec2::new(
            stage_info.get_or("xscale", default_scale),
            stage_info.get_or("yscale", default_scale),
        );
        let name = info.raw("name").unwrap_or(path).to_string();
        let background_rules = BackgroundRules::of_info(info);
        let background = BackgroundDefinition::from_text(text, "BG", language, background_size(local_size, scale));
        let floor_link_element =
            floor_link.and_then(|link| background.elements.iter().position(|element| element.id == link));
        let linked_floor =
            floor + floor_link_element.map_or(0, |index| floor_link_start(&background.elements[index], scale.y));
        let default_for_width = |default: i32| scaled_default(default, local_size.width);
        Self {
            path: path.to_string(),
            display_name: info.raw("displayname").map_or_else(|| name.clone(), str::to_string),
            name,
            author: info.raw("author").unwrap_or_default().to_string(),
            camera: StageCamera::from_section(section("Camera"), local_size.height as i32, linked_floor),
            players: StagePlayer::read_all(player_info, local_size.width),
            left_bound: player_info.get_or("leftbound", default_for_width(DEFAULT_LEFT_BOUND)),
            right_bound: player_info.get_or("rightbound", default_for_width(DEFAULT_RIGHT_BOUND)),
            screen_left: bound.get_or("screenleft", default_for_width(DEFAULT_SCREEN_MARGIN)),
            screen_right: bound.get_or("screenright", default_for_width(DEFAULT_SCREEN_MARGIN)),
            floor,
            floor_link,
            floor_link_element,
            auto_turn: stage_info.get_or::<i32>("autoturn", 1) != 0,
            reset_background: stage_info.get_or::<i32>("resetbg", 1) != 0,
            local_size,
            hires,
            scale,
            background_rules,
            shadow: StageShadow::from_section(section("Shadow"), StageVersion::of_info(info)),
            reflection_intensity: section("Reflection").get_or("intensity", 0),
            music: MusicDefinition::from_stage_section(section("Music")),
            background,
            animations: AnimationFile::from_text(text),
        }
    }

    /// Where the background's sprite file may be, in the order to try: the stage's
    /// folder, then the content root, then `data/`. Empty when it names none. Follows
    /// Ikemen-GO: a path written from the root, such as `stages/stage.sff`, is found from there
    /// when nothing by that name is beside the stage.
    pub fn sprite_candidates(&self) -> Vec<String> {
        self.background
            .sprite_file
            .as_deref()
            .map(|written| {
                let motif_folder = parent_folder(&self.path);
                ContentPath::Motif { motif_folder }.candidates(written)
            })
            .unwrap_or_default()
    }

    /// How the stage's background is placed on an output of `output` size: scaled
    /// from the stage's width to the output's, by `xscale` across and by `yscale` down, and
    /// moved up by what is cut off its top. The scale isn't rounded. Follows Ikemen-GO, which
    /// draws a stage's background at the stage's scale times `xscale` across and times `yscale`
    /// down. Players, the floor and the camera aren't scaled by either.
    pub fn space(&self, output: Size) -> CoordinateSpace {
        CoordinateSpace {
            local: background_size(self.local_size, self.scale),
            scale: self.local_scale(output) * self.scale.x,
            vertical_scale: vertical_over_horizontal(self.scale),
            offset: Vec2::new(0.0, self.shown_top(output)),
        }
    }

    /// What this stage's coordinates are worth in a game `game_width` wide. Its
    /// `xscale` isn't part of it, as that only scales the background's sprites.
    pub fn local_scale_in(&self, game_width: u32) -> LocalScale<StageSpace> {
        LocalScale::new(game_width, self.local_size.width)
    }

    /// How players are placed on an output of `output` size, which is as wide as the
    /// game.
    pub fn player_space(&self, output: Size) -> PlayerSpace {
        let stage_scale = self.local_scale_in(output.width);
        PlayerSpace {
            game_width: output.width,
            stage_scale,
            floor: stage_scale.length_to_game(self.floor as f64),
            top: self.shown_top(output) as f64,
        }
    }

    /// Where the camera takes the floor to be shown, in game units from the top of the output
    /// `space` places players on: where `zoffset` puts it, moved by where the element
    /// `zoffsetlink` names starts. How far that element moves later moves where players are
    /// drawn ([`floor_shift`](Self::floor_shift)), not this. Follows Ikemen-GO.
    pub fn camera_floor_on_screen(&self, space: &PlayerSpace) -> f64 {
        space.top + self.floor_in_game_units(space.game_width)
    }

    /// Output pixels per unit of the stage's coordinates.
    fn local_scale(&self, output: Size) -> f32 {
        output.width as f32 / self.local_size.width as f32
    }

    /// Where the top of the stage is on the output: above it by what is cut off.
    fn shown_top(&self, output: Size) -> f32 {
        -self.crop(output).top
    }

    /// What is left off the stage's height on an output of `output` size, which is as large as
    /// the game, in game units.
    fn crop(&self, output: Size) -> CameraCrop {
        self.camera
            .crop(self.local_scale_in(output.width), self.local_size.height, output.height)
    }

    /// The black over the back layer along an edge of an output of `output` size, with the
    /// stage moved up by `shake` game units.
    pub fn overdraw_fill(&self, output: Size, shake: f64) -> Option<OverdrawFill> {
        self.camera
            .overdraw_fill(self.local_scale_in(output.width), self.crop(output), shake)
    }

    /// Where `camera`, in game units, is in the background's coordinates, for its `delta`s. A
    /// stage older than 1.0 has the camera scroll its background only by whole units of those
    /// coordinates: it is cut down to them. Follows Ikemen-GO, which leaves where players are
    /// drawn as it is.
    pub fn background_camera(&self, camera: GameVector, game_width: u32) -> Vec2 {
        let local = self.local_scale_in(game_width).to_local(camera);
        let hires_scale = if self.hires { HIRES_SCALE } else { 1.0 };
        let in_background = Vec2::new(local.x as f32, local.y as f32) * hires_scale / self.scale;
        match self.background_rules {
            BackgroundRules::Older => in_background.floor(),
            BackgroundRules::Current => in_background,
        }
    }

    /// Where `camera`, in game units, is down the stage for a parallax's `yscalestart` and
    /// `yscaledelta`: its height in the stage's coordinates times `view_scale`, how far the view
    /// zooms, the `Zoom` controller's close-up included. A stage older than 1.0 has it cut down
    /// to whole units, as its background's scrolling is.
    ///
    /// Follows Ikemen-GO, which keeps the camera's height multiplied by the view's zoom and
    /// changes a parallax's vertical scale by that, in the stage's own units, its `xscale`,
    /// `yscale` and `hires` not counted. Its elements still scroll by the height alone
    /// ([`background_camera`](Self::background_camera)), so a close-up that looks up the stage
    /// moves them as far as the camera moving there would, at any zoom.
    pub fn parallax_camera_height(&self, camera: GameVector, view_scale: f32, game_width: u32) -> f32 {
        let height = self.local_scale_in(game_width).to_local(camera).y as f32 * view_scale;
        match self.background_rules {
            BackgroundRules::Older => height.floor(),
            BackgroundRules::Current => height,
        }
    }

    /// How far `zoffsetlink` moves the floor down, in game units, with the background's
    /// `elements` as they are. 0 on a stage that links its floor to no element. Follows
    /// Ikemen-GO: by where the element starts down, times `yscale` and cut toward zero to a whole
    /// unit of the stage, and by how far it has moved since, as it is, through the stage's scale.
    /// The camera doesn't move it.
    pub fn floor_shift(&self, elements: &[BackgroundElementState], game_width: u32) -> f64 {
        let Some(index) = self.floor_link_element else {
            return 0.0;
        };
        let (Some(element), Some(state)) = (self.background.elements.get(index), elements.get(index)) else {
            return 0.0;
        };
        self.floor_shift_by(element, state.position.y, game_width)
    }

    /// [`floor_shift`](Self::floor_shift) with the linked `element` `down` the stage.
    fn floor_shift_by(&self, element: &BackgroundElement, down: f32, game_width: u32) -> f64 {
        let moved = down - element.start.y;
        let shift = floor_link_start(element, self.scale.y) as f32 + moved;
        self.local_scale_in(game_width).length_to_game(f64::from(shift))
    }

    /// How `view` zooms the background, in a game `game_width` wide, in the background's
    /// coordinates: by [`CameraView::scale`], the `Zoom` controller's close-up included, about
    /// the middle of the screen across and the floor's line down. Where the close-up looks moves
    /// the background as the camera does: the background scrolls by
    /// [`Camera::view_position`](crate::Camera::view_position). Follows Ikemen-GO.
    pub fn background_zoom(&self, view: &CameraView, game_width: u32) -> BackgroundZoom {
        let per_unit = self.local_scale_in(game_width).factor() * self.scale;
        BackgroundZoom {
            scale: view.scale,
            centre: Vec2::new(0.0, self.floor_in_game_units(game_width) as f32 / per_unit.y),
        }
    }

    /// Where the floor's line is, in game units from the top of the stage: where `zoffset` puts
    /// it, moved by where the element `zoffsetlink` names starts. Not rounded to a whole game
    /// unit. Follows Ikemen-GO.
    fn floor_in_game_units(&self, game_width: u32) -> f64 {
        let link_start = self
            .floor_link_element
            .and_then(|index| self.background.elements.get(index))
            .map_or(0, |element| floor_link_start(element, self.scale.y));
        self.local_scale_in(game_width)
            .length_to_game(f64::from(self.floor + link_start))
    }
}

/// How far down the stage, in its units, `element` moves the floor that `zoffsetlink` links to
/// it from where it starts: its start down times `vertical_scale`, cut toward zero to a whole
/// unit. Follows Ikemen-GO.
fn floor_link_start(element: &BackgroundElement, vertical_scale: f32) -> i32 {
    (element.start.y * vertical_scale) as i32
}

/// `localcoord`. Sizes under one pixel count as one.
fn read_local_size(written: Option<mugen_geometry::IVec2>) -> Size {
    written.map_or(DEFAULT_LOCAL_SIZE, |size| {
        Size::new(size.x.max(1) as u32, size.y.max(1) as u32)
    })
}

/// How much further than across the background is scaled down: `yscale` over `xscale`. A stage
/// whose `xscale` is 0 is drawn no wider than nothing, and is taken as scaled alike on both
/// axes. Our own rule for that case, which shows nothing either way.
fn vertical_over_horizontal(scale: Vec2) -> f32 {
    if scale.x == 0.0 {
        return CoordinateSpace::UNIFORM;
    }
    scale.y / scale.x
}

/// The size of the stage in the background's coordinates, which are those of the sprites when
/// `xscale` and `yscale` aren't 1, each axis by its own. Our own rule: to the nearest whole unit,
/// and never under one.
fn background_size(local_size: Size, scale: Vec2) -> Size {
    let in_background = |length: u32, scale: f32| (length as f32 / scale).round().max(1.0) as u32;
    Size::new(
        in_background(local_size.width, scale.x),
        in_background(local_size.height, scale.y),
    )
}

#[cfg(test)]
mod tests {
    use mugen_backgrounds::BackgroundLayer;
    use mugen_sprites::Blending;

    use mugen_sprites::Color;

    use super::*;

    const STAGE: &str = "\
[Info]
name = \"Training\"
displayname = \"Room\"
author = \"Someone\"
[Camera]
startx = 10
starty = -5
cuthigh = 35
cutlow = 25
[PlayerInfo]
p1startx = -70
p2startx = 70
leftbound = -1000
rightbound = 1000
[Bound]
screenleft = 15
screenright = 16
[StageInfo]
zoffset = 200
autoturn = 1
resetBG = 0
localcoord = 320,240
[Shadow]
intensity = 96
yscale = .3
fade.range = -5,10
[Reflection]
intensity = 20
[Music]
bgmusic = sound/stage.mp3
bgmvolume = 80
[BGdef]
spr = stage.sff
[BG back]
type = normal
spriteno = 0,0
[BG front]
type = normal
spriteno = 1,0
layerno = 1
[BGCtrlDef x]
looptime = 10
[Begin Action 5]
1,0, 0,0, 1
";

    fn read() -> StageDefinition {
        StageDefinition::from_text("stages/room/room.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE)
    }

    #[test]
    fn reads_every_section() {
        let stage = read();
        assert_eq!((stage.name.as_str(), stage.display_name.as_str()), ("Training", "Room"));
        assert_eq!(stage.author, "Someone");
        assert_eq!((stage.left_bound, stage.right_bound), (-1000, 1000));
        assert_eq!((stage.screen_left, stage.screen_right), (15, 16));
        assert_eq!(stage.floor, 200);
        assert!(stage.auto_turn);
        assert!(!stage.reset_background);
        assert_eq!(stage.shadow.intensity, 96);
        assert_eq!(stage.shadow.fade_range, Some(mugen_geometry::IVec2::new(-5, 10)));
        assert_eq!(stage.reflection_intensity, 20);
        assert_eq!(stage.music.as_ref().unwrap().path, "sound/stage.mp3");
        assert_eq!(stage.music.as_ref().unwrap().volume, 80);
        assert_eq!(stage.players[1].start_x, 70);
        assert!(stage.animations.get(5).is_some());
    }

    /// The blending of the one animated element, written `trans = none`, of a stage whose
    /// `[Info]` holds `info`.
    fn blending_of_none(info: &str) -> Option<Blending> {
        let text = format!("[Info]\n{info}\n[BGdef]\n[BG smoke]\ntype = anim\nactionno = 5\ntrans = none\n");
        let stage = StageDefinition::from_text("stages/room.def", &TextFile::parse(&text), mugen_text::NO_LANGUAGE);
        stage.background.elements[0].blending
    }

    #[test]
    fn trans_none_leaves_the_frames_their_blending_whatever_the_stages_version() {
        let keeps_frames = None;
        assert_eq!(blending_of_none("mugenversion = 2002,02,14"), keeps_frames);
        assert_eq!(
            blending_of_none("author = \"Someone\""),
            keeps_frames,
            "no version at all"
        );
        for current in ["1.0", "1.1"] {
            assert_eq!(
                blending_of_none(&format!("mugenversion = {current}")),
                keeps_frames,
                "{current}"
            );
        }
    }

    /// The rules a stage whose `[Info]` holds `info` is read by.
    fn rules_of(info: &str) -> BackgroundRules {
        let text = format!("[Info]\n{info}\n");
        StageDefinition::from_text("stages/room.def", &TextFile::parse(&text), mugen_text::NO_LANGUAGE).background_rules
    }

    #[test]
    fn only_versions_1_0_and_1_1_are_read_by_todays_rules() {
        for current in ["1.0", "1.1", " 1 . 1 ", "1", "1.01", "1.0.3"] {
            assert_eq!(
                rules_of(&format!("mugenversion = {current}")),
                BackgroundRules::Current,
                "{current}"
            );
        }
        for older in ["2002,02,14", "1.2", "0.9", "2.0", "1.1b", "+1.1", "", "1."] {
            assert_eq!(
                rules_of(&format!("mugenversion = {older}")),
                BackgroundRules::Older,
                "{older}"
            );
        }
        assert_eq!(rules_of(""), BackgroundRules::Older, "not written");
    }

    /// Follows Ikemen-GO, and 1.1's documentation, which says `color` is ignored as of 1.1.
    #[test]
    fn a_stages_shadow_has_its_colour_unless_the_stage_is_for_1_1() {
        let color = |info: &str, written: &str| {
            let text = format!("[Info]\n{info}\n[Shadow]\n{written}\n");
            StageDefinition::from_text("a.def", &TextFile::parse(&text), mugen_text::NO_LANGUAGE)
                .shadow
                .color
        };
        let blue = Color::new(10, 20, 90);
        for older in ["", "mugenversion = 2002,02,14", "mugenversion = 1.0"] {
            assert_eq!(color(older, "color = 10, 20, 90"), blue, "{older}");
        }
        assert_eq!(color("mugenversion = 1.1", "color = 10, 20, 90"), Color::BLACK);
        assert_eq!(color("", ""), Color::BLACK, "not written");
        assert_eq!(color("", "color = 300, -5, 90"), Color::new(255, 0, 90), "out of range");
    }

    #[test]
    fn an_older_stage_scrolls_its_background_by_whole_units() {
        let camera = GameVector::new(10.6, -3.2);
        let older = StageDefinition::from_text("a.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        assert_eq!(older.background_camera(camera, 320), Vec2::new(10.0, -4.0));
        let current = StageDefinition::from_text(
            "a.def",
            &TextFile::parse("[Info]\nmugenversion = 1.1\n"),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!(current.background_camera(camera, 320), Vec2::new(10.6, -3.2));
    }

    #[test]
    fn a_parallax_sees_the_camera_height_zoomed_in_the_stages_own_units() {
        let current = |keys: &str| {
            StageDefinition::from_text(
                "a.def",
                &TextFile::parse(&format!("[Info]\nmugenversion = 1.1\n{keys}")),
                mugen_text::NO_LANGUAGE,
            )
        };
        // A close-up twice as near, looking 50 units up: its elements scroll by the 50, a
        // parallax's rows scale by the 100 it shows them at. A floor whose percent the 50 would
        // bring to 0, folding it, passes 0 and keeps its sign instead.
        let looking_up = GameVector::new(0.0, -50.0);
        let stage = current(
            "[StageInfo]\nzoffset = 200\n[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 0,0\n\
             start = 0,120\nxscale = 1,2\nyscalestart = 100\nyscaledelta = 2\n",
        );
        assert_eq!(stage.background_camera(looking_up, 320), Vec2::new(0.0, -50.0));
        let height = stage.parallax_camera_height(looking_up, 2.0, 320);
        assert_eq!(height, -100.0);
        let floor = &stage.background.elements[0];
        assert_eq!(floor.parallax_vertical_scale(height), Some(100.0));
        assert_eq!(
            stage.parallax_camera_height(looking_up, 0.5, 320),
            -25.0,
            "a camera zoomed out"
        );
        // In the stage's coordinates: a game twice as wide sees a 320-wide stage's unit as two.
        assert_eq!(stage.parallax_camera_height(looking_up, 1.0, 640), -25.0);
        // Neither the stage's scale nor `hires` changes it, as they change its scrolling.
        let scaled = current("[StageInfo]\nyscale = 0.5\n");
        assert_eq!(scaled.background_camera(looking_up, 320).y, -100.0);
        assert_eq!(scaled.parallax_camera_height(looking_up, 1.0, 320), -50.0);
        let hires = current("[StageInfo]\nhires = 1\nyscale = 2\n");
        assert_eq!(hires.parallax_camera_height(looking_up, 1.0, 320), -50.0);
        // An older stage cuts the zoomed height down to whole units.
        let older = StageDefinition::from_text("a.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        assert_eq!(older.parallax_camera_height(GameVector::new(0.0, -3.2), 1.5, 320), -5.0);
    }

    #[test]
    fn only_the_background_elements_are_elements() {
        let stage = read();
        assert_eq!(stage.background.elements.len(), 2);
        assert_eq!(stage.background.elements[1].layer, BackgroundLayer::Front);
    }

    #[test]
    fn the_sprite_file_is_looked_for_next_to_the_stage_first() {
        assert_eq!(
            read().sprite_candidates(),
            ["stages/room/stage.sff", "stage.sff", "data/stage.sff"]
        );
    }

    #[test]
    fn a_sprite_file_written_from_the_root_is_looked_for_from_there_too() {
        let stage = StageDefinition::from_text(
            "stages/room.def",
            &TextFile::parse("[BGdef]\nspr = stages/room.sff\n"),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!(
            stage.sprite_candidates(),
            ["stages/stages/room.sff", "stages/room.sff", "data/stages/room.sff"],
            "beside the stage first, then from the root"
        );
    }

    #[test]
    fn a_4_by_3_stage_on_a_wide_output_loses_its_cuts() {
        let space = read().space(Size::new(1280, 720));
        assert_eq!(space.scale, 4.0);
        assert_eq!(space.offset, Vec2::new(0.0, -35.0 * 4.0));
        assert_eq!(space.centered_to_output(Vec2::ZERO).x, 640.0);
    }

    #[test]
    fn a_stage_of_the_outputs_shape_is_not_moved() {
        let space = read().space(Size::new(1280, 960));
        assert_eq!(space.scale, 4.0);
        assert_eq!(space.offset, Vec2::ZERO);
    }

    #[test]
    fn a_hires_stage_stays_centred_at_half_the_scale() {
        let stage = StageDefinition::from_text(
            "a.def",
            &TextFile::parse("[StageInfo]\nhires = 1\n"),
            mugen_text::NO_LANGUAGE,
        );
        let space = stage.space(Size::new(1280, 960));
        assert_eq!(space.scale, 2.0);
        assert_eq!(space.centered_to_output(Vec2::ZERO).x, 640.0);
        assert_eq!(
            stage.background_camera(GameVector::new(10.0, 20.0), 320),
            Vec2::new(10.0, 20.0)
        );
    }

    #[test]
    fn a_background_is_scaled_by_xscale_across_and_yscale_down() {
        let stage = StageDefinition::from_text(
            "a.def",
            &TextFile::parse("[StageInfo]\nxscale = 2\nyscale = 0.5\n"),
            mugen_text::NO_LANGUAGE,
        );
        // The default 320 by 240 stage on an output 1280 wide: 4 output pixels a stage unit.
        let space = stage.space(Size::new(1280, 960));
        assert_eq!(space.scale, 8.0, "4 times xscale across");
        assert_eq!(space.vertical_scale, 0.25, "yscale over xscale");
        assert_eq!(space.scale_per_axis(), Vec2::new(8.0, 2.0), "4 times yscale down");
        assert_eq!(space.local, Size::new(160, 480), "the stage in the sprites' units");
        assert_eq!(space.size(), Vec2::new(1280.0, 960.0), "still the whole output");
        assert_eq!(space.centered_to_output(Vec2::new(10.0, 10.0)), Vec2::new(720.0, 20.0));
        let even = StageDefinition::from_text(
            "a.def",
            &TextFile::parse("[StageInfo]\nxscale = 0.5\nyscale = 0.5\n"),
            mugen_text::NO_LANGUAGE,
        )
        .space(Size::new(1280, 960));
        assert_eq!(even.vertical_scale, CoordinateSpace::UNIFORM, "alike on both axes");
        assert_eq!(even.scale_per_axis(), Vec2::splat(2.0));
    }

    #[test]
    fn a_language_section_replaces_the_whole_section_it_names() {
        let localized = format!(
            "{STAGE}[ja.Info]\nname = \"Dojo\\nEast\"\n[ja.Camera]\nstartx = 30\n[ja.StageInfo]\nzoffset = 210\n\
             [ja.PlayerInfo]\np1startx = -50\n[ja.Bound]\nscreenleft = 5\n[ja.Shadow]\nintensity = 10\n\
             [ja.Music]\nbgmusic = sound/ja.mp3\n[ja.BGdef]\nspr = ja.sff\n"
        );
        let text = TextFile::parse(&localized);
        let stage = StageDefinition::from_text("stages/room/room.def", &text, "ja");
        assert_eq!(
            stage.name, "Dojo\\nEast",
            "as written between its quotes, the escape unread"
        );
        assert_eq!(stage.display_name, stage.name, "[ja.Info] has no displayname: the name");
        assert_eq!(stage.author, "", "nor an author: nothing from [Info]");
        assert_eq!(stage.camera.start.x, 30);
        assert_eq!(stage.floor, 210);
        assert!(stage.reset_background, "resetBG isn't in [ja.StageInfo]: its default");
        assert_eq!(stage.players[0].start_x, -50);
        assert_eq!(stage.left_bound, DEFAULT_LEFT_BOUND, "not [PlayerInfo]'s");
        assert_eq!(stage.screen_left, 5);
        assert_eq!(stage.shadow.intensity, 10);
        assert_eq!(stage.reflection_intensity, 20, "no [ja.Reflection]: [Reflection]");
        assert_eq!(stage.music.as_ref().unwrap().path, "sound/ja.mp3");
        assert_eq!(stage.background.sprite_file.as_deref(), Some("ja.sff"));
        assert_eq!(stage.background.elements.len(), 2, "elements aren't replaced");
        let english = StageDefinition::from_text("stages/room/room.def", &text, "en");
        assert_eq!(english, read(), "another language reads the plain sections");
    }

    #[test]
    fn missing_sections_keep_their_defaults() {
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        assert_eq!(stage.local_size, Size::new(320, 240));
        assert_eq!(stage.floor, 0);
        assert_eq!(stage.floor_link, None);
        assert_eq!(stage.name, "a.def", "called by its path");
        assert_eq!(stage.display_name, "a.def");
        assert_eq!((stage.left_bound, stage.right_bound), (-1000, 1000));
        assert_eq!((stage.screen_left, stage.screen_right), (15, 15));
        assert!(stage.reset_background);
        assert!(stage.music.is_none());
        assert!(stage.sprite_candidates().is_empty());
    }

    #[test]
    fn a_larger_stage_has_larger_defaults() {
        let stage = StageDefinition::from_text(
            "a.def",
            &TextFile::parse("[StageInfo]\nlocalcoord = 1280, 720\n"),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!((stage.left_bound, stage.right_bound), (-4000, 4000));
        assert_eq!((stage.screen_left, stage.screen_right), (60, 60));
        assert_eq!((stage.players[0].start_x, stage.players[1].start_x), (-280, 280));
    }

    /// A stage whose floor follows an element 10 units down, at `yscale` .5.
    const LINKED_FLOOR: &str = "\
[Info]
mugenversion = 1.1
[StageInfo]
zoffset = 190
zoffsetlink = 7
yscale = .5
[BGdef]
[BG Floor]
type = dummy
id = 7
start = 0, 11
";

    #[test]
    fn a_linked_floor_moves_from_where_its_element_starts_and_as_it_moves() {
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(LINKED_FLOOR), mugen_text::NO_LANGUAGE);
        assert_eq!(stage.floor, 190, "zoffset as written");
        assert_eq!(stage.floor_link_element, Some(0));
        assert_eq!(
            stage.camera.cut_low,
            (240 - 195) - 12,
            "worked out from the floor 5 lower: 5.5 cut toward zero"
        );
        let element = &stage.background.elements[0];
        assert_eq!(
            stage.floor_shift_by(element, 11.0, 640),
            10.0,
            "5 stage units at 2 game units each"
        );
        assert_eq!(
            stage.floor_shift_by(element, 12.5, 640),
            13.0,
            "and where it has moved since, as it is"
        );
        let unlinked = StageDefinition::from_text(
            "a.def",
            &TextFile::parse(&LINKED_FLOOR.replace("zoffsetlink = 7", "zoffsetlink = -2")),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!(unlinked.floor_link, None, "any negative one is none");
        assert_eq!(unlinked.floor_shift(&[], 640), 0.0);
    }

    #[test]
    fn the_camera_sees_the_floor_where_its_element_starts() {
        let output = Size::new(640, 480);
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(LINKED_FLOOR), mugen_text::NO_LANGUAGE);
        let space = stage.player_space(output);
        assert_eq!(
            stage.camera_floor_on_screen(&space),
            space.floor_on_screen() + 10.0,
            "5 stage units lower, at 2 game units each"
        );
        let unlinked = StageDefinition::from_text(
            "a.def",
            &TextFile::parse(&LINKED_FLOOR.replace("zoffsetlink = 7", "zoffsetlink = -1")),
            mugen_text::NO_LANGUAGE,
        );
        let space = unlinked.player_space(output);
        assert_eq!(unlinked.camera_floor_on_screen(&space), space.floor_on_screen());
    }

    #[test]
    fn the_background_zooms_about_the_floors_line() {
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(LINKED_FLOOR), mugen_text::NO_LANGUAGE);
        let view = CameraView {
            position: GameVector::new(0.0, -20.0),
            zoom: 0.5,
            scale: 0.5,
            pan: Vec2::ZERO,
            floor_shift: 0.0,
        };
        let zoom = stage.background_zoom(&view, 320);
        assert_eq!(zoom.scale, 0.5);
        assert_eq!(
            zoom.centre,
            Vec2::new(0.0, 195.0 / 0.5),
            "the floor 195 down, at yscale .5"
        );
        // A close-up of twice the camera's zoom looking 8 right and 4 up from where it looks:
        // zoomed by its scale about the same line, where it looks being where the background
        // scrolls to.
        let close_up = CameraView {
            scale: 1.0,
            pan: Vec2::new(8.0 * 1.0, (-20.0 - 4.0) * 1.0 - (-20.0 * 0.5)),
            ..view
        };
        let zoom = stage.background_zoom(&close_up, 320);
        assert_eq!(zoom.scale, 1.0);
        assert_eq!(zoom.centre, Vec2::new(0.0, 195.0 / 0.5));
    }
}
