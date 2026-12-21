//! [`SceneDefinition`]: one `[Scene]` of a storyboard and the layers,
//! sounds and fades it holds.

use mugen_backgrounds::BackgroundDefinition;
use mugen_fonts::{FontSelection, FONT_COUNT};
use mugen_geometry::{Rectangle, Size, Vec2};
use mugen_sounds::{MusicDefinition, SoundId, FULL_VOLUME_PERCENT};
use mugen_sprites::Color;
use mugen_text::{KeyGroup, TextFile, TextSection, ValueList, ValueSource};

/// How many layers a scene can have: `layer0` to `layer99`.
pub const LAYER_COUNT: u32 = 100;
/// How many sounds a scene can have: `sound0` to `sound99`.
pub const SOUND_COUNT: u32 = 100;
/// Sounds pan from `-MAXIMUM_PAN` (left) to `MAXIMUM_PAN` (right).
const MAXIMUM_PAN: i32 = 127;
/// `clearcolor` before a scene writes it, and the parts a written one leaves out: a red below 0
/// clears nothing, so the first scene doesn't clear unless it says so, as the docs say.
const UNWRITTEN_CLEAR_COLOR: [i32; COLOR_PARTS] = [-1, 0, 0];
/// `red, green, blue`.
const COLOR_PARTS: usize = 3;
/// `left, top, right, bottom`.
const WINDOW_PARTS: usize = 4;
/// The last column and row a window names are drawn: its rectangle reaches this far past them.
const INCLUSIVE_EDGE: f32 = 1.0;
/// `volumescale` when it is absent or holds no number.
const FULL_VOLUME_SCALE: f32 = FULL_VOLUME_PERCENT as f32;

/// A fade at the start or end of a scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SceneFade {
    pub time: u32,
    /// `col`, any colour, black when it isn't written. Follows Ikemen-GO, which fades through the
    /// whole colour; the documentation offers black and white alone.
    pub color: Color,
}

impl SceneFade {
    /// `<prefix>.time` and `<prefix>.col`, such as `fadein.time`.
    fn from_group(fade: KeyGroup) -> Self {
        Self {
            time: fade.get_or_default("time"),
            color: fade.list("col").map_or(Color::BLACK, |written| {
                low_byte_color(read_parts(written, [None; COLOR_PARTS]).map(Option::unwrap_or_default))
            }),
        }
    }
}

/// The text a scene layer writes.
#[derive(Clone, PartialEq, Debug)]
pub struct SceneText {
    /// `layerN.text`, with the escapes of a quoted value read: `\n` breaks lines.
    pub text: String,
    /// `layerN.font = font, bank, align, red, green, blue`. A font outside
    /// `font0` to `font9` writes nothing.
    pub font: FontSelection,
    /// `layerN.textdelay`: ticks between one character showing and the next. 0
    /// shows the whole text at once.
    pub delay: u32,
}

impl SceneText {
    /// How many characters show `ticks` ticks after the layer started.
    pub fn shown_characters(&self, ticks: u32) -> usize {
        match self.delay {
            0 => usize::MAX,
            delay => (ticks / delay) as usize + 1,
        }
    }
}

/// What a scene layer shows.
#[derive(Clone, PartialEq, Debug)]
pub enum SceneLayerContent {
    /// `layerN.anim`: an action of the storyboard.
    Animation(i32),
    /// `layerN.text`.
    Text(SceneText),
    /// Both `layerN.anim` and `layerN.text`: the animation, with the text written over it, both
    /// shown over the layer's same time (see [`layer_with_text_and_anim`]).
    AnimationAndText { action: i32, text: SceneText },
}

/// A `layerN` of a scene.
///
/// Animation and text layers alike show from the tick of their `starttime` up to, but not on, the
/// tick of their `endtime`, and run only while they show. Follows Ikemen-GO: a layer whose end
/// comes before its start never shows, and one starting before the scene shows from its start.
#[derive(Clone, PartialEq, Debug)]
pub struct SceneLayer {
    pub number: u32,
    pub content: SceneLayerContent,
    pub offset: Vec2,
    /// `layerN.starttime`. A negative one shows the layer from the scene's first tick.
    pub start_time: i32,
    /// `layerN.endtime`. `None`: the layer shows to the scene's end, as with no `endtime`, or one
    /// of 0 or below, which Ikemen-GO reads as no end too.
    pub end_time: Option<i32>,
}

