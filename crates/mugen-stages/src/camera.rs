//! [`Camera`]: where the camera is, how it follows players, and how far it zooms.

use mugen_geometry::{GameVector, LocalScale, StageSpace, Vec2};

use crate::{HeightFollowing, StageCamera};

/// The width some of the camera's speeds are fixed against, whatever the stage says.
const SPEED_REFERENCE_WIDTH: f32 = 320.0;
/// How far the edges of the screen always move per step towards their targets, over
/// [`SPEED_REFERENCE_WIDTH`], landing on them when nearer. Follows Ikemen-GO.
const EDGE_SPEED: f32 = 0.1;
/// Which part of the way to its target an edge moves per step, before that. Follows Ikemen-GO.
const EDGE_EASING: f32 = 0.05;
/// How far the height moves per step towards its target in `verticalfollow` mode, over
/// [`SPEED_REFERENCE_WIDTH`]. Follows Ikemen-GO.
const HEIGHT_SPEED: f32 = 0.5;
/// How near its target the height lands on it in `verticalfollow` mode, over
/// [`SPEED_REFERENCE_WIDTH`]; further, it hurries. Follows Ikemen-GO.
const HEIGHT_LANDING_DISTANCE: f32 = 5.5;
/// What part of the distance `verticalfollow` hurries by.
const HEIGHT_HURRY_DIVISOR: f32 = 10.0;
/// What part of the old `verticalfollow` height target each step keeps, the new one giving the
/// rest. Follows Ikemen-GO.
const HEIGHT_TARGET_KEPT: f32 = 0.85;
/// How near the new target the eased one lands on it, in game units. Follows Ikemen-GO, which
/// measures it in output pixels; in game units, every peer agrees whatever it draws at.
const HEIGHT_TARGET_LANDING: f32 = 1.0;
/// What part of the way to its target the height moves per step when following by tensions
/// (`tensionhigh` and `tensionlow`). Follows Ikemen-GO.
const TENSION_HEIGHT_SHARE: f32 = 0.5;
/// How far it then moves on, over [`SPEED_REFERENCE_WIDTH`], landing on its target when nearer.
/// Follows Ikemen-GO.
const TENSION_HEIGHT_STEP: f32 = 2.5;
/// How near what it is going to the `Zoom` controller's close-up lands on it, where it looks and
/// in scale. Follows Ikemen-GO.
const CLOSE_UP_LANDING: f32 = 0.001;
/// A close-up's lag from which it stays where it is. Follows Ikemen-GO.
const FROZEN_LAG: f32 = 1.0;
/// The scale of a close-up showing all the camera shows.
const FULL_VIEW: f32 = 1.0;
/// What [`Camera::fold`] hands on for a close-up asked for nothing, and before one asked for.
const NO_ZOOM_REQUEST: u64 = 0;
const A_ZOOM_REQUEST: u64 = 1;
/// The words [`Camera::fold`] hands on for whether it has followed anyone yet on an axis.
const NOTHING_FOLLOWED: u64 = 0;
const SOMETHING_FOLLOWED: u64 = 1;

/// A float's bits as a word, every NaN as the same one, whatever bits the target's arithmetic
/// gave it.
fn float_word(value: f32) -> u64 {
    let value = if value.is_nan() { f32::NAN } else { value };
    u64::from(value.to_bits())
}

/// The numbers of a stage's `[Camera]` in game units, which don't change in a fight.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CameraRules {
    /// `GameWidth`, what the screen shows at a zoom of 1.
    width: f32,
    /// `GameHeight`, which says how close the camera comes when it follows by tensions.
    height: f32,
    /// The camera's zoom when it is closest (`zoomin`) and furthest (`zoomout`). Both are 1 on a
    /// stage that doesn't zoom.
    zoom_in: f32,
    zoom_out: f32,
    tension: f32,
    floor_tension: f32,
    height_following: HeightFollowing,
    /// How far the screen's edges can go: the stage's bounds, and half of what it shows zoomed
    /// out furthest.
    left_limit: f32,
    right_limit: f32,
    bound_low: f32,
    bound_high: f32,
    /// `screenleft` and `screenright`: how far inside the screen's edges the outermost players
    /// are kept when the camera has to zoom out as far as it goes.
    screen_left: f32,
    screen_right: f32,
    edge_speed: f32,
    height_speed: f32,
    height_landing_distance: f32,
    tension_height_step: f32,
    /// What a player on the floor is at, for following by tensions: the floor less what is
    /// cut off the top.
    floor_on_screen: f32,
}

impl CameraRules {
    /// Hands `fold` every number of the rules, each as a 64-bit word in a fixed order, for a
    /// hash of the state they are part of: a float as its bits, with every NaN as one.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self {
            width,
            height,
            zoom_in,
            zoom_out,
            tension,
            floor_tension,
            height_following,
            left_limit,
            right_limit,
            bound_low,
            bound_high,
            screen_left,
            screen_right,
            edge_speed,
            height_speed,
            height_landing_distance,
            tension_height_step,
            floor_on_screen,
        } = self;
        let (way, following) = match height_following {
            HeightFollowing::Share(share) => (0, [*share, 0.0]),
            HeightFollowing::Tensions { high, low } => (1, [*high, *low]),
        };
        fold(way);
        for value in following {
            fold(float_word(value));
        }
        for value in [
            width,
            height,
            zoom_in,
            zoom_out,
            tension,
            floor_tension,
            left_limit,
            right_limit,
            bound_low,
            bound_high,
            screen_left,
            screen_right,
            edge_speed,
            height_speed,
            height_landing_distance,
            tension_height_step,
            floor_on_screen,
        ] {
            fold(float_word(*value));
        }
    }

    /// The rules of a stage in a game `game_size` big, whose stage coordinates are worth
    /// `scale`. `floor_on_screen` is where the floor is shown, in game units from the top. They
    /// keep nobody inside the screen's edges: see
    /// [`with_screen_margins`](Self::with_screen_margins).
    pub fn new(
        camera: &StageCamera,
        scale: LocalScale<StageSpace>,
        game_size: mugen_geometry::Size,
        floor_on_screen: f64,
    ) -> Self {
        let game_width = game_size.width;
        let width = game_width as f32;
        let in_game = |length: i32| scale.length_to_game(length as f64);
        let half = (width / camera.zoom_out) as f64 * 0.5;
        let per_reference = |value: f32| width / SPEED_REFERENCE_WIDTH * value;
        Self {
            width,
            height: game_size.height as f32,
            zoom_in: camera.zoom_in,
            zoom_out: camera.zoom_out,
            // A negative one would have the camera lose sight of players.
            tension: in_game(camera.tension.max(0)) as f32,
            floor_tension: in_game(camera.floor_tension) as f32,
            height_following: match camera.height_following {
                HeightFollowing::Share(share) => HeightFollowing::Share(share),
                HeightFollowing::Tensions { high, low } => HeightFollowing::Tensions {
                    high: scale.length_to_game(high as f64) as f32,
                    low: scale.length_to_game(low as f64) as f32,
                },
            },
            left_limit: (in_game(camera.bound_left) - half) as f32,
            right_limit: (in_game(camera.bound_right) + half) as f32,
            bound_low: in_game(camera.bound_low) as f32,
            bound_high: in_game(camera.bound_high) as f32,
            screen_left: 0.0,
            screen_right: 0.0,
            edge_speed: per_reference(EDGE_SPEED),
            height_speed: per_reference(HEIGHT_SPEED),
            height_landing_distance: per_reference(HEIGHT_LANDING_DISTANCE),
            tension_height_step: per_reference(TENSION_HEIGHT_STEP),
            floor_on_screen: floor_on_screen as f32,
        }
    }

    /// The same rules, keeping a stage's `screenleft` and `screenright`, in its coordinates worth
    /// `scale`, between the outermost players and the screen's edges when the camera has to zoom
    /// out as far as it goes.
    pub fn with_screen_margins(self, scale: LocalScale<StageSpace>, screen_left: i32, screen_right: i32) -> Self {
        let in_game = |length: i32| scale.length_to_game(length as f64) as f32;
        Self {
            screen_left: in_game(screen_left),
            screen_right: in_game(screen_right),
            ..self
        }
    }

    /// How much the camera shows across when it is furthest out.
    fn zoom_out_width(&self) -> f32 {
        self.width / self.zoom_out
    }

    /// The least scale the `Zoom` controller's close-up draws at: one that shows no more of the
    /// stage than its limits across, nor than its bounds and the room above and below the floor's
    /// line down. Follows Ikemen-GO.
    fn least_close_up_scale(&self) -> f32 {
        let across = self.right_limit - self.left_limit;
        let down = self.bound_low.max(self.bound_high) - self.bound_high + self.height;
        (self.width / across).max(self.height / down)
    }
}

