//! A motif element playing an animation, on the engine's real renderer without a GPU: what it
//! draws on frames with and without a picture.

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::CoordinateSpace;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{
    ElementSource, ElementView, FIGHT_FRAME_ANGLE_FOLLOWS_FACING, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::tests::sprite_file_of;
use crate::views::text::{screen_pixel_shift, MotifFonts};

const SCREEN: UVec2 = UVec2::new(320, 240);
/// Sprite 1,0 is 8 pixels wide and 1,1 is 16, so a quad's width says which shows.
const FIRST_WIDTH: f32 = 8.0;
const SECOND_WIDTH: f32 = 16.0;

/// An element playing action 900, written as `frames`, on a screen of its own.
struct Playing {
    renderer: Renderer,
    images: ScreenImages,
    view: ElementView,
    element: ElementDefinition,
    animations: AnimationFile,
    sprites: std::sync::Arc<mugen_sprites::SpriteFile>,
    state: ElementState,
}

impl Playing {
    fn new(keys: &str, frames: &str) -> Self {
        Self::of(&format!(
            "[Screen]\nelement.anim = 900\n{keys}[Begin Action 900]\n{frames}"
        ))
    }

    /// The element `element` of `[Screen]` in `source_text`, with the file's actions.
    fn of(source_text: &str) -> Self {
        Self::of_screen(source_text, MOTIF_FRAME_ANGLE_FOLLOWS_FACING)
    }

    /// The same, on a screen whose elements' frames turn with their facing as
    /// `frame_angle_follows_facing` says.
    fn of_screen(source_text: &str, frame_angle_follows_facing: bool) -> Self {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: SCREEN,
                projection: Projection::Letterbox,
            })
            .unwrap();
        let text = TextFile::parse(source_text);
        let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "element");
        let animations = AnimationFile::from_text(&text);
        let sprites = sprite_file_of(&[(SpriteId::new(1, 0), 8), (SpriteId::new(1, 1), 16)], |_| 0);
        let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
        let layer = renderer.create_layer(LayerConfig { priority: 0 }).unwrap();
        let fonts = MotifFonts::default();
        let space = CoordinateSpace::fit_width(mugen_geometry::Size::new(SCREEN.x, SCREEN.y), SCREEN.x);
        let source = ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &fonts,
            space,
            perspective: None,
            flip_pixel: MOTIF_FLIP_PIXEL,
            frame_angle_follows_facing,
            right_aligned_shift: screen_pixel_shift(&space),
        };
        let mut view = ElementView::create_on_layer(
            &mut renderer,
            &mut images,
            &mut DrawLayer::from_layer(layer),
            source,
            &element,
            Vec2::ZERO,
        )
        .unwrap();
        view.set_visible(&mut renderer, true).unwrap();
        Self {
            renderer,
            images,
            view,
            element,
            animations,
            sprites,
            state: ElementState::new(),
        }
    }

    /// Runs a tick and shows its frame.
    fn step(&mut self) {
        self.element.step_animation(&self.animations, &mut self.state);
        let frame = self.element.animation_frame(&self.animations, &self.state);
        self.view
            .show_frame(&mut self.renderer, &mut self.images, &self.sprites, frame)
            .unwrap();
    }

    /// Runs a tick and shows its frame, hidden while its time is over, as the fight screen
    /// shows its elements.
    fn step_hiding_when_over(&mut self) {
        self.step();
        self.view
            .hide_when_time_is_over(&mut self.renderer, &self.state)
            .unwrap();
    }

    /// Runs a tick and shows its frame from the action the view found when it was made.
    fn step_by_action(&mut self) {
        self.element.step_animation(&self.animations, &mut self.state);
        self.view
            .show_action_frame(
                &mut self.renderer,
                &mut self.images,
                &self.sprites,
                &self.animations,
                self.state.animation(),
            )
            .unwrap();
    }

    /// The quads the engine would draw.
    fn quads(&mut self) -> Vec<RenderQuad> {
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }

    /// The width of the one picture shown, `None` when none is.
    fn shown_width(&mut self) -> Option<f32> {
        let quads = self.quads();
        assert!(quads.len() <= 1, "{quads:?}");
        quads.first().map(|quad| quad.positions[1].x - quad.positions[0].x)
    }

    /// The width shown on each of `ticks` ticks.
    fn widths(&mut self, ticks: usize) -> Vec<Option<f32>> {
        (0..ticks)
            .map(|_| {
                self.step();
                self.shown_width()
            })
            .collect()
    }
}

#[test]
fn a_blank_first_frame_lets_the_next_one_show() {
    let mut playing = Playing::new("", "-1,-1, 0,0, 2\n1,0, 0,0, 2\n");
    assert_eq!(playing.widths(4), [None, None, Some(FIRST_WIDTH), Some(FIRST_WIDTH)]);
}