impl SceneLayer {
    /// `layer<number>.anim` or `layer<number>.text`, and its options. Absent
    /// with neither.
    fn from_section(section: &TextSection, number: u32) -> Option<Self> {
        let prefix = format!("layer{number}");
        let layer = section.key_group(&prefix);
        let text = section.string(&format!("{prefix}.text")).map(|text| SceneText {
            text: text.into_owned(),
            font: read_layer_font(layer.get("font")),
            delay: layer.get::<i32>("textdelay").unwrap_or(0).max(0) as u32,
        });
        let animation: Option<i32> = layer.get("anim");
        let content = match (text, animation) {
            (Some(text), None) => SceneLayerContent::Text(text),
            (None, Some(action)) => SceneLayerContent::Animation(action),
            (None, None) => return None,
            (Some(text), Some(action)) => layer_with_text_and_anim(text, action),
        };
        Some(Self {
            number,
            content,
            offset: layer.get_or_default("offset"),
            start_time: layer.get_or_default("starttime"),
            end_time: layer.get::<i32>("endtime").filter(|&end| end > 0),
        })
    }

    /// Whether the layer shows on `tick` of its scene.
    pub(crate) fn shows_on(&self, tick: u32) -> bool {
        let tick = i64::from(tick);
        let started = tick >= i64::from(self.start_time);
        started && self.end_time.is_none_or(|end| tick < i64::from(end))
    }

    /// Whether a text layer shows on `tick` of its scene.
    pub fn shows_text_on(&self, tick: u32) -> bool {
        self.shows_on(tick)
    }

    /// How many ticks a text layer has shown for on `tick` of its scene, the first being 0.
    /// Follows Ikemen-GO: a text starting before the scene starts writing itself out on the
    /// scene's first tick, as it shows from then.
    pub fn text_ticks_on(&self, tick: u32) -> u32 {
        let first_shown = self.start_time.max(0).unsigned_abs();
        tick.saturating_sub(first_shown)
    }

    /// The action an animation layer shows, also when it writes a text over it.
    pub fn animation(&self) -> Option<i32> {
        match self.content {
            SceneLayerContent::Animation(action) | SceneLayerContent::AnimationAndText { action, .. } => Some(action),
            SceneLayerContent::Text(_) => None,
        }
    }

    /// The text a text layer writes, also when it shows an animation under it.
    pub fn text(&self) -> Option<&SceneText> {
        match &self.content {
            SceneLayerContent::Text(text) | SceneLayerContent::AnimationAndText { text, .. } => Some(text),
            SceneLayerContent::Animation(_) => None,
        }
    }
}

/// What a layer that has both `layerN.text` and `layerN.anim` shows: both, the text written over
/// the animation. The documentation says the two can't be used on the same layer; Ikemen-GO draws
/// a layer's animation, then its text, whichever it has, and so does this. A negative action is
/// no animation there, so the layer is a text layer.
fn layer_with_text_and_anim(text: SceneText, action: i32) -> SceneLayerContent {
    if action < 0 {
        SceneLayerContent::Text(text)
    } else {
        SceneLayerContent::AnimationAndText { action, text }
    }
}

/// A text layer's font: none when missing or out of range.
fn read_layer_font(written: Option<FontSelection>) -> FontSelection {
    let selection = written.unwrap_or_default();
    let in_range = usize::try_from(selection.font).is_ok_and(|font| font < FONT_COUNT);
    if in_range {
        selection
    } else {
        FontSelection {
            font: FontSelection::default().font,
            ..selection
        }
    }
}

/// A `soundN` of a scene.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SceneSound {
    pub sound: SoundId,
    /// The tick of the scene it plays on. A negative one never comes.
    pub start_time: i32,
    /// Percent, from 0 to 100, fractions kept: `12.5` is an eighth.
    pub volume: f32,
    /// From -127 (left) to 127 (right).
    pub pan: i32,
}

impl SceneSound {
    /// `sound<number>.value` and its options. Absent without a sound.
    fn from_section(section: &TextSection, number: u32) -> Option<Self> {
        let prefix = format!("sound{number}");
        let sound = section.key_group(&prefix);
        Some(Self {
            sound: sound.get("value")?,
            start_time: sound.get_or_default("starttime"),
            // A volume scale can't make a sound louder than recorded, nor quieter than silent.
            volume: sound
                .float("volumescale")
                .unwrap_or(FULL_VOLUME_SCALE)
                .clamp(0.0, FULL_VOLUME_SCALE),
            pan: sound.get_or_default::<i32>("pan").clamp(-MAXIMUM_PAN, MAXIMUM_PAN),
        })
    }
}