/// What the camera wants to know about a player, in game units. Plain values, so a camera never
/// holds on to a player. Follows Ikemen-GO in what each is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CameraSubject {
    pub position: GameVector,
    /// How far it moves across the screen this tick, which the edge on its side keeps pace with:
    /// which way it moves on the screen, not which way it faces. It is its own velocity while it
    /// can move. While it can't (paused, `PosFreeze`, or bound to another), it is the velocity of
    /// what it is bound to, or 0.
    pub velocity_x: f64,
    /// How far past `position` its left and right edges are: its `Width` edges, as they are,
    /// turned to the screen by which way it faces.
    pub edge_left: f64,
    pub edge_right: f64,
    /// `ScreenBound`'s `movecamera`: whether the camera follows it across and up and down.
    pub moves_camera_x: bool,
    pub moves_camera_y: bool,
}

impl CameraSubject {
    fn left_edge(&self) -> f64 {
        self.position.x - self.edge_left
    }

    fn right_edge(&self) -> f64 {
        self.position.x + self.edge_right
    }

    /// Whether the camera follows it up and down: one at an endless height is left out. Follows
    /// Ikemen-GO.
    fn followed_up_and_down(&self) -> bool {
        self.moves_camera_y && self.position.y.is_finite()
    }
}

/// What the camera follows across on a tick: the outermost edges of those that move it across,
/// and how fast the players they belong to move on the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FollowedAcross {
    leftest: f32,
    rightest: f32,
    velocities: EdgeVelocities,
}

impl FollowedAcross {
    /// The same edges, with nobody moving them: what a tick with nobody moving the camera across
    /// follows.
    fn at_rest(self) -> Self {
        Self {
            velocities: EdgeVelocities::AT_REST,
            ..self
        }
    }
}

/// What the camera follows up and down on a tick: the highest and lowest of those it follows
/// up and down, above the floor being negative.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FollowedHeight {
    highest: f32,
    lowest: f32,
}

/// What the camera follows on a tick, across and up and down.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Followed {
    across: FollowedAcross,
    height: FollowedHeight,
}

/// What `subjects` give the camera to follow on each axis, the earlier one winning ties: `None`
/// on an axis nobody moves the camera on.
fn followed_on_each_axis(subjects: &[CameraSubject]) -> (Option<FollowedAcross>, Option<FollowedHeight>) {
    let mut left: Option<&CameraSubject> = None;
    let mut right: Option<&CameraSubject> = None;
    let mut top: Option<&CameraSubject> = None;
    let mut bottom: Option<&CameraSubject> = None;
    for subject in subjects {
        if subject.moves_camera_x {
            if left.is_none_or(|known| known.left_edge() > subject.left_edge()) {
                left = Some(subject);
            }
            if right.is_none_or(|known| known.right_edge() < subject.right_edge()) {
                right = Some(subject);
            }
        }
        if subject.followed_up_and_down() {
            if top.is_none_or(|known| known.position.y > subject.position.y) {
                top = Some(subject);
            }
            if bottom.is_none_or(|known| known.position.y < subject.position.y) {
                bottom = Some(subject);
            }
        }
    }
    let across = left.zip(right).map(|(left, right)| FollowedAcross {
        leftest: left.left_edge() as f32,
        rightest: right.right_edge() as f32,
        velocities: EdgeVelocities {
            left: left.velocity_x as f32,
            right: right.velocity_x as f32,
        },
    });
    let height = top.zip(bottom).map(|(top, bottom)| FollowedHeight {
        highest: top.position.y as f32,
        lowest: bottom.position.y as f32,
    });
    (across, height)
}

/// What the `Zoom` controller asks for on a tick, in game units. A close-up lasts for the ticks
/// it is asked on; the last request of a tick is the one it follows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoomRequest {
    /// Where the close-up looks, from where the camera looks: the camera's position moved by
    /// this, whatever the scale. Follows Ikemen-GO.
    pub position: Vec2,
    /// How much closer it comes.
    pub scale: f32,
    /// How much the close-up lags behind where it is going each tick.
    pub lag: f32,
}

/// The `Zoom` controller's close-up within what the camera shows. It is drawn only: no rule of
/// the fight sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct CloseUp {
    /// What was asked on this tick, if anything.
    request: Option<ZoomRequest>,
    /// Where it looks, from where the camera looks: as far as it has come towards what was asked,
    /// then held within what the camera shows.
    looked_at: Vec2,
    /// How much closer it is, as far as it has come towards what was asked.
    scale: f32,
    /// How much closer it is drawn than the camera: `scale`, but never wider than what the camera
    /// shows nor than the stage's limits.
    shown_scale: f32,
}

impl CloseUp {
    /// None, showing all the camera shows.
    const NONE: Self = Self {
        request: None,
        looked_at: Vec2::ZERO,
        scale: FULL_VIEW,
        shown_scale: FULL_VIEW,
    };
}

/// How the camera turns positions on the stage into the output on a tick, for whatever draws
/// them or answers where they are on the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CameraView {
    /// Where the camera looks, as [`Camera::position`] says.
    pub position: GameVector,
    /// The camera's zoom, `CameraZoom`.
    pub zoom: f32,
    /// Output pixels per game unit on the stage, with the `Zoom` controller's close-up: the
    /// camera's zoom times how much closer the close-up is drawn. 1 when nothing zooms.
    pub scale: f32,
    /// How far the close-up moves what is on the stage up and left, in output pixels, past
    /// where the camera's position and zoom alone would draw it. A position is drawn `scale`
    /// times as far across from where the camera looks as it is, about the middle of the screen,
    /// and its height times `scale` less the camera's height times `zoom` down from the floor,
    /// both less this. Follows Ikemen-GO, for which the close-up moves where the camera looks:
    /// across, by where the close-up looks at `scale`; down, by the camera's height and where the
    /// close-up looks at `scale`, less the camera's height at `zoom`. Zero without a close-up.
    pub pan: Vec2,
    /// How far down the floor is drawn from where `zoffset` puts it: by
    /// the element `zoffsetlink` follows. The camera doesn't know it: whoever has the stage's
    /// background state adds it with [`with_floor_shift`](Self::with_floor_shift).
    pub floor_shift: f64,
}

impl CameraView {
    /// Whether nothing zooms or pans: what is drawn is where it is.
    pub fn is_unit(&self) -> bool {
        self.scale == 1.0 && self.zoom == 1.0 && self.pan == Vec2::ZERO
    }

    /// The same view with the floor drawn `floor_shift` game units lower.
    pub fn with_floor_shift(self, floor_shift: f64) -> Self {
        Self { floor_shift, ..self }
    }
}

