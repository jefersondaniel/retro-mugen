//! [`BackgroundState`]: what changes in a background every tick, and the
//! step that moves it.

use mugen_animations::{AnimationFile, AnimationState};
use mugen_geometry::Vec2;

use crate::element::is_linked;
use crate::sine::SINE_START;
use crate::{Axes, BackgroundControllerKind, BackgroundDefinition, BackgroundElement, Sine, FIRST_TICK};

/// The action of an element that plays none: one that shows a sprite, or nothing.
pub(crate) const NO_ACTION: i32 = -1;
/// Where the horizontal sine's time is kept.
const HORIZONTAL: usize = 0;
/// Where the vertical sine's time is kept.
const VERTICAL: usize = 1;

/// The part of one element that changes over time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BackgroundElementState {
    /// Where the element is drawn this tick, in content coordinates.
    pub position: Vec2,
    /// The element's draw scale this tick before the camera's part: its `scalestart`, which
    /// its own motion leaves alone. The camera's part, from `scaledelta`, is added when it is
    /// looked at ([`look`](Self::look)).
    pub scale: Vec2,
    pub animation: AnimationState,
    /// The action it plays, its own unless a controller's `Anim` changed it, and -1 while it
    /// plays none.
    pub action: i32,
    pub enabled: bool,
    pub visible: bool,
    /// How far its motion has taken it from its `start`, sines left out: its velocity, added
    /// every tick, with where `PosSet` put it and what `PosAdd` added. Follows Ikemen-GO.
    pub controlled_position: Vec2,
    /// How far it moves every tick: its `velocity` key to start with, then as `VelSet` and
    /// `VelAdd` change it. Follows Ikemen-GO.
    pub controlled_velocity: Vec2,
    /// Its sines, its own unless `SinX` or `SinY` changed them.
    pub sine_x: Sine,
    pub sine_y: Sine,
    /// Ticks each sine has run, `x` then `y`: a step places the element with its sines at
    /// these times, then moves each on while the element is enabled and the sine's period is a
    /// tick or more, starting it again at its period. Follows Ikemen-GO.
    sine_times: [u32; 2],
}

impl BackgroundElementState {
    /// Where `element` starts: at its `start`, with its own velocity, sines and action, shown
    /// and enabled.
    fn starting(element: &BackgroundElement) -> Self {
        Self {
            position: element.start,
            scale: element.scale_start,
            animation: AnimationState::new(),
            action: element.kind.action().unwrap_or(NO_ACTION),
            enabled: true,
            visible: true,
            controlled_position: Vec2::ZERO,
            controlled_velocity: element.velocity,
            sine_x: element.sine_x,
            sine_y: element.sine_y,
            sine_times: [SINE_START; 2],
        }
    }

    /// How far its sines move it now.
    fn sine_offset(&self) -> Vec2 {
        Vec2::new(
            self.sine_x.offset(self.sine_times[HORIZONTAL]),
            self.sine_y.offset(self.sine_times[VERTICAL]),
        )
    }

    /// Moves its sines' times and its animation on by a tick, unless it is disabled.
    fn advance(&mut self, animations: &AnimationFile) {
        if !self.enabled {
            return;
        }
        self.sine_times = [
            self.sine_x.time_after(self.sine_times[HORIZONTAL]),
            self.sine_y.time_after(self.sine_times[VERTICAL]),
        ];
        if let Some(animation) = animations.get(self.action) {
            self.animation.step(animation);
        }
    }

    fn fold(&self, fold: &mut impl FnMut(u64)) {
        let Self {
            position,
            scale,
            animation,
            action,
            enabled,
            visible,
            controlled_position,
            controlled_velocity,
            sine_x,
            sine_y,
            sine_times,
        } = self;
        for vector in [position, scale, controlled_position, controlled_velocity] {
            fold(float_word(vector.x));
            fold(float_word(vector.y));
        }
        animation.fold(&mut *fold);
        fold(i64::from(*action) as u64);
        fold(u64::from(*enabled));
        fold(u64::from(*visible));
        for sine in [sine_x, sine_y] {
            let Sine {
                amplitude,
                period,
                phase,
            } = sine;
            fold(float_word(*amplitude));
            fold(float_word(*period));
            fold(float_word(*phase));
        }
        for time in sine_times {
            fold(u64::from(*time));
        }
    }
}

/// A float's bits as a word, every NaN as the same one, whatever bits the target's arithmetic
/// gave it.
fn float_word(value: f32) -> u64 {
    let value = if value.is_nan() { f32::NAN } else { value };
    u64::from(value.to_bits())
}

/// A background's time, the state of each element, in the same order as the definition's
/// elements, and the time of each of its controllers.
#[derive(PartialEq, Debug)]
pub struct BackgroundState {
    tick: u32,
    elements: Vec<BackgroundElementState>,
    controller_times: Vec<i32>,
}

impl Clone for BackgroundState {
    fn clone(&self) -> Self {
        Self {
            tick: self.tick,
            elements: self.elements.clone(),
            controller_times: self.controller_times.clone(),
        }
    }

    /// Keeps its lists, so saving over an older copy allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        self.tick = source.tick;
        self.elements.clone_from(&source.elements);
        self.controller_times.clone_from(&source.controller_times);
    }
}

impl BackgroundState {
    pub fn new(definition: &BackgroundDefinition) -> Self {
        let mut state = Self {
            tick: 0,
            elements: Vec::with_capacity(definition.elements.len()),
            controller_times: Vec::with_capacity(definition.controllers.len()),
        };
        state.start_again(definition);
        state
    }