/// What a scene does with the music.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MusicChange {
    /// No `bgm` key: the music goes on.
    Keep,
    /// An empty `bgm`: the music stops.
    Stop,
    /// The music stops and this one starts.
    Play(MusicDefinition),
}

impl MusicChange {
    fn from_section(section: &TextSection, folder: &str) -> Self {
        if !section.has("bgm") {
            return MusicChange::Keep;
        }
        MusicDefinition::from_section(section, "bgm", folder).map_or(MusicChange::Stop, MusicChange::Play)
    }
}

/// One `[Scene …]` section.
#[derive(Clone, PartialEq, Debug)]
pub struct SceneDefinition {
    /// `end.time`: the tick the scene ends on, 0 when absent. Follows Ikemen-GO: 0 or below,
    /// `-1` included, means the end is reached at once, so the scene shows for one tick and the
    /// next one starts.
    pub end_time: i32,
    pub fade_in: SceneFade,
    pub fade_out: SceneFade,
    /// The scene's `clearcolor`, the previous scene's when it has none. `None`: the scene doesn't
    /// clear the screen, as with a red below 0, which the first scene has unless it writes one.
    /// Follows Ikemen-GO: a part past 0 to 255 keeps its lowest eight bits, so 256 is 0.
    pub clear_color: Option<Color>,
    /// Where layers are placed, from the canvas's top-left: `layerall.pos`, the previous scene's
    /// when it has none, and 0, 0 on the first.
    pub layer_all_position: Vec2,
    /// Layers in drawing order (lowest number first).
    pub layers: Vec<SceneLayer>,
    pub sounds: Vec<SceneSound>,
    pub music: MusicChange,
    /// Where layers may be drawn, from the canvas's top-left, its last row and column included.
    /// `None`: anywhere. See [`window`] for how `window` is read.
    pub window: Option<Rectangle>,
    /// The `bg.name` background, positioned from the canvas's top-centre.
    pub background: Option<BackgroundDefinition>,
    /// Which of the storyboard's [`background_sprite_files`] the background draws from, when its
    /// `[<name>def]` names a `spr` of its own. `None`: the storyboard's own sprite file.
    ///
    /// [`background_sprite_files`]: crate::StoryboardDefinition::background_sprite_files
    pub background_sprite_file: Option<usize>,
    /// What the next scene keeps from this one.
    written: WrittenParts,
}

/// What a scene carries over to the next one, which takes each of them when it doesn't write that
/// key.
#[derive(Clone, Copy, PartialEq, Debug)]
struct WrittenParts {
    /// `clearcolor` as read, a red below 0 clearing nothing.
    clear_color: [i32; COLOR_PARTS],
    layer_all_position: Vec2,
    /// Each part of `window` that a scene has written so far, this one or one before.
    window: [Option<i32>; WINDOW_PARTS],
}

impl WrittenParts {
    /// What the first scene starts from: no clearing, layers at the canvas's top-left and no
    /// window, as the docs give for a first scene that doesn't write them.
    const BEFORE_FIRST_SCENE: Self = Self {
        clear_color: UNWRITTEN_CLEAR_COLOR,
        layer_all_position: Vec2::ZERO,
        window: [None; WINDOW_PARTS],
    };

    /// What a scene writes, over what the `previous` one carries.
    ///
    /// Follows Ikemen-GO for `clearcolor` and `layerall.pos`: a scene without the key takes the
    /// previous scene's whole value, and a part that a written value leaves out, or that holds no
    /// number, is its default. Our own rule for `window`, which Ikemen-GO has no scene key for: a
    /// part it leaves out keeps the part written before, as the docs keep the whole window.
    fn read(section: &TextSection, previous: &Self) -> Self {
        Self {
            clear_color: section.list("clearcolor").map_or(previous.clear_color, |written| {
                read_parts(written, UNWRITTEN_CLEAR_COLOR.map(Some)).map(|part| part.unwrap_or_default())
            }),
            layer_all_position: match section.list("layerall.pos") {
                Some(written) => Vec2::new(
                    written.float(0).unwrap_or_default(),
                    written.float(1).unwrap_or_default(),
                ),
                None => previous.layer_all_position,
            },
            window: section
                .list("window")
                .map_or(previous.window, |written| read_parts(written, previous.window)),
        }
    }

    /// The colour the clear colour's parts give, `None` for a red below 0.
    fn clear_color(&self) -> Option<Color> {
        let [red, _, _] = self.clear_color;
        (red >= 0).then(|| low_byte_color(self.clear_color))
    }
}

