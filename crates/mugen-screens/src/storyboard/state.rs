//! [`StoryboardState`]: a playing storyboard, and the logic that moves it
//! from tick to tick.

use mugen_animations::{Animation, AnimationFile, AnimationFrame, AnimationState};
use mugen_backgrounds::BackgroundState;
use mugen_input::TickInput;
use mugen_sounds::{MusicDefinition, SoundId};
use mugen_sprites::Color;

use crate::choose_buttons::choosing_player;
use crate::fade::UNFADED_LEVEL;
use crate::{
    Fade, MusicChange, SceneDefinition, SceneFade, SceneLayerContent, SceneText, ScreenFade, StoryboardDefinition,
};

/// The fade of a frame that isn't faded.
const UNFADED: ScreenFade = ScreenFade {
    level: UNFADED_LEVEL,
    color: Color::BLACK,
};

/// Something a storyboard asks the host to do.
#[derive(Clone, PartialEq, Debug)]
pub enum StoryboardEvent {
    PlaySound {
        sound: SoundId,
        /// Percent, from 0 to 100, fractions kept.
        volume: f32,
        pan: i32,
    },
    PlayMusic(MusicDefinition),
    StopMusic,
    /// The storyboard has ended.
    Finished,
}

/// The state of one scene layer.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct LayerState {
    pub animation: AnimationState,
    pub running: bool,
    /// Ticks since the layer started: 0 on its first.
    pub ticks: u32,
}

impl LayerState {
    /// The frame the layer shows, `None` while it isn't running.
    pub fn look(&self, animation: &Animation) -> Option<AnimationFrame> {
        self.running.then(|| self.animation.frame(animation))
    }

    /// How much of its text a text layer shows: the first characters of it,
    /// `None` while it isn't running.
    pub fn text_look<'a>(&self, text: &'a SceneText) -> Option<&'a str> {
        self.running
            .then(|| shown_part(&text.text, text.shown_characters(self.ticks)))
    }
}