    /// Back to where [`new`](Self::new) starts, keeping its lists, so a new round allocates
    /// nothing. Each element's position, velocity, sines, visibility and enabling are its own
    /// again, and every controller's time is back at its first tick. The action an element
    /// plays stays the one it played, its own or the one an `Anim` controller gave it, and
    /// starts again from its first frame. Follows Ikemen-GO, which rewinds an element's
    /// animation as a new round starts, but doesn't put back its own.
    pub fn start_again(&mut self, definition: &BackgroundDefinition) {
        self.tick = 0;
        self.elements.truncate(definition.elements.len());
        for (index, element) in definition.elements.iter().enumerate() {
            let mut starting = BackgroundElementState::starting(element);
            match self.elements.get_mut(index) {
                Some(state) => {
                    starting.action = state.action;
                    *state = starting;
                }
                None => self.elements.push(starting),
            }
        }
        self.controller_times.clear();
        self.controller_times.resize(definition.controllers.len(), FIRST_TICK);
        self.place(definition);
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    pub fn elements(&self) -> &[BackgroundElementState] {
        &self.elements
    }

    /// Hands `fold` everything it holds, each as a 64-bit word in a fixed order, for a hash of
    /// the state it is part of: a float as its bits, with every NaN as one. Each list comes
    /// after how long it is.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self {
            tick,
            elements,
            controller_times,
        } = self;
        fold(u64::from(*tick));
        fold(elements.len() as u64);
        for element in elements {
            element.fold(&mut fold);
        }
        fold(controller_times.len() as u64);
        for time in controller_times {
            fold(i64::from(*time) as u64);
        }
    }

    /// Advances the background by one tick, and places its elements for it. Controllers act on
    /// the time they are at, in file order, and their time and the background's go on. Then
    /// every element moves by its velocity, disabled ones too, and is placed with its sines
    /// where they are; last, the sines' times and the animation of every enabled element go on.
    /// So a velocity shows on the tick it moves, a sine's phase on the first step, and an
    /// animation's first element after the first step, on a stage as on a motif's screen. Follows
    /// Ikemen-GO.
    pub fn step(&mut self, definition: &BackgroundDefinition, animations: &AnimationFile) {
        self.run_controllers(definition, animations);
        self.tick = self.tick.saturating_add(1);
        for element in &mut self.elements {
            element.controlled_position += element.controlled_velocity;
        }
        self.place(definition);
        for element in &mut self.elements {
            element.advance(animations);
        }
    }

    /// Each controller whose time it is acts on its elements, then its time goes on.
    fn run_controllers(&mut self, definition: &BackgroundDefinition, animations: &AnimationFile) {
        for (controller, time) in definition.controllers.iter().zip(&mut self.controller_times) {
            if controller.acts_at(*time, self.tick) {
                for target in &controller.targets {
                    apply(controller.kind, &mut self.elements[*target], animations);
                }
            }
            *time = controller.next_time(*time);
        }
    }

    /// Sets every element's position and scale from its motion so far and its sines where they
    /// are. A new state is placed too; a step places, then moves the sines on, so placing again
    /// after a step shows them a tick on.
    ///
    /// An element sits at its `start`, moved by its motion and its sines. A linked element's
    /// `start` is measured from that of the element it is linked to. It moves by its own
    /// motion, whose velocity it took from that element unless it wrote its own, by its own
    /// sines and by that element's sines, but not by what controllers do to that element. The
    /// scale is the `scalestart`. Follows Ikemen-GO.
    pub fn place(&mut self, definition: &BackgroundDefinition) {
        let mut link_start = Vec2::ZERO;
        let mut link_sine = Vec2::ZERO;
        let placed = definition.elements.iter().zip(&mut self.elements);
        for (index, (element, state)) in placed.enumerate() {
            let sine = state.sine_offset();
            let own = element.start + state.controlled_position + sine;
            state.position = if is_linked(index, element) {
                link_start + own + link_sine
            } else {
                link_start = element.start;
                link_sine = sine;
                own
            };
            state.scale = element.scale_start;
        }
    }
}

/// What one controller does to one element. Follows Ikemen-GO.
fn apply(kind: BackgroundControllerKind, state: &mut BackgroundElementState, animations: &AnimationFile) {
    let set = |value: &mut Vec2, axes: Axes, adds: bool| {
        for (axis, written) in [(&mut value.x, axes.x), (&mut value.y, axes.y)] {
            if let Some(written) = written {
                *axis = if adds { *axis + written } else { written };
            }
        }
    };
    match kind {
        BackgroundControllerKind::Null => {}
        BackgroundControllerKind::Visible(visible) => state.visible = visible,
        BackgroundControllerKind::Enable(enabled) => state.enabled = enabled,
        BackgroundControllerKind::VelocitySet(axes) => set(&mut state.controlled_velocity, axes, false),
        BackgroundControllerKind::VelocityAdd(axes) => set(&mut state.controlled_velocity, axes, true),
        BackgroundControllerKind::PositionSet(axes) => set(&mut state.controlled_position, axes, false),
        BackgroundControllerKind::PositionAdd(axes) => set(&mut state.controlled_position, axes, true),
        // Any element switches to an action the file has, and starts it again on every tick the
        // controller acts; its own blending, mask and tiling stay.
        BackgroundControllerKind::Animation(action) => {
            if animations.get(action).is_some() {
                state.action = action;
                state.animation = AnimationState::new();
            }
        }
        // The sine is replaced whole, its offset becoming where it starts again.
        BackgroundControllerKind::SineX(sine) => {
            state.sine_x = sine;
            state.sine_times[HORIZONTAL] = SINE_START;
        }
        BackgroundControllerKind::SineY(sine) => {
            state.sine_y = sine;
            state.sine_times[VERTICAL] = SINE_START;
        }
    }
}