/// What a scene needs from the rest of its storyboard file.
pub(crate) struct SceneContext<'a> {
    /// The whole file, where `bg.name` backgrounds are.
    pub text: &'a TextFile,
    /// The storyboard's folder, which music paths are relative to.
    pub folder: &'a str,
    /// The language that picks `[<language>.<name>def]` for `bg.name` backgrounds.
    pub language: &'a str,
    pub local_size: Size,
}

impl SceneDefinition {
    /// Reads a scene, after the `previous` one, whose `clearcolor`, `layerall.pos` and `window`
    /// it keeps when it doesn't write them.
    pub(crate) fn from_section(
        section: &TextSection,
        previous: Option<&SceneDefinition>,
        context: &SceneContext,
    ) -> Self {
        let carried = previous.map_or(WrittenParts::BEFORE_FIRST_SCENE, |scene| scene.written);
        let written = WrittenParts::read(section, &carried);
        Self {
            end_time: section.get_or_default("end.time"),
            fade_in: SceneFade::from_group(section.key_group("fadein")),
            fade_out: SceneFade::from_group(section.key_group("fadeout")),
            clear_color: written.clear_color(),
            layer_all_position: written.layer_all_position,
            layers: (0..LAYER_COUNT)
                .filter_map(|number| SceneLayer::from_section(section, number))
                .collect(),
            sounds: (0..SOUND_COUNT)
                .filter_map(|number| SceneSound::from_section(section, number))
                .collect(),
            music: MusicChange::from_section(section, context.folder),
            window: window(&written),
            background: section
                .text("bg.name")
                .map(|name| BackgroundDefinition::from_text(context.text, name, context.language, context.local_size)),
            // The storyboard sets it, once it knows every scene's.
            background_sprite_file: None,
            written,
        }
    }

    /// Whether the scene has ended once `ticks` of it have run: once they reach its `end.time`,
    /// which one of 0 or below has from its first tick on.
    pub fn has_ended_after(&self, ticks: u32) -> bool {
        i64::from(ticks) >= i64::from(self.end_time)
    }

    /// How many ticks are left once `ticks` of the scene have run, which a fade-out counts down.
    /// Our own rule: none once its time is up, so a scene still shown past its end stays at its
    /// fade-out's colour rather than fading back in.
    pub fn ticks_left_after(&self, ticks: u32) -> i64 {
        (i64::from(self.end_time) - i64::from(ticks)).max(0)
    }
}

/// The colour of a `clearcolor` or a fade's `col`. Follows Ikemen-GO: each part keeps its lowest
/// eight bits, so 256 is 0 and -1 is 255.
fn low_byte_color([red, green, blue]: [i32; COLOR_PARTS]) -> Color {
    Color::new(red as u8, green as u8, blue as u8)
}

/// The numbers a value writes, in order, each over the part of `parts` in its place. A part the
/// value leaves out, or that holds no number, stays as `parts` has it.
fn read_parts<const PARTS: usize>(written: ValueList, mut parts: [Option<i32>; PARTS]) -> [Option<i32>; PARTS] {
    for (index, part) in parts.iter_mut().enumerate() {
        if let Some(number) = written.integer(index) {
            *part = Some(number);
        }
    }
    parts
}

/// `window = left, top, right, bottom`, while it is on. Follows the documentation
/// (`storyboard.html`), as Ikemen-GO has no scene window. Our own rule for one not written whole: it
/// is on once each of its four parts has been written, and off while its right is left of its left
/// or its bottom above its top. Its right column and bottom row are drawn.
fn window(written: &WrittenParts) -> Option<Rectangle> {
    let [Some(left), Some(top), Some(right), Some(bottom)] = written.window else {
        return None;
    };
    if right < left || bottom < top {
        return None;
    }
    Some(Rectangle::new(
        left as f32,
        top as f32,
        right as f32 + INCLUSIVE_EDGE,
        bottom as f32 + INCLUSIVE_EDGE,
    ))
}

#[cfg(test)]
impl SceneDefinition {
    /// A first scene that writes no key, for tests to set what they need.
    pub(crate) fn unwritten() -> Self {
        let written = WrittenParts::BEFORE_FIRST_SCENE;
        Self {
            end_time: 0,
            fade_in: SceneFade::default(),
            fade_out: SceneFade::default(),
            clear_color: written.clear_color(),
            layer_all_position: written.layer_all_position,
            layers: Vec::new(),
            sounds: Vec::new(),
            music: MusicChange::Keep,
            window: window(&written),
            background: None,
            background_sprite_file: None,
            written,
        }
    }
}