#[test]
fn a_blank_frame_hides_the_picture_before_it_till_the_next_one() {
    let mut playing = Playing::new("", "1,0, 0,0, 2\n-1,-1, 0,0, 2\n1,1, 0,0, 2\n-1,-1, 0,0, 2\n");
    assert_eq!(
        playing.widths(8),
        [
            Some(FIRST_WIDTH),
            Some(FIRST_WIDTH),
            None,
            None,
            Some(SECOND_WIDTH),
            Some(SECOND_WIDTH),
            None,
            None
        ]
    );
}

#[test]
fn an_element_hidden_during_a_blank_frame_stays_hidden_when_a_picture_comes() {
    let mut playing = Playing::new("", "-1,-1, 0,0, 1\n1,0, 0,0, 1\n");
    playing.step();
    playing.view.set_visible(&mut playing.renderer, false).unwrap();
    playing.step();
    assert_eq!(playing.shown_width(), None, "its screen hid it");
    playing.view.set_visible(&mut playing.renderer, true).unwrap();
    assert_eq!(playing.shown_width(), Some(FIRST_WIDTH));
}

/// Where [`turned_shape`] writes its element: inside the screen whichever way it is mirrored or
/// turned, as a picture wholly off the screen is not drawn.
const TURNED_AT: &str = "element.offset = 100,100\n";

/// The one quad's corners from its middle, sorted: only how it is turned, not where it is.
fn turned_shape(keys: &str, frames: &str) -> Vec<Vec2> {
    turned_shape_on(MOTIF_FRAME_ANGLE_FOLLOWS_FACING, keys, frames)
}

/// The same, on a screen whose elements' frames turn with their facing as
/// `frame_angle_follows_facing` says.
fn turned_shape_on(frame_angle_follows_facing: bool, keys: &str, frames: &str) -> Vec<Vec2> {
    let source_text = format!("[Screen]\nelement.anim = 900\n{TURNED_AT}{keys}[Begin Action 900]\n{frames}");
    let corners = Playing::of_screen(&source_text, frame_angle_follows_facing).quads()[0].positions;
    let middle = corners.iter().copied().sum::<Vec2>() / corners.len() as f32;
    // Rounded to a thousandth of a pixel, so turns that agree compare equal.
    let mut shape: Vec<Vec2> = corners
        .iter()
        .map(|corner| ((*corner - middle) * 1000.0).round() / 1000.0)
        .collect();
    shape.sort_by(|first, second| first.y.total_cmp(&second.y).then(first.x.total_cmp(&second.x)));
    shape
}

/// A frame turned by 30 degrees, which shows which way it turns: sprite 1,0 is square, so only
/// the turn tells its shapes apart.
const TURNED_FRAME: &str = "1,0, 0,0, -1, , , 1,1, 30\n";

/// Follows Ikemen-GO, whose motif element adds its frame's angle times its facing across: facing
/// the other way, the frame turns the other way; upside down, it turns as it does facing ahead,
/// as the element's vertical facing only mirrors its picture. The frame's own flip mirrors only
/// its picture, not its turn.
#[test]
fn a_frames_angle_is_mirrored_by_the_elements_facing_across_only() {
    let turned = turned_shape("", TURNED_FRAME);
    let other_way = turned_shape("", "1,0, 0,0, -1, , , 1,1, -30\n");
    assert_ne!(turned, other_way);
    assert_eq!(turned_shape("element.facing = -1\n", TURNED_FRAME), other_way);
    assert_eq!(turned_shape("element.vfacing = -1\n", TURNED_FRAME), turned);
    assert_eq!(
        turned_shape("element.facing = -1\nelement.vfacing = -1\n", TURNED_FRAME),
        other_way
    );
    assert_eq!(
        turned_shape("", "1,0, 0,0, -1, H, , 1,1, 30\n"),
        turned,
        "its own flip leaves its turn"
    );
}

/// Follows Ikemen-GO: the element's own angle is added as it is, whichever way the element
/// faces, and only the frame's is mirrored by its facing; so an element turned by 10 playing a
/// frame turned by 30 turns by 40 facing ahead and by 10 - 30 facing the other way.
#[test]
fn an_elements_angle_stays_as_it_is_and_its_frames_is_mirrored_by_its_facing() {
    let element_turned = "element.angle = 10\n";
    let frame_by = |angle: i32| format!("1,0, 0,0, -1, , , 1,1, {angle}\n");
    assert_eq!(
        turned_shape(element_turned, TURNED_FRAME),
        turned_shape("", &frame_by(40))
    );
    assert_eq!(
        turned_shape(&format!("{element_turned}element.facing = -1\n"), TURNED_FRAME),
        turned_shape("", &frame_by(-20))
    );
    assert_ne!(turned_shape("", &frame_by(40)), turned_shape("", &frame_by(-20)));
}