/// The part of the camera that changes, in game units, the same on every peer. It says what
/// part of the fight is on the screen and nothing about the output, and takes where players
/// are as plain values. Follows Ikemen-GO: all of it is single precision, stored and worked out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    /// The screen's edges now.
    pub left: f32,
    pub right: f32,
    /// Where the edges are going. Players are held by the edges, where the camera is now.
    pub target_left: f32,
    pub target_right: f32,
    /// The height it is at, above the floor being negative.
    pub height: f32,
    target_height: f32,
    /// `CameraZoom`: the screen's width over what the camera shows of it.
    pub zoom: f32,
    close_up: CloseUp,
    /// Whether a tick has followed players since it was set up, if only nobody: the first snaps
    /// its edges and height to their targets, and from then on it smooths. Follows Ikemen-GO.
    has_followed: bool,
    /// What it last followed across, at rest, and up and down: what a tick with nobody moving it
    /// on that axis follows. `None` until someone has.
    last_followed_across: Option<FollowedAcross>,
    last_followed_height: Option<FollowedHeight>,
}

/// How fast the followed players furthest left and right move on the screen, which an edge
/// keeps pace with.
#[derive(Clone, Copy, PartialEq, Debug)]
struct EdgeVelocities {
    left: f32,
    right: f32,
}

impl EdgeVelocities {
    /// Neither moving.
    const AT_REST: Self = Self { left: 0.0, right: 0.0 };
}

/// Where the screen's left and right edges are, or are going, in game units.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Edges {
    left: f32,
    right: f32,
}

impl Edges {
    /// `width` across about `middle`.
    fn around(middle: f32, width: f32) -> Self {
        let half = width * 0.5;
        Self {
            left: middle - half,
            right: middle + half,
        }
    }

    fn width(self) -> f32 {
        self.right - self.left
    }

    fn middle(self) -> f32 {
        (self.left + self.right) * 0.5
    }
}