/// The first `characters` characters of `text`. Spaces and line breaks count as
/// characters as a text is written out over time.
fn shown_part(text: &str, characters: usize) -> &str {
    match text.char_indices().nth(characters) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// Everything about a playing storyboard that changes over time.
#[derive(Clone, PartialEq, Debug)]
pub struct StoryboardState {
    pub scene: usize,
    /// Ticks since the scene started.
    time: u32,
    /// One per layer of the current scene.
    pub layers: Vec<LayerState>,
    pub background: Option<BackgroundState>,
    fade: ScreenFade,
    started: bool,
    /// Whether [`StoryboardEvent::Finished`] has been sent.
    finished: bool,
}

impl StoryboardState {
    pub fn new(definition: &StoryboardDefinition) -> Self {
        Self {
            scene: definition.start_scene.min(definition.scenes.len()),
            time: 0,
            layers: Vec::new(),
            background: None,
            fade: ScreenFade {
                level: 0,
                color: Color::BLACK,
            },
            started: false,
            finished: false,
        }
    }

    /// Runs one tick. The music stops as the storyboard starts and as it ends.
    ///
    /// Follows Ikemen-GO:
    /// - Esc, or a choosing button of either player, ends the whole storyboard on the tick it is
    ///   pressed, with no fade of its own: Ikemen-GO cuts a storyboard a person stops.
    /// - A scene's end is looked at as the tick starts, and the next scene plays its first tick
    ///   on that same tick, so every scene plays its first tick, sounds included, and a scene of
    ///   0 or 1 tick shows for one. The tick after the last scene's last, it finishes.
    /// - A layer runs while it shows (see [`SceneLayer`](crate::SceneLayer)). An animation layer
    ///   of a negative action shows nothing: `anim` is absent.
    pub fn tick(&mut self, definition: &StoryboardDefinition, input: &TickInput) -> Vec<StoryboardEvent> {
        let mut events = Vec::new();
        let skipped = input.exit.pressed || choosing_player(input).is_some();
        if self.finished || skipped {
            self.finish(&mut events);
            return events;
        }
        if !self.started {
            self.started = true;
            events.push(StoryboardEvent::StopMusic);
            self.enter_scene(definition, &mut events);
        } else if self
            .current_scene(definition)
            .is_some_and(|scene| scene.has_ended_after(self.time))
        {
            self.scene += 1;
            self.enter_scene(definition, &mut events);
        }
        let Some(scene) = definition.scenes.get(self.scene) else {
            self.finish(&mut events);
            return events;
        };
        if let (Some(state), Some(background)) = (&mut self.background, &scene.background) {
            state.step(background, &definition.animations);
        }
        let tick = i64::from(self.time);
        for sound in scene.sounds.iter().filter(|sound| i64::from(sound.start_time) == tick) {
            events.push(StoryboardEvent::PlaySound {
                sound: sound.sound,
                volume: sound.volume,
                pan: sound.pan,
            });
        }
        self.run_layers(scene, &definition.animations);
        self.time += 1;
        self.update_fade(scene);
        events
    }

    /// Sets up the scene `self.scene` names, if there is one, for its first tick: its layers,
    /// background and music.
    fn enter_scene(&mut self, definition: &StoryboardDefinition, events: &mut Vec<StoryboardEvent>) {
        self.time = 0;
        let Some(scene) = definition.scenes.get(self.scene) else {
            return;
        };
        self.layers.clear();
        self.layers.resize(scene.layers.len(), LayerState::default());
        self.background = scene.background.as_ref().map(BackgroundState::new);
        match &scene.music {
            MusicChange::Keep => {}
            MusicChange::Stop => events.push(StoryboardEvent::StopMusic),
            MusicChange::Play(music) => events.push(StoryboardEvent::PlayMusic(music.clone())),
        }
    }

    /// Starts, steps and stops the scene's layers for the tick `self.time`.
    fn run_layers(&mut self, scene: &SceneDefinition, animations: &AnimationFile) {
        let tick = self.time;
        for (layer, state) in scene.layers.iter().zip(&mut self.layers) {
            match layer.content {
                // A layer that writes a text over its animation runs as its animation does: both
                // count their ticks from the first the layer shows on.
                SceneLayerContent::Animation(action) | SceneLayerContent::AnimationAndText { action, .. } => {
                    let shows = action >= 0 && layer.shows_on(tick);
                    if !shows {
                        state.running = false;
                        continue;
                    }
                    if state.running {
                        state.ticks += 1;
                    } else {
                        *state = LayerState {
                            running: true,
                            ..LayerState::default()
                        };
                    }
                    if let Some(animation) = animations.get(action) {
                        state.animation.step(animation);
                    }
                }
                SceneLayerContent::Text(_) => {
                    state.running = layer.shows_text_on(tick);
                    state.ticks = layer.text_ticks_on(tick);
                }
            }
        }
    }

    /// Sends the end of the storyboard: the music stops, unless it just did, and it has finished.
    fn finish(&mut self, events: &mut Vec<StoryboardEvent>) {
        if !self.finished && events.last() != Some(&StoryboardEvent::StopMusic) {
            events.push(StoryboardEvent::StopMusic);
        }
        self.finished = true;
        events.push(StoryboardEvent::Finished);
    }

    /// The fade of the tick just run, `self.time - 1` of the scene. Follows Ikemen-GO's fades,
    /// through [`Fade::level`]: the fade-in brightens over the scene's first `fadein.time` ticks,
    /// and the fade-out darkens over its last `fadeout.time`, fully its colour on the last. Our
    /// own rule where both apply: the darker shows, so neither jumps.
    fn update_fade(&mut self, scene: &SceneDefinition) {
        let shown_tick = self.time.saturating_sub(1);
        let fade_in = fade_in_on(scene.fade_in, shown_tick);
        let fade_out = fade_out_with(scene.fade_out, scene.ticks_left_after(self.time));
        self.fade = if fade_out.level <= fade_in.level {
            fade_out
        } else {
            fade_in
        };
    }

    /// How faded this tick's frame is: 0 is fully the fade colour, 256 not
    /// faded.
    pub fn fade(&self) -> ScreenFade {
        self.fade
    }

    /// The scene whose layers and background are set up: `None` until the
    /// first tick has run. A different value means a different scene.
    pub fn started_scene(&self) -> Option<usize> {
        (self.time > 0).then_some(self.scene)
    }

    pub fn current_scene<'a>(&self, definition: &'a StoryboardDefinition) -> Option<&'a SceneDefinition> {
        definition.scenes.get(self.scene)
    }
}

/// How faded a scene's tick `tick` is by its fade-in.
fn fade_in_on(fade: SceneFade, tick: u32) -> ScreenFade {
    if fade.time == 0 {
        return UNFADED;
    }
    let shown = Fade::In {
        duration: fade.time,
        elapsed: tick,
    };
    ScreenFade {
        level: shown.level(),
        color: fade.color,
    }
}

/// How faded a scene's tick is by its fade-out, with `ticks_left` after it.
fn fade_out_with(fade: SceneFade, ticks_left: i64) -> ScreenFade {
    let duration = i64::from(fade.time);
    if ticks_left >= duration {
        return UNFADED;
    }
    let shown = Fade::Out {
        duration: fade.time,
        elapsed: (duration - ticks_left.max(0)) as u32,
    };
    ScreenFade {
        level: shown.level(),
        color: fade.color,
    }
}