/// Follows Ikemen-GO, whose fight screen draws its animations facing ahead: the frame's angle is
/// never mirrored there, whichever way the element faces.
#[test]
fn a_fight_screen_frames_angle_is_never_mirrored() {
    let follows = FIGHT_FRAME_ANGLE_FOLLOWS_FACING;
    let turned = turned_shape_on(follows, "", TURNED_FRAME);
    assert_eq!(turned_shape_on(follows, "element.facing = -1\n", TURNED_FRAME), turned);
    assert_eq!(
        turned_shape_on(follows, "element.angle = 10\nelement.facing = -1\n", TURNED_FRAME),
        turned_shape_on(follows, "", "1,0, 0,0, -1, , , 1,1, 40\n")
    );
}

/// The left, top, right and bottom of what `quad` covers.
fn bounds(quad: &RenderQuad) -> [f32; 4] {
    let xs = quad.positions.map(|corner| corner.x);
    let ys = quad.positions.map(|corner| corner.y);
    let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
    let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
    [least(xs), least(ys), most(xs), most(ys)]
}

/// Follows Ikemen-GO: a frame flipped by its own `H` or `V` is mirrored about its axis, which
/// stays where its offset puts it, as the offset of a frame that isn't flipped does. Sprite 1,0
/// is 8 pixels square, its axis at its top-left.
#[test]
fn a_frame_flipped_by_itself_keeps_its_axis_where_its_offset_puts_it() {
    let placed = |frames: &str| bounds(&Playing::new("element.offset = 40,20\n", frames).quads()[0]);
    assert_eq!(placed("1,0, 4,2, -1\n"), [44.0, 22.0, 52.0, 30.0]);
    assert_eq!(
        placed("1,0, 4,2, -1, H\n"),
        [36.0, 22.0, 44.0, 30.0],
        "mirrored left of its axis"
    );
    assert_eq!(
        placed("1,0, 4,2, -1, V\n"),
        [44.0, 14.0, 52.0, 22.0],
        "mirrored above its axis"
    );
}

#[test]
fn the_action_found_when_made_shows_each_frame_as_looking_it_up_does() {
    let frames = "1,0, 0,0, 3\n-1,-1, 0,0, 2\n1,1, 12,6, 4, H, , 2,1\nLoopstart\nInterpolate Offset\n\
                  Interpolate Scale\n1,0, -4,2, 3, V\n1,1, 0,0, 2\n";
    let mut looked_up = Playing::new("element.offset = 40,20\n", frames);
    let mut found = Playing::new("element.offset = 40,20\n", frames);
    let positions =
        |playing: &mut Playing| -> Vec<[Vec2; 4]> { playing.quads().iter().map(|quad| quad.positions).collect() };
    let mut shown: Vec<Vec<[Vec2; 4]>> = Vec::new();
    for tick in 0..30 {
        looked_up.step();
        found.step_by_action();
        let drawn = positions(&mut found);
        assert_eq!(positions(&mut looked_up), drawn, "tick {tick}");
        if !shown.contains(&drawn) {
            shown.push(drawn);
        }
    }
    // Both pictures, a blank, and the offset and scale moving between them: the test sees them.
    assert!(shown.contains(&Vec::new()));
    assert!(shown.len() > 6, "{shown:?}");
}

#[test]
fn an_element_whose_time_is_over_is_hidden_till_it_is_started_again() {
    let mut playing = Playing::new("element.displaytime = 3\n", "1,0, 0,0, 2\n1,1, 0,0, 2\n");
    let widths: Vec<Option<f32>> = (0..5)
        .map(|_| {
            playing.step_hiding_when_over();
            playing.shown_width()
        })
        .collect();
    assert_eq!(
        widths,
        [Some(FIRST_WIDTH), Some(FIRST_WIDTH), Some(SECOND_WIDTH), None, None],
        "three ticks drawn, then hidden"
    );
    playing.state.start_again();
    playing.step_hiding_when_over();
    assert_eq!(playing.shown_width(), Some(FIRST_WIDTH), "from its first frame again");
}

#[test]
fn an_action_the_file_lacks_shows_the_sprite_written_beside_it() {
    let mut fallen_back = Playing::of("[Screen]\nelement.anim = 99\nelement.spr = 1,1\n");
    fallen_back.step();
    assert_eq!(fallen_back.shown_width(), Some(SECOND_WIDTH), "sprite 1,1");
    let mut played = Playing::of("[Screen]\nelement.anim = 99\nelement.spr = 1,1\n[Begin Action 99]\n1,0, 0,0, 2\n");
    played.step();
    assert_eq!(
        played.shown_width(),
        Some(FIRST_WIDTH),
        "the action, when the file has it"
    );
    let mut nothing = Playing::of("[Screen]\nelement.anim = 99\n");
    nothing.step();
    assert_eq!(nothing.shown_width(), None, "no sprite to fall back on");
}