impl Camera {
    /// Hands `fold` everything the camera holds, the close-up included, each as a 64-bit word in
    /// a fixed order, for a hash of the state it is part of: a float as its bits, with every NaN
    /// as one.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self {
            left,
            right,
            target_left,
            target_right,
            height,
            target_height,
            zoom,
            close_up,
            has_followed,
            last_followed_across,
            last_followed_height,
        } = self;
        for value in [left, right, target_left, target_right, height, target_height, zoom] {
            fold(float_word(*value));
        }
        let CloseUp {
            request,
            looked_at,
            scale,
            shown_scale,
        } = close_up;
        match request {
            None => fold(NO_ZOOM_REQUEST),
            Some(ZoomRequest { position, scale, lag }) => {
                fold(A_ZOOM_REQUEST);
                for value in [position.x, position.y, *scale, *lag] {
                    fold(float_word(value));
                }
            }
        }
        for value in [looked_at.x, looked_at.y, *scale, *shown_scale] {
            fold(float_word(value));
        }
        fold(u64::from(*has_followed));
        match last_followed_across {
            None => fold(NOTHING_FOLLOWED),
            Some(FollowedAcross {
                leftest,
                rightest,
                velocities,
            }) => {
                fold(SOMETHING_FOLLOWED);
                for value in [*leftest, *rightest, velocities.left, velocities.right] {
                    fold(float_word(value));
                }
            }
        }
        match last_followed_height {
            None => fold(NOTHING_FOLLOWED),
            Some(FollowedHeight { highest, lowest }) => {
                fold(SOMETHING_FOLLOWED);
                for value in [*highest, *lowest] {
                    fold(float_word(value));
                }
            }
        }
    }

    /// A camera where a stage says it starts, in a game `game_width` wide, zoomed as `startzoom`
    /// says. Like the stage's other camera values, `startx` and `starty` go through its scale,
    /// so a stage starts in the same place at any size.
    pub fn new(stage_camera: &StageCamera, scale: LocalScale<StageSpace>, game_width: u32) -> Self {
        let middle = scale.length_to_game(stage_camera.start.x as f64) as f32;
        let height = scale.length_to_game(stage_camera.start.y as f64) as f32;
        let zoom = stage_camera.start_zoom;
        let half = game_width as f32 * 0.5 / zoom;
        let (left, right) = (middle - half, middle + half);
        Self {
            left,
            right,
            target_left: left,
            target_right: right,
            height,
            target_height: height,
            zoom,
            close_up: CloseUp::NONE,
            has_followed: false,
            last_followed_across: None,
            last_followed_height: None,
        }
    }

    /// The height it is going to, above the floor being negative.
    pub fn target_height(&self) -> f32 {
        self.target_height
    }

    /// Where it looks: `CameraPos`, from the middle of the stage and the floor.
    pub fn position(&self) -> GameVector {
        GameVector::new(self.middle() as f64, self.height as f64)
    }

    /// Where the view looks: where the camera looks ([`position`](Self::position)), moved by
    /// where the `Zoom` controller's close-up looks from it. What a stage's background scrolls
    /// by, so its elements and windows follow a close-up by their `delta` and `windowdelta` as
    /// they follow any move of the camera. Follows Ikemen-GO, whose close-up moves the camera's
    /// position itself.
    pub fn view_position(&self) -> GameVector {
        let looked_at = self.close_up.looked_at;
        GameVector::new((self.middle() + looked_at.x) as f64, (self.height + looked_at.y) as f64)
    }

    /// The middle of the edges.
    fn middle(&self) -> f32 {
        (self.left + self.right) * 0.5
    }

    /// Half of what the camera shows across, in game units: how far the screen's edges are from
    /// where it looks, for the rules that ask, which see its zoom and not the close-up.
    pub fn half_width(&self, game_width: u32) -> f64 {
        game_width as f64 / self.zoom as f64 * 0.5
    }

    /// How it turns positions into the output now, with the `Zoom` controller's close-up.
    pub fn view(&self) -> CameraView {
        let scale = self.view_scale();
        let looked_at = self.close_up.looked_at;
        let height = self.height;
        CameraView {
            position: self.position(),
            zoom: self.zoom,
            scale,
            pan: Vec2::new(looked_at.x * scale, (height + looked_at.y) * scale - height * self.zoom),
            floor_shift: 0.0,
        }
    }

    /// The view's scale: the camera's zoom times how much closer the close-up is drawn.
    fn view_scale(&self) -> f32 {
        self.zoom * self.close_up.shown_scale
    }

    /// What the `Zoom` controller asks for on this tick. The last request of a tick is the one
    /// the close-up follows.
    pub fn request_zoom(&mut self, request: ZoomRequest) {
        self.close_up.request = Some(request);
    }

    /// Forgets what the close-up was asked, as a tick begins: a close-up lasts for the ticks it
    /// is asked on.
    pub fn clear_zoom_request(&mut self) {
        self.close_up.request = None;
    }

    /// Moves the close-up once the camera has made its last step of a tick. Follows Ikemen-GO:
    /// asked for one, where it looks and its scale each come all of the way but the lag towards
    /// what was asked ([`lagged`]). It is drawn no wider than the camera shows, nor than shows
    /// past the stage's limits and bounds. Where it looks is then held so that what it shows is
    /// within what the camera shows, across and above and below the floor's line, and within the
    /// stage's limits and bounds. Asked for nothing, it goes back to all the camera shows at once.
    pub fn update_close_up(&mut self, rules: &CameraRules) {
        let Some(request) = self.close_up.request else {
            self.close_up = CloseUp::NONE;
            return;
        };
        let (zoom, middle, height) = (self.zoom, self.middle(), self.height);
        let close_up = &mut self.close_up;
        let lag = request.lag;
        let goal = request.position;
        let looked_at = Vec2::new(
            lagged(close_up.looked_at.x, goal.x, lag),
            lagged(close_up.looked_at.y, goal.y, lag),
        );
        close_up.scale = lagged(close_up.scale, request.scale, lag);
        let shown = (close_up.scale * zoom).max(zoom).max(rules.least_close_up_scale());
        close_up.shown_scale = shown / zoom;
        // What the camera shows past what the close-up shows, as a part of the screen.
        let room = (1.0 / zoom - 1.0 / shown).max(0.0);
        let half_width = rules.width * 0.5;
        let above = rules.floor_on_screen;
        let below = rules.height - above;
        let across = half_width * room;
        let x = middle + held_between(looked_at.x, -across, across);
        let x = held_between(
            x,
            rules.left_limit + half_width / shown,
            rules.right_limit - half_width / shown,
        );
        let y = height + held_between(looked_at.y, -above * room, below * room);
        let y = held_between(
            y,
            rules.bound_high - above + above / shown,
            rules.bound_low.max(rules.bound_high) + below - below / shown,
        );
        close_up.looked_at = Vec2::new(x - middle, y - height);
    }

    /// How many steps it moves in on a tick. Follows Ikemen-GO.
    const STEPS_PER_TICK: usize = 3;

    /// A tick of the camera after `subjects`, once every player has run and hits are found. It
    /// works out where its edges and height should go from where it is as it begins, and then
    /// moves there in [`STEPS_PER_TICK`](Self::STEPS_PER_TICK) steps: at once on the first tick
    /// after it is set up, and smoothly after it. With nobody moving it at all, it stays where it
    /// is, and that first tick is spent all the same. With nobody on one axis only, that axis
    /// follows what it last followed there (see [`Camera::followed`]).
    ///
    /// With `verticalfollow`, the height target eases towards the newly worked out one on every
    /// step but those of that first tick, which take it at once. Follows Ikemen-GO, whose camera
    /// skips its smoothing only on that first move and asks nothing of the round's phase.
    pub fn follow(&mut self, rules: &CameraRules, subjects: &[CameraSubject]) {
        let snaps = !std::mem::replace(&mut self.has_followed, true);
        let Some(followed) = self.followed(subjects) else {
            return;
        };
        let start = Edges {
            left: self.left,
            right: self.right,
        };
        let target_zoom = self.update_targets(rules, &followed, start);
        let highest = followed.height.highest;
        for _ in 0..Self::STEPS_PER_TICK {
            self.target_height = match rules.height_following {
                HeightFollowing::Share(share) => {
                    let target = share * (rules.floor_tension + highest);
                    if snaps {
                        target
                    } else {
                        eased_height_target(self.target_height, target)
                    }
                }
                // The height that has the highest player that far below the top of the screen at
                // the zoom it comes to: the floor's line on the screen at that zoom, and the
                // highest player less `tensionhigh`. Follows Ikemen-GO.
                HeightFollowing::Tensions { high, .. } => rules.floor_on_screen / target_zoom + (highest - high),
            };
            self.move_edges(rules, followed.across.velocities, start, snaps);
            self.move_height(rules, snaps);
        }
    }

    /// What a tick follows: on each axis, those that move the camera on it. An axis nobody moves
    /// it on follows what it last followed there, its edges' players then at rest, while the
    /// other follows its players: a player that stops moving the camera across goes on being
    /// followed up and down by the others, and the camera across stays on the last edges seen.
    /// With nobody on either axis, or on an axis nobody has moved it on yet, it follows nothing
    /// and stays. Follows Ikemen-GO, which keeps the last extremes axis by axis.
    fn followed(&mut self, subjects: &[CameraSubject]) -> Option<Followed> {
        let (across, height) = followed_on_each_axis(subjects);
        if across.is_none() && height.is_none() {
            return None;
        }
        if let Some(across) = across {
            self.last_followed_across = Some(across.at_rest());
        }
        if let Some(height) = height {
            self.last_followed_height = Some(height);
        }
        Some(Followed {
            across: across.or(self.last_followed_across)?,
            height: height.or(self.last_followed_height)?,
        })
    }

    /// Where the screen's edges should go to keep what is followed in view, worked out from where
    /// they are before the tick's first step, `start`, and the zoom they come to. Follows
    /// Ikemen-GO: the followed players push the edges by the tension ([`pushed_by_tension`]); a
    /// view wider than `zoomout` allows comes in ([`within_zoom_out`]); the camera comes closer
    /// when the players are inside the tension ([`brought_closer`]); and following by tensions,
    /// the edges are as far apart as the zoom shows ([`at_zoom`]).
    fn update_targets(&mut self, rules: &CameraRules, followed: &Followed, start: Edges) -> f32 {
        let FollowedAcross { leftest, rightest, .. } = followed.across;
        let mut target = pushed_by_tension(rules, start, leftest, rightest);
        if rules.width / target.width() < rules.zoom_out {
            target = within_zoom_out(rules, target, leftest, rightest);
        }
        let closest = closest_zoom(rules, followed);
        target = brought_closer(rules, target, leftest, rightest, closest, self.zoom);
        let zoom = (rules.width / target.width()).min(closest);
        if matches!(rules.height_following, HeightFollowing::Tensions { .. }) {
            target = at_zoom(rules, target, zoom);
        }
        self.target_left = target.left;
        self.target_right = target.right;
        zoom
    }

    /// One step of the edges towards their targets, at once as a round starts, keeping pace with
    /// the players furthest left and right as they move from where the edges were before the
    /// tick's first step, `start`. The zoom is then as far as the edges are apart, no closer than
    /// `zoomin` and no further than `zoomout`: past either, the edges are set as far apart as that
    /// zoom shows, about their middle. Follows Ikemen-GO. They are then kept within the stage's
    /// limits ([`stay_within_limits`]).
    fn move_edges(&mut self, rules: &CameraRules, velocities: EdgeVelocities, start: Edges, snaps: bool) {
        if snaps {
            self.left = self.target_left;
            self.right = self.target_right;
        } else {
            self.left = followed_edge(rules, self.left, self.target_left, start.left, velocities);
            self.right = followed_edge(rules, self.right, self.target_right, start.right, velocities);
        }
        let mut edges = Edges {
            left: self.left,
            right: self.right,
        };
        let apart = rules.width / edges.width();
        let zoom = apart.min(rules.zoom_in).max(rules.zoom_out);
        if zoom != apart {
            edges = Edges::around(edges.middle(), rules.width / zoom);
        }
        let edges = stay_within_limits(rules, edges);
        self.left = edges.left;
        self.right = edges.right;
        self.zoom = zoom;
    }

    fn move_height(&mut self, rules: &CameraRules, snaps: bool) {
        match rules.height_following {
            _ if snaps => self.height = self.target_height,
            HeightFollowing::Share(share) => self.follow_height(rules, share),
            HeightFollowing::Tensions { .. } => self.follow_height_by_tensions(rules),
        }
        if rules.bound_low < self.height {
            self.height = rules.bound_low;
        }
        if rules.bound_high > self.height {
            self.height = rules.bound_high;
        }
    }

    /// Follows Ikemen-GO: near its target the height lands on it; further, it moves by the
    /// height speed and then by `verticalfollow` over [`HEIGHT_HURRY_DIVISOR`] of what is left.
    fn follow_height(&mut self, rules: &CameraRules, share: f32) {
        let target = self.target_height;
        let hurry = share / HEIGHT_HURRY_DIVISOR;
        if (self.height - target).abs() < rules.height_landing_distance {
            self.height = target;
        } else if self.height > target {
            self.height -= rules.height_speed;
            self.height -= (self.height - target) * hurry;
        } else {
            self.height += rules.height_speed;
            self.height += (target - self.height) * hurry;
        }
    }

    /// Follows Ikemen-GO: the height moves part of the way to its target, then lands on it when
    /// near, or else moves on by a step.
    fn follow_height_by_tensions(&mut self, rules: &CameraRules) {
        let target = self.target_height;
        let step = rules.tension_height_step;
        let height = self.height + (target - self.height) * TENSION_HEIGHT_SHARE;
        self.height = if (target - height).abs() < step {
            target
        } else if target - height > step {
            height + step
        } else {
            height - step
        };
    }
}

