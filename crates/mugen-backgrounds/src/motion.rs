//! [`ElementMotion`]: what can change in how an element is drawn while its
//! background runs, known from the definition alone.

use mugen_animations::AnimationFile;
use mugen_geometry::Vec2;

use crate::element::is_linked;
use crate::sine::SHORTEST_PERIOD;
use crate::{BackgroundControllerKind, BackgroundDefinition, BackgroundElement, BackgroundKind, Sine};

/// What can change in how an element is drawn. An element where nothing
/// can change is still: it can be set up once and never looked at again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ElementMotion {
    /// Its position changes.
    pub moves: bool,
    /// Its scale changes: with the camera, as its `scaledelta` ties it to the camera's motion,
    /// or with the zoom; or, for a parallax with a `yscaledelta`, its rows' height with the
    /// camera's height and zoom. Its own motion leaves its scale alone.
    pub scales: bool,
    /// It shows an animation with more than one frame.
    pub animates: bool,
    /// Its window moves: with the camera, as its `windowdelta` says, or with the zoom.
    pub clips_move: bool,
}

impl ElementMotion {
    pub fn is_still(self) -> bool {
        !(self.moves || self.scales || self.animates || self.clips_move)
    }
}

/// What the camera can do while a background shows, as far as its elements see it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CameraMotion {
    /// It moves, as it does in a fight: what a `delta` or a `windowdelta` ties to it moves.
    pub moves: bool,
    /// Its zoom can change: what a `zoomdelta` ties to it moves and scales. A character's
    /// close-up (`Zoom`) is a zoom, and moves the camera as any move does
    /// ([`BackgroundZoom`](crate::BackgroundZoom)).
    pub zooms: bool,
}

impl CameraMotion {
    /// A camera that never moves, as on a motif's screens.
    pub const STILL: Self = Self {
        moves: false,
        zooms: false,
    };
}

/// Whether `element` is a parallax whose rows' height follows the camera's height: one whose
/// `yscaledelta` isn't 0. Its `delta` and `zoomdelta` don't change that
/// ([`BackgroundElement::parallax_vertical_scale`]).
fn rows_follow_camera_height(element: &BackgroundElement) -> bool {
    matches!(
        element.kind,
        BackgroundKind::Parallax { vertical_scale_delta, .. } if vertical_scale_delta != 0.0
    )
}

impl Sine {
    /// Whether the motion moves anything: it needs an amplitude and a period of at least a
    /// tick. Follows Ikemen-GO.
    pub fn moves(&self) -> bool {
        self.amplitude != 0.0 && self.period >= SHORTEST_PERIOD
    }
}

/// Which axes change, one flag per axis.
#[derive(Clone, Copy, Default)]
struct AxisChanges {
    x: bool,
    y: bool,
}

impl AxisChanges {
    fn any(self) -> bool {
        self.x || self.y
    }

    /// Whether `scale_delta` turns these changes into a scale change: an axis that changes
    /// with a `scaledelta` on it.
    fn scale(self, scale_delta: Vec2) -> bool {
        (self.x && scale_delta.x != 0.0) || (self.y && scale_delta.y != 0.0)
    }
}

impl BackgroundDefinition {
    /// What can change in each element, in the order of
    /// [`elements`](Self::elements). The rules follow
    /// [`BackgroundState::step`](crate::BackgroundState::step). As `camera` says: when it moves,
    /// as it does in a fight, what a `delta` or a `windowdelta` ties to it moves with it; when it
    /// zooms, what a `zoomdelta` ties to it moves and scales, window and all.
    ///
    /// An element a controller acts on can move, show and hide, and one an `Anim` acts on can
    /// animate. A linked element moves with its own velocity and sine, and with the sine of the
    /// element it is linked to, a `SinX` or `SinY` on that element included; that element's
    /// other motion doesn't move it.
    pub fn motions(&self, animations: &AnimationFile, camera: CameraMotion) -> Vec<ElementMotion> {
        // The sine of the element the next linked ones follow.
        let mut followed_wave = AxisChanges::default();
        let mut motions: Vec<ElementMotion> = self
            .elements
            .iter()
            .enumerate()
            .map(|(index, element)| {
                let rows_follow_camera = (camera.moves || camera.zooms) && rows_follow_camera_height(element);
                let wave = AxisChanges {
                    x: element.sine_x.moves(),
                    y: element.sine_y.moves(),
                };
                let animates = animates(element, animations);
                let zooms = camera.zooms && element.zoom_delta != 0.0;
                let zoom = AxisChanges { x: zooms, y: zooms };
                let window_moves = camera.moves && element.window_delta != Vec2::ZERO;
                let clips_move = element.window.is_some() && (window_moves || zoom.any());
                let camera = AxisChanges {
                    x: camera.moves && element.delta.x != 0.0 || zoom.x,
                    y: camera.moves && element.delta.y != 0.0 || zoom.y,
                };
                let followed = if is_linked(index, element) {
                    followed_wave
                } else {
                    followed_wave = wave;
                    AxisChanges::default()
                };
                let own = AxisChanges {
                    x: wave.x || followed.x || element.velocity.x != 0.0,
                    y: wave.y || followed.y || element.velocity.y != 0.0,
                };
                ElementMotion {
                    moves: own.any() || camera.any(),
                    scales: camera.scale(element.scale_delta) || zoom.any() || rows_follow_camera,
                    animates,
                    clips_move,
                }
            })
            .collect();
        for controller in &self.controllers {
            for target in &controller.targets {
                let motion = &mut motions[*target];
                motion.moves = true;
                if matches!(controller.kind, BackgroundControllerKind::Animation(_)) {
                    motion.animates = true;
                }
            }
        }
        let mut root = 0;
        for (index, element) in self.elements.iter().enumerate() {
            if !is_linked(index, element) {
                root = index;
            } else if self.sine_controlled(root) {
                motions[index].moves = true;
            }
        }
        motions
    }

    /// Whether a `SinX` or `SinY` acts on the element at `index`.
    fn sine_controlled(&self, index: usize) -> bool {
        self.controllers.iter().any(|controller| {
            matches!(
                controller.kind,
                BackgroundControllerKind::SineX(_) | BackgroundControllerKind::SineY(_)
            ) && controller.targets.contains(&index)
        })
    }
}

/// Whether an element shows an animation whose frames differ: an action
/// with a single frame always shows it.
fn animates(element: &BackgroundElement, animations: &AnimationFile) -> bool {
    element
        .kind
        .action()
        .and_then(|action| animations.get(action))
        .is_some_and(|animation| animation.elements().len() > 1)
}