/// The `verticalfollow` height target, from the one it had towards the newly worked out one.
/// Follows Ikemen-GO: it keeps most of the old one, and lands on the new one when near.
fn eased_height_target(old: f32, new: f32) -> f32 {
    let eased = old * HEIGHT_TARGET_KEPT + new * (1.0 - HEIGHT_TARGET_KEPT);
    if (new - eased).abs() < HEIGHT_TARGET_LANDING {
        new
    } else {
        eased
    }
}

/// An edge `at` one step on towards `target`, where it was `tick_start` as the tick began.
/// Follows Ikemen-GO: it moves a share of the way and then by the edge speed, landing on the
/// target when near. When that moves it less this tick than the player furthest that way
/// moves, it moves as far as that player, without passing the target: the right one paces
/// both edges going right, the left one going left.
fn followed_edge(rules: &CameraRules, at: f32, target: f32, tick_start: f32, velocities: EdgeVelocities) -> f32 {
    let step = rules.edge_speed;
    let mut edge = at + (target - at) * EDGE_EASING;
    let left_to_go = target - edge;
    if left_to_go.abs() <= step {
        edge = target;
    } else if left_to_go > 0.0 {
        edge += step;
    } else {
        edge -= step;
    }
    let moved = edge - tick_start;
    if moved > 0.0 && moved < velocities.right {
        edge = (tick_start + velocities.right).min(target);
    } else if moved < 0.0 && moved > velocities.left {
        edge = (tick_start + velocities.left).max(target);
    }
    edge
}

/// The edges `start` pushed by the followed players, whose outermost edges are at `leftest` and
/// `rightest`, past the tension from either side. Follows Ikemen-GO: the edge on the side pressed
/// goes to keep the tension from that player, within the stage's limits, and the other edge goes
/// as far with it as keeps the tension from the player furthest on its own side. The left side
/// is seen to first.
fn pushed_by_tension(rules: &CameraRules, start: Edges, leftest: f32, rightest: f32) -> Edges {
    let tension = rules.tension;
    let mut target = start;
    if leftest < start.left + tension {
        target.left = (leftest - tension).max(rules.left_limit);
        let moved = start.left - target.left;
        target.right = (start.right - moved).max((rightest + tension).min(rules.right_limit));
    } else if rightest > start.right - tension {
        target.right = (rightest + tension).min(rules.right_limit);
        let moved = start.right - target.right;
        target.left = (start.left - moved).min((leftest - tension).max(rules.left_limit));
    }
    target
}

/// `target`, wider than `zoomout` shows, brought in to that width. Follows Ikemen-GO: it comes in
/// first on the side the followed players press less into the tension, by as much as they press
/// the other side more, then evenly from both. It then moves to keep `screenleft` and
/// `screenright` between the outermost players and the screen's edges, as far as the stage's
/// limits allow.
fn within_zoom_out(rules: &CameraRules, mut target: Edges, leftest: f32, rightest: f32) -> Edges {
    let tension = rules.tension;
    let pressed_left = (target.left + tension - leftest).max(0.0);
    let pressed_right = (rightest - (target.right - tension)).max(0.0);
    let mut excess = target.width() - rules.zoom_out_width();
    if pressed_left > pressed_right {
        let first = (pressed_left - pressed_right).min(excess);
        target.right -= first;
        excess -= first;
    } else if pressed_right > pressed_left {
        let first = (pressed_right - pressed_left).min(excess);
        target.left += first;
        excess -= first;
    }
    target.left += excess * 0.5;
    target.right -= excess * 0.5;
    within_screen_margins(rules, target, leftest, rightest)
}

/// `target` moved to keep `screenleft` and `screenright` between the outermost players and the
/// screen's edges, as far as the stage's limits allow. When both sides are short of it, it moves
/// by what the left lacks less what the right lacks. Follows Ikemen-GO.
fn within_screen_margins(rules: &CameraRules, mut target: Edges, leftest: f32, rightest: f32) -> Edges {
    let room_left = leftest - target.left;
    let room_right = target.right - rightest;
    let right_lack = (rules.screen_right - room_right).min(rules.right_limit - target.right);
    if room_left < rules.screen_left {
        let mut shift = (rules.screen_left - room_left).min(target.left - rules.left_limit);
        if room_right < rules.screen_right {
            shift -= right_lack;
        }
        target.left -= shift;
        target.right -= shift;
    } else if room_right < rules.screen_right {
        target.left += right_lack;
        target.right += right_lack;
    }
    target
}

/// How close the camera may come: `zoomin`. Following by tensions, it comes no closer than
/// shows what it follows from `tensionhigh` above the highest player to `tensionlow` below the
/// lowest, within `zoomout` and `zoomin`. Follows Ikemen-GO.
fn closest_zoom(rules: &CameraRules, followed: &Followed) -> f32 {
    let HeightFollowing::Tensions { high, low } = rules.height_following else {
        return rules.zoom_in;
    };
    let top = followed.height.highest - high;
    let bottom = followed.height.lowest + low;
    (rules.height / (bottom - top)).max(rules.zoom_out).min(rules.zoom_in)
}

/// `target` brought in towards the followed players so the camera comes closer, when what it
/// shows is wider than `closest` shows. Follows Ikemen-GO: each edge comes in as far as keeps the
/// tension from the player furthest on its side, both by less in proportion when that would be
/// closer than `closest`, and only when that is closer than `start_zoom`, the camera's zoom as
/// the tick began.
fn brought_closer(
    rules: &CameraRules,
    target: Edges,
    leftest: f32,
    rightest: f32,
    closest: f32,
    start_zoom: f32,
) -> Edges {
    if rules.width / target.width() >= closest {
        return target;
    }
    let tension = rules.tension;
    let mut closer = Edges {
        left: (leftest - tension - target.left).max(0.0),
        right: (rightest + tension - target.right).min(0.0),
    };
    let width = |closer: Edges| (target.right + closer.right) - (target.left + closer.left);
    let too_close = width(closer) - rules.width / closest;
    if rules.width / width(closer) > closest {
        let both = closer.left - closer.right;
        closer.left += closer.left / both * too_close;
        closer.right += closer.right / both * too_close;
    }
    if rules.width / width(closer) > start_zoom {
        Edges {
            left: target.left + closer.left,
            right: target.right + closer.right,
        }
    } else {
        target
    }
}

/// Following by tensions, `target` as far apart as `zoom` shows, about its middle, held so the
/// edges stay within the stage's limits. Follows Ikemen-GO.
fn at_zoom(rules: &CameraRules, target: Edges, zoom: f32) -> Edges {
    let width = rules.width / zoom;
    let half = width * 0.5;
    let middle = target
        .middle()
        .max(rules.left_limit + half)
        .min(rules.right_limit - half);
    Edges::around(middle, width)
}

/// `edges` moved back inside the stage's limits, both together so they stay as far apart. When
/// they are further apart than the limits, the right one's limit wins. Follows Ikemen-GO.
fn stay_within_limits(rules: &CameraRules, mut edges: Edges) -> Edges {
    if edges.left < rules.left_limit {
        edges.right += rules.left_limit - edges.left;
        edges.left = rules.left_limit;
    }
    if edges.right > rules.right_limit {
        edges.left += rules.right_limit - edges.right;
        edges.right = rules.right_limit;
    }
    edges
}

/// `value` within `low` and `high`, `low` winning when they cross. Follows Ikemen-GO.
fn held_between(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// The `Zoom` controller's close-up `at`, one tick on towards `target` with `lag`. Follows
/// Ikemen-GO: near the target it lands on it; further, it moves all of the way but `lag`, and a
/// lag of [`FROZEN_LAG`] or more keeps it where it is.
fn lagged(at: f32, target: f32, lag: f32) -> f32 {
    if (at - target).abs() < CLOSE_UP_LANDING || lag <= 0.0 {
        target
    } else if lag < FROZEN_LAG {
        at + (target - at) * (1.0 - lag)
    } else {
        at
    }
}

#[cfg(test)]
mod tests {
    use mugen_geometry::Size;
    use mugen_text::TextFile;

    use super::*;

    const GAME_WIDTH: u32 = 640;
    const GAME_SIZE: Size = Size::new(GAME_WIDTH, 480);
    /// The stock KFM stage's `zoffset`.
    const FLOOR: i32 = 190;

    /// The stock KFM stage's numbers, in a game of 640.
    fn rules() -> CameraRules {
        let text = TextFile::parse(
            "[Camera]\nboundleft = -280\nboundright = 280\nboundhigh = -25\ntension = 60\nverticalfollow = .2\nfloortension = 0\n",
        );
        let camera = StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR);
        CameraRules::new(&camera, LocalScale::new(GAME_WIDTH, 320), GAME_SIZE, 380.0)
    }

    fn walking(x: f64, velocity_x: f64) -> CameraSubject {
        CameraSubject {
            position: GameVector::new(x, 0.0),
            velocity_x,
            edge_left: 0.0,
            edge_right: 0.0,
            moves_camera_x: true,
            moves_camera_y: true,
        }
    }

    fn started() -> Camera {
        let text = TextFile::parse("[Camera]\n");
        let mut camera = Camera::new(
            &StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR),
            LocalScale::new(GAME_WIDTH, GAME_WIDTH),
            GAME_WIDTH,
        );
        camera.has_followed = true;
        camera
    }

    /// A round's first tick is spent even with nobody to follow: who comes after it is followed
    /// smoothly.
    #[test]
    fn a_first_tick_with_nobody_to_follow_is_spent() {
        let (rules, mut camera) = zooming_from_the_first_tick("");
        camera.follow(&rules, &[]);
        camera.follow(&rules, &[walking(400.0, 0.0)]);
        assert!(camera.right < camera.target_right, "{camera:?}");
    }

    #[test]
    fn it_starts_where_the_stage_says_at_any_size() {
        let text = TextFile::parse("[Camera]\nstartx = 30\nstarty = 4\n");
        let camera = Camera::new(
            &StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR),
            LocalScale::new(GAME_WIDTH, 320),
            GAME_WIDTH,
        );
        assert_eq!(camera.position(), GameVector::new(60.0, 8.0));
    }

    #[test]
    fn a_negative_tension_counts_as_none() {
        let text = |tension: i32| TextFile::parse(&format!("[Camera]\ntension = {tension}\n"));
        let rules_with = |tension: i32| {
            let camera = StageCamera::from_section(text(tension).section("Camera").unwrap(), 240, FLOOR);
            CameraRules::new(&camera, LocalScale::new(GAME_WIDTH, 320), GAME_SIZE, 380.0).tension
        };
        assert_eq!(rules_with(-50), 0.0);
        assert_eq!(rules_with(0), 0.0);
        assert_eq!(rules_with(50), 100.0);
    }

    #[test]
    fn it_starts_on_the_game_width() {
        let text = TextFile::parse("[Camera]\nstartx = 30\nstarty = 4\n");
        let camera = Camera::new(
            &StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR),
            LocalScale::new(GAME_WIDTH, GAME_WIDTH),
            GAME_WIDTH,
        );
        assert_eq!(camera.position(), GameVector::new(30.0, 4.0));
        assert_eq!((camera.left, camera.right), (-290.0, 350.0));
        assert_eq!((camera.target_left, camera.target_right), (-290.0, 350.0));
    }

    #[test]
    fn on_a_rounds_first_tick_it_snaps_to_its_targets_and_then_smooths() {
        let text = TextFile::parse("[Camera]\n");
        let mut camera = Camera::new(
            &StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR),
            LocalScale::new(GAME_WIDTH, GAME_WIDTH),
            GAME_WIDTH,
        );
        let mut subject = walking(400.0, 0.0);
        subject.position.y = -200.0;
        camera.follow(&rules(), &[subject]);
        assert_eq!((camera.left, camera.right), (camera.target_left, camera.target_right));
        assert_eq!(camera.target_right, 520.0);
        assert_eq!(
            camera.height, -40.0,
            "the height snaps too, to verticalfollow of the jump"
        );
        subject.position.x = 600.0;
        camera.follow(&rules(), &[subject]);
        assert!(camera.right > 520.0 && camera.right < camera.target_right, "{camera:?}");
    }

    #[test]
    fn inside_the_tension_nothing_moves() {
        let mut camera = started();
        let subjects = [walking(-199.0, 0.0), walking(199.0, 0.0)];
        camera.follow(&rules(), &subjects);
        assert_eq!(camera.position().x, 0.0);
        assert_eq!(camera.target_left, -320.0);
    }

    #[test]
    fn past_the_tension_the_edge_keeps_pace_with_a_player_who_walks_there() {
        let mut camera = started();
        let subjects = [walking(50.0, 0.0), walking(202.4, 10.0)];
        camera.follow(&rules(), &subjects);
        assert_eq!(camera.right, camera.target_right, "it lands where its target is");
        // Further, a slow player is left behind as the edge eases there, a step at a time.
        let mut camera = started();
        let subjects = [walking(50.0, 0.0), walking(400.0, 1.0)];
        camera.follow(&rules(), &subjects);
        let eased = |at: f32| at + (520.0 - at) * EDGE_EASING + 0.2;
        assert!((camera.right - eased(eased(eased(320.0)))).abs() < 1e-3, "{camera:?}");
        // A faster one is kept pace with, by what it moves in a tick: on the first step, and past
        // that in the tick, the edge eases.
        let start = camera.right;
        let subjects = [walking(50.0, 0.0), walking(400.0, 15.0)];
        camera.follow(&rules(), &subjects);
        assert!(
            (camera.right - eased(eased(start + 15.0))).abs() < 1e-3,
            "as fast as the player: {camera:?}"
        );
    }

    #[test]
    fn past_the_tension_with_no_velocity_it_lags_behind() {
        let mut camera = started();
        // Pushed, not walking, so its velocity doesn't say it is moving.
        let subjects = [walking(50.0, 0.0), walking(202.4, 0.0)];
        camera.follow(&rules(), &subjects);
        assert!((camera.target_right - 322.4).abs() < 0.001);
        let eased = |at: f32| at + (322.4 - at) * EDGE_EASING + 0.2;
        assert!((camera.right - eased(eased(eased(320.0)))).abs() < 0.001, "{camera:?}");
    }

    #[test]
    fn too_far_apart_it_looks_at_their_middle() {
        let mut camera = started();
        let subjects = [walking(-300.0, 0.0), walking(200.0, 0.0)];
        camera.follow(&rules(), &subjects);
        assert_eq!(camera.target_left, -370.0);
        assert_eq!(camera.target_right, 270.0);
    }

    #[test]
    fn it_stops_at_the_stages_limits() {
        let mut camera = started();
        let subjects = [walking(2000.0, 8.0), walking(1900.0, 8.0)];
        for _ in 0..2000 {
            camera.follow(&rules(), &subjects);
        }
        assert_eq!(camera.right, 880.0);
        assert_eq!(camera.left, 240.0);
    }

    /// `camera` after `subjects` for `ticks` ticks.
    fn run_for(camera: &mut Camera, rules: &CameraRules, subjects: &[CameraSubject], ticks: usize) {
        for _ in 0..ticks {
            camera.follow(rules, subjects);
        }
    }

    #[test]
    fn each_axis_follows_those_that_move_the_camera_on_it() {
        let rules = rules();
        let mut jumper = walking(0.0, 0.0);
        jumper.moves_camera_x = false;
        jumper.position = GameVector::new(-150.0, -60.0);
        let mut walker = walking(80.0, 3.0);
        walker.moves_camera_y = false;
        walker.position.y = -300.0;
        // Followed across by the walker alone and up and down by the jumper alone, as one player
        // where the walker is across and the jumper is up and down would be.
        let mut both = walker;
        both.position.y = jumper.position.y;
        both.moves_camera_y = true;
        let (mut split, mut joined) = (started(), started());
        for tick in 0..120 {
            walker.position.x += 3.0;
            both.position.x = walker.position.x;
            run_for(&mut split, &rules, &[jumper, walker], 1);
            run_for(&mut joined, &rules, &[both], 1);
            assert_eq!(split, joined, "tick {tick}");
        }
        assert!(split.right > 200.0, "it went with the walker");
        assert!(split.height < 0.0, "and up with the jumper");
    }

    #[test]
    fn an_axis_nobody_moves_the_camera_on_keeps_what_it_last_followed() {
        let rules = rules();
        let walker = walking(100.0, 2.0);
        let mut camera = started();
        run_for(&mut camera, &rules, &[walker], 60);
        let (left, right, zoom) = (camera.left, camera.right, camera.zoom);
        // Now nobody moves it across, and the one that does up and down jumps.
        let mut jumper = walking(-400.0, 5.0);
        jumper.moves_camera_x = false;
        jumper.position.y = -80.0;
        let mut kept = walking(100.0, 0.0);
        kept.position.y = jumper.position.y;
        let mut expected = camera;
        run_for(&mut camera, &rules, &[jumper], 60);
        run_for(&mut expected, &rules, &[kept], 60);
        assert_eq!(
            camera, expected,
            "as if the walker were still there, standing, at the jumper's height"
        );
        assert_eq!((camera.left, camera.right, camera.zoom), (left, right, zoom));
        assert!(camera.height < 0.0, "it follows the jump");
    }

    #[test]
    fn with_nobody_moving_it_or_nobody_yet_on_an_axis_it_stays() {
        let rules = rules();
        let mut nobody = walking(300.0, 4.0);
        nobody.moves_camera_x = false;
        nobody.moves_camera_y = false;
        nobody.position.y = -100.0;
        let mut camera = started();
        run_for(&mut camera, &rules, &[walking(100.0, 0.0)], 30);
        let before = camera;
        for _ in 0..30 {
            camera.follow(&rules, &[nobody]);
        }
        assert_eq!(camera, before, "nobody on either axis");
        let mut only_up_and_down = nobody;
        only_up_and_down.moves_camera_y = true;
        let mut fresh = started();
        let untouched = fresh;
        for _ in 0..30 {
            fresh.follow(&rules, &[only_up_and_down]);
        }
        let shown = |camera: &Camera| {
            [
                camera.left,
                camera.right,
                camera.target_left,
                camera.target_right,
                camera.height,
                camera.target_height,
                camera.zoom,
            ]
        };
        assert_eq!(shown(&fresh), shown(&untouched), "nobody has moved it across yet");
    }

    #[test]
    fn it_follows_a_jump_a_little_and_only_so_high() {
        let mut camera = started();
        let mut subject = walking(0.0, 0.0);
        subject.position.y = -400.0;
        for _ in 0..200 {
            camera.follow(&rules(), &[subject]);
        }
        assert_eq!(camera.height, -50.0, "its boundhigh, at 2 game units to one");
        subject.position.y = 0.0;
        for _ in 0..200 {
            camera.follow(&rules(), &[subject]);
        }
        assert_eq!(camera.height, 0.0);
    }

    #[test]
    fn the_same_steps_give_the_same_bits() {
        let run = || {
            let mut camera = started();
            let mut checksum = 0u32;
            for tick in 0..500 {
                let x = -180.0 + tick as f64 * 1.37;
                let subjects = [walking(x, 1.37), walking(x + 90.0, 1.37)];
                camera.follow(&rules(), &subjects);
                checksum = checksum.rotate_left(5) ^ camera.left.to_bits() ^ camera.height.to_bits();
            }
            checksum
        };
        assert_eq!(run(), run());
    }

    /// A stage of 320 in a game of 640, as the KFM stage's numbers, with `keys` added.
    fn zooming(keys: &str) -> (CameraRules, Camera) {
        let (rules, mut camera) = zooming_from_the_first_tick(keys);
        camera.has_followed = true;
        (rules, camera)
    }

    /// [`zooming`] on a round's first tick, on which the camera snaps.
    fn zooming_from_the_first_tick(keys: &str) -> (CameraRules, Camera) {
        let text = TextFile::parse(&format!(
            "[Camera]\nboundleft = -280\nboundright = 280\ntension = 60\n{keys}"
        ));
        let stage_camera = StageCamera::from_section(text.section("Camera").unwrap(), 240, FLOOR);
        let scale = LocalScale::new(GAME_WIDTH, 320);
        let rules = CameraRules::new(&stage_camera, scale, GAME_SIZE, 380.0);
        (rules, Camera::new(&stage_camera, scale, GAME_WIDTH))
    }

    #[test]
    fn a_jump_is_followed_by_tensionhigh_only_with_tensionlow() {
        let height_reached = |keys: &str| {
            let (rules, mut camera) = zooming(&format!("boundhigh = -400\n{keys}"));
            let mut jumper = walking(0.0, 0.0);
            jumper.position.y = -700.0;
            run_for(&mut camera, &rules, &[jumper], 200);
            camera.height
        };
        assert_eq!(
            height_reached("tensionhigh = 40\n"),
            height_reached(""),
            "tensionhigh alone changes nothing"
        );
        assert_ne!(
            height_reached("tensionhigh = 40\ntensionlow = 20\n"),
            height_reached("tensionlow = 20\n"),
            "with tensionlow it counts"
        );
    }

    #[test]
    fn it_starts_at_the_stages_start_zoom() {
        let (_, camera) = zooming("startzoom = 2\nzoomin = 2\n");
        assert_eq!(camera.zoom, 2.0);
        assert_eq!((camera.left, camera.right), (-160.0, 160.0));
        assert_eq!(camera.view().scale, 2.0);
        assert_eq!(camera.half_width(GAME_WIDTH), 160.0);
    }

    #[test]
    fn it_zooms_out_to_keep_players_in_view_and_no_further_than_zoomout() {
        let (rules, mut camera) = zooming("zoomout = .5\n");
        let subjects = [walking(-300.0, 0.0), walking(300.0, 0.0)];
        for _ in 0..400 {
            camera.follow(&rules, &subjects);
        }
        assert_eq!(
            (camera.target_left, camera.target_right),
            (-420.0, 420.0),
            "both in view with the tension, 120"
        );
        assert_eq!((camera.left, camera.right), (-420.0, 420.0));
        assert_eq!(camera.zoom, (640.0_f64 / 840.0) as f32);
        let apart = [walking(-900.0, 0.0), walking(900.0, 0.0)];
        for _ in 0..400 {
            camera.follow(&rules, &apart);
        }
        assert_eq!(camera.right - camera.left, 1280.0, "zoomed out to .5 at most");
        assert_eq!(camera.zoom, 0.5);
    }

    #[test]
    fn it_comes_back_to_zoomin_when_players_come_together() {
        let (rules, mut camera) = zooming("zoomout = .5\n");
        for _ in 0..400 {
            camera.follow(&rules, &[walking(-300.0, 0.0), walking(300.0, 0.0)]);
        }
        for _ in 0..400 {
            camera.follow(&rules, &[walking(-50.0, 0.0), walking(50.0, 0.0)]);
        }
        assert_eq!(camera.right - camera.left, 640.0);
        assert_eq!(camera.zoom, 1.0);
    }

    /// Even on a stage that doesn't zoom, the zoom stays exactly one.
    #[test]
    fn a_stage_that_doesnt_zoom_keeps_a_zoom_of_one() {
        let (rules, mut camera) = zooming("");
        for tick in 0..300 {
            let x = -250.0 + tick as f64 * 1.37;
            camera.follow(&rules, &[walking(x, 1.37), walking(x + 300.0, 1.37)]);
            camera.update_close_up(&rules);
            let view = camera.view();
            assert!((view.scale - 1.0).abs() < 1e-6, "{view:?}");
            assert_eq!(view.pan, Vec2::ZERO);
        }
    }

    /// A close-up of `scale` looking `position` from where the camera looks, with `lag`.
    fn close_up(position: Vec2, scale: f32, lag: f32) -> ZoomRequest {
        ZoomRequest { position, scale, lag }
    }

    /// One tick of a camera standing still, with `request` from the `Zoom` controller if any.
    fn zoom_tick(rules: &CameraRules, camera: &mut Camera, request: Option<ZoomRequest>) -> CameraView {
        camera.clear_zoom_request();
        if let Some(request) = request {
            camera.request_zoom(request);
        }
        camera.follow(rules, &[walking(-50.0, 0.0), walking(50.0, 0.0)]);
        camera.update_close_up(rules);
        camera.view()
    }

    #[test]
    fn the_zoom_controller_comes_closer_only_while_it_asks() {
        let (rules, mut camera) = zooming("");
        let asked = close_up(Vec2::new(40.0, 0.0), 2.0, 0.0);
        let view = zoom_tick(&rules, &mut camera, Some(asked));
        assert_eq!(view.zoom, 1.0, "the camera's own zoom doesn't see it");
        assert_eq!(view.scale, 2.0);
        let looked_at = 40.0;
        let drawn_x = (looked_at - view.position.x as f32) * view.scale + GAME_WIDTH as f32 * 0.5 - view.pan.x;
        assert_eq!(drawn_x, GAME_WIDTH as f32 * 0.5, "what it looks at is in the middle");
        assert_eq!(
            camera.view_position(),
            GameVector::new(f64::from(looked_at), view.position.y),
            "the background scrolls to where it looks"
        );
        let again = zoom_tick(&rules, &mut camera, Some(asked));
        assert_eq!(again, view, "asked again, it stays");
        let after = zoom_tick(&rules, &mut camera, None);
        assert!(
            after.is_unit(),
            "not asked, it is back to all the camera shows: {after:?}"
        );
        assert_eq!(camera.view_position(), after.position);
    }

    #[test]
    fn the_zoom_controllers_close_up_stays_within_the_screen_and_lags() {
        let (rules, mut camera) = zooming("");
        let asked = close_up(Vec2::new(500.0, -1000.0), 2.0, 0.5);
        let view = zoom_tick(&rules, &mut camera, Some(asked));
        assert_eq!(view.scale, 1.5, "half of the way there");
        let half_width = GAME_WIDTH as f32 * 0.5;
        let right_edge = |view: &CameraView| view.position.x as f32 + view.pan.x / view.scale + half_width / view.scale;
        assert!(
            (right_edge(&view) - camera.right).abs() < 1e-3,
            "its right edge goes no further than the camera's: {view:?}"
        );
        for _ in 0..30 {
            zoom_tick(&rules, &mut camera, Some(asked));
        }
        let view = camera.view();
        assert_eq!(view.scale, 2.0);
        assert!((right_edge(&view) - camera.right).abs() < 1e-3, "{view:?}");
        // Up as far as the room above the floor's line lets it: the camera shows 380 above it,
        // the close-up half of that, so where it looks is 190 up.
        let looked_at_height = (view.pan.y + view.position.y as f32 * view.zoom) / view.scale;
        let above = 380.0;
        let top = looked_at_height - above / view.scale;
        let camera_top = view.position.y as f32 - above / view.zoom;
        assert!((top - camera_top).abs() < 1e-3, "its top is the camera's: {view:?}");
    }

    #[test]
    fn a_close_up_asked_to_show_more_than_the_camera_shows_all_of_it() {
        let (rules, mut camera) = zooming("");
        let view = zoom_tick(&rules, &mut camera, Some(close_up(Vec2::new(100.0, 0.0), 0.5, 0.0)));
        assert!(view.is_unit(), "{view:?}");
    }

    #[test]
    fn zoomed_out_as_far_as_it_goes_it_keeps_the_screen_margins() {
        // Further apart than zoomout shows, the one on the right against the stage's limit.
        let subjects = [walking(-200.0, 0.0), walking(1180.0, 0.0)];
        let targets = |margin: i32| {
            let (rules, mut camera) = zooming_from_the_first_tick("zoomout = .5\n");
            let rules = rules.with_screen_margins(LocalScale::new(GAME_WIDTH, 320), margin, margin);
            camera.follow(&rules, &subjects);
            (camera.target_left, camera.target_right)
        };
        assert_eq!(
            targets(0),
            (-150.0, 1130.0),
            "brought in first on the left, which presses less, then evenly"
        );
        assert_eq!(
            targets(15),
            (-160.0, 1120.0),
            "both lack 30 game units more, and the right can't go 10 of them: it goes left by 10"
        );
    }

    #[test]
    fn following_by_tensions_it_zooms_out_to_show_who_is_up_and_who_is_down() {
        let (rules, mut camera) =
            zooming_from_the_first_tick("tensionhigh = 40\ntensionlow = 20\nzoomout = .5\nboundhigh = -200\n");
        let mut jumping = walking(0.0, 0.0);
        jumping.position.y = -400.0;
        let standing = walking(0.0, 0.0);
        camera.follow(&rules, &[jumping, standing]);
        // 80 above the highest to 40 below the lowest: 520 high on a screen 480 high.
        let zoom = 480.0 / 520.0;
        assert!((camera.zoom - zoom).abs() < 1e-6, "{camera:?}");
        assert!(((camera.right - camera.left) - 640.0 / zoom).abs() < 1e-3, "{camera:?}");
        assert!(camera.position().x.abs() < 1e-3, "about the middle: {camera:?}");
        // The highest 80 below the top of the screen: the floor's line at that zoom.
        let height = 380.0 / zoom + (-400.0 - 80.0);
        assert!((camera.height - height).abs() < 1e-3, "{camera:?}");
    }

    #[test]
    fn someone_at_an_endless_height_is_not_followed_up_and_down() {
        let mut camera = started();
        let mut gone = walking(0.0, 0.0);
        gone.position.y = f64::NEG_INFINITY;
        let mut jumping = walking(10.0, 0.0);
        jumping.position.y = -200.0;
        for _ in 0..200 {
            camera.follow(&rules(), &[gone, jumping]);
        }
        assert_eq!(camera.height, -40.0, "verticalfollow of the one that is somewhere");
    }

    #[test]
    fn wider_than_zoomout_shows_the_edges_close_in_about_their_middle() {
        let (rules, mut camera) = zooming("");
        camera.left = -330.0;
        camera.right = 330.0;
        camera.target_left = -330.0;
        camera.target_right = 330.0;
        camera.follow(&rules, &[walking(0.0, 0.0), walking(0.0, 0.0)]);
        assert_eq!(camera.zoom, 1.0);
        assert_eq!(camera.right - camera.left, 640.0);
        assert!(camera.middle().abs() < 1e-3, "{camera:?}");
    }
}
