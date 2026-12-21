//! [`ElementDefinition`]: one element of a motif screen.

use mugen_animations::{Animation, AnimationFile, AnimationFrame, AnimationState, Flip};
use mugen_fonts::{FontSelection, TextWrap};
use mugen_geometry::Vec2;
use mugen_sprites::SpriteId;
use mugen_text::{starts_with_ignore_case, FromValue, KeyGroup, TextSection, ValueList, ValueSource};

use crate::element_text::element_text;
use crate::{DisplayTime, ElementState, ElementWindow};

/// `textwrap` values, read as Ikemen-GO reads them "as in mugen": trimmed and without regard to
/// case, an empty value, `0` or one starting with `n` doesn't wrap, one starting with `c` wraps at
/// any character, and any other wraps between words, so `w`, `words`, `1`, `pt` and `l` all wrap
/// words. Screenpacks write such values, `pt` for one:
/// https://mugenguild.com/forum/topics/hloader-victory-screen-147528.msg1699814.html#msg1699814
/// One post says `l` wraps letters:
/// https://mugenguild.com/forum/topics/i-figure-winquote-textwrap-i-hope-this-help-everyone-171757.msg2206973.html#msg2206973
/// It only shows a quote filling its box, which wrapping words does too, and a later post in the
/// same thread asks whether any letter works the same:
/// https://mugenguild.com/forum/topics/i-figure-winquote-textwrap-i-hope-this-help-everyone-171757.msg2209134.html#msg2209134
/// So `l` follows Ikemen-GO and wraps words. Ikemen-GO's rule:
/// https://github.com/ikemen-engine/Ikemen-GO/blob/develop/src/font.go (`SetTextWrap`)
const NO_WRAP_INITIAL: &str = "n";
/// The one value besides those starting with [`NO_WRAP_INITIAL`] that doesn't wrap.
const NO_WRAP_ZERO: &str = "0";
/// What starts a value that wraps at any character.
const CHARACTERS_WRAP_INITIAL: &str = "c";

/// What an element draws.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum ElementType {
    /// None of `spr`, `anim` or `font` is given.
    #[default]
    None,
    Static(SpriteId),
    /// An action of the motif, by its number.
    Animation(i32),
    Text {
        font: FontSelection,
        text: String,
    },
}

/// One element: what it draws, and where.
#[derive(Clone, PartialEq, Debug)]
pub struct ElementDefinition {
    pub element_type: ElementType,
    /// `spr`, when `anim` is written too: the sprite it shows in place of an action the file
    /// lacks. Follows Ikemen-GO, which shows an element's `spr` when its `anim` isn't found.
    pub fallback_sprite: Option<SpriteId>,
    pub offset: Vec2,
    pub flip: Flip,
    pub scale: Vec2,
    /// `layerno`: the layer it is drawn on. The fight screen's elements go on layers 0 to 2; a
    /// motif's screen draws layer 0's with its back background, 1's over its front one, 2's over
    /// everything else, and those below 0 under everything.
    pub layer: i32,
    /// Where it may be drawn.
    pub window: Option<ElementWindow>,
    /// `displaytime`: how long its drawn picture lives.
    pub display_time: DisplayTime,
    /// `textwrap`: how a text is broken into lines at its window's right edge, or the screen's.
    pub text_wrap: TextWrap,
    /// `angle`, in degrees: a turn in the screen's plane. Follows Ikemen-GO: a sprite or an
    /// action turns about its axis, and a text turns whole, about where it is written.
    pub angle: f32,
    /// `xangle` and `yangle`, in degrees: turns in depth, about the horizontal and the vertical
    /// axis through the same point as `angle`. Follows Ikemen-GO: the picture is turned by `angle`
    /// first, then by `yangle`, then by `xangle`.
    pub axis_angles: Vec2,
}

impl Default for ElementDefinition {
    fn default() -> Self {
        Self {
            element_type: ElementType::None,
            fallback_sprite: None,
            offset: Vec2::ZERO,
            flip: Flip::default(),
            scale: Vec2::ONE,
            layer: 0,
            window: None,
            display_time: DisplayTime::Unlimited,
            // Without `textwrap`, a text doesn't wrap. Ikemen-GO's default motif wraps words, but
            // M.U.G.E.N 1.0 keeps a quote on one line when the key is commented out:
            // https://mugenguild.com/forum/topics/win-quote-fromating-148003.msg1711237.html#msg1711237
            text_wrap: TextWrap::None,
            angle: 0.0,
            axis_angles: Vec2::ZERO,
        }
    }
}

impl ElementDefinition {
    /// Reads the keys starting with `prefix` and a dot.
    pub fn from_section(section: &TextSection, prefix: &str) -> Self {
        let keys = section.key_group(prefix);
        Self {
            element_type: read_element_type(&keys),
            fallback_sprite: read_fallback_sprite(&keys),
            ..read_placement(&keys)
        }
    }

    /// Reads the keys starting with `prefix` and a dot as an element that is a text only: it
    /// writes its `font` and `text`, and an `anim` or `spr` written beside them is left out, so
    /// one given as a picture alone draws nothing. For the elements Ikemen-GO reads as texts
    /// alone, such as a fight screen's name and the versus screen's match number. Follows
    /// Ikemen-GO.
    pub fn text_from_section(section: &TextSection, prefix: &str) -> Self {
        let keys = section.key_group(prefix);
        Self {
            element_type: read_text_type(&keys),
            ..read_placement(&keys)
        }
    }

    /// Whether anything says what this element draws.
    pub fn draws_something(&self) -> bool {
        self.element_type != ElementType::None
    }

    /// One tick of its drawn picture, for an element `shown` this tick or not: see
    /// [`ElementState`]. An element whose action the file lacks plays its fallback sprite's
    /// picture, as a sprite element does. One that draws nothing, or whose action the file lacks
    /// with no sprite to fall back on, makes no picture, as Ikemen-GO draws nothing for an action
    /// it can't find.
    pub fn step(&self, animations: &AnimationFile, state: &mut ElementState, shown: bool) {
        let animation = match self.picture_in(animations) {
            ElementPicture::Nothing => return,
            ElementPicture::Action(animation) => Some(animation),
            ElementPicture::Still(_) | ElementPicture::Text => None,
        };
        state.step(animation, self.display_time, shown);
    }

    /// What the element shows, with `animations` the file its actions are in: an action the file
    /// has, else the sprite written beside it ([`fallback_sprite`](Self::fallback_sprite)).
    /// Follows Ikemen-GO, which shows an element's `anim` when it finds the action, else its
    /// `spr`, else nothing.
    pub fn picture_in<'a>(&self, animations: &'a AnimationFile) -> ElementPicture<'a> {
        match &self.element_type {
            ElementType::None => ElementPicture::Nothing,
            ElementType::Static(sprite) => ElementPicture::Still(*sprite),
            ElementType::Animation(action) => match (animations.get(*action), self.fallback_sprite) {
                (Some(animation), _) => ElementPicture::Action(animation),
                (None, Some(sprite)) => ElementPicture::Still(sprite),
                (None, None) => ElementPicture::Nothing,
            },
            ElementType::Text { .. } => ElementPicture::Text,
        }
    }

    /// Moves on the animation of a picture made once and kept for a time its owner counts, as
    /// a fight's round announcements are, so that `displaytime` doesn't make it again.
    pub fn step_kept_picture(&self, animations: &AnimationFile, state: &mut AnimationState) {
        if let ElementType::Animation(action) = self.element_type {
            if let Some(animation) = animations.get(action) {
                state.step(animation);
            }
        }
    }

    /// [`step`](Self::step) for an element shown every tick.
    pub fn step_animation(&self, animations: &AnimationFile, state: &mut ElementState) {
        self.step(animations, state, true);
    }

    /// The frame its animation shows, when it has one: `None` for an element that isn't an
    /// action, or whose action the file lacks with no sprite to fall back on. One not started yet
    /// shows its first. An action the file lacks shows its fallback sprite, as a still frame.
    pub fn animation_frame(&self, animations: &AnimationFile, state: &ElementState) -> Option<AnimationFrame> {
        if !matches!(self.element_type, ElementType::Animation(_)) {
            return None;
        }
        match self.picture_in(animations) {
            ElementPicture::Action(animation) => Some(state.animation().frame(animation)),
            ElementPicture::Still(sprite) => Some(AnimationFrame::still(sprite)),
            ElementPicture::Nothing | ElementPicture::Text => None,
        }
    }

    /// The frame a picture its owner keeps shows, when it is an animation: see
    /// [`step_kept_picture`](Self::step_kept_picture). An action the file lacks shows its
    /// fallback sprite, as [`animation_frame`](Self::animation_frame) does.
    pub fn kept_picture_frame(&self, animations: &AnimationFile, state: &AnimationState) -> Option<AnimationFrame> {
        if !matches!(self.element_type, ElementType::Animation(_)) {
            return None;
        }
        match self.picture_in(animations) {
            ElementPicture::Action(animation) => Some(state.frame(animation)),
            ElementPicture::Still(sprite) => Some(AnimationFrame::still(sprite)),
            ElementPicture::Nothing | ElementPicture::Text => None,
        }
    }

    /// The font it draws with, when it draws text.
    pub fn font(&self) -> Option<FontSelection> {
        match &self.element_type {
            ElementType::Text { font, .. } => Some(*font),
            _ => None,
        }
    }
}

/// What an element shows, found in the file its actions are in: see
/// [`ElementDefinition::picture_in`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ElementPicture<'a> {
    /// Nothing: no `anim`, `spr` or `font`, or an action the file lacks with no `spr`.
    Nothing,
    /// A sprite: its `spr`, or the one written beside an action the file lacks.
    Still(SpriteId),
    /// An action the file has.
    Action(&'a Animation),
    /// A text.
    Text,
}

/// What the element draws. Follows Ikemen-GO,
/// which draws an action over a sprite, and either over a text: the first given of `anim`, `spr`
/// and `font` (with `text`) is what it draws. An `anim` whose action the file lacks shows the
/// `spr` written beside it ([`read_fallback_sprite`]), or nothing. A text is read as
/// [`element_text`] reads it: a quoted one has its escapes read.
fn read_element_type(keys: &KeyGroup) -> ElementType {
    if let Some(action) = keys.integer("anim") {
        return ElementType::Animation(action);
    }
    if let Some(sprite) = keys.text("spr").and_then(SpriteId::from_value) {
        return ElementType::Static(sprite);
    }
    read_text_type(keys)
}

/// What an element written with a `font` draws: that text; nothing without a `font`.
fn read_text_type(keys: &KeyGroup) -> ElementType {
    match keys.text("font") {
        Some(written) => ElementType::Text {
            font: FontSelection::from_value(written).unwrap_or_default(),
            text: keys
                .entry("text")
                .map_or_else(String::new, |entry| element_text(entry.value, entry.quoted)),
        },
        None => ElementType::None,
    }
}

/// `spr` when `anim` is written too: the sprite shown in place of an action the file lacks.
/// `None` when either isn't written. Follows Ikemen-GO.
fn read_fallback_sprite(keys: &KeyGroup) -> Option<SpriteId> {
    keys.integer("anim")?;
    keys.text("spr").and_then(SpriteId::from_value)
}

/// Whether the written `key`, `facing` or `vfacing`, flips. `None` when it isn't written. Follows
/// Ikemen-GO: any negative number flips, and any other value doesn't.
fn read_flip(keys: &KeyGroup, key: &str) -> Option<bool> {
    keys.text(key)
        .map(|value| ValueList::new(value).integer(0).is_some_and(|facing| facing < 0))
}

/// Where and how it is drawn.
fn read_placement(keys: &KeyGroup) -> ElementDefinition {
    let base = ElementDefinition::default();
    ElementDefinition {
        element_type: ElementType::None,
        fallback_sprite: None,
        offset: keys.get_or("offset", base.offset),
        flip: Flip {
            horizontal: read_flip(keys, "facing").unwrap_or(base.flip.horizontal),
            vertical: read_flip(keys, "vfacing").unwrap_or(base.flip.vertical),
        },
        scale: keys.get_or("scale", base.scale),
        layer: keys.integer("layerno").unwrap_or(base.layer),
        window: keys.list("window").as_ref().and_then(ElementWindow::read),
        display_time: keys
            .integer("displaytime")
            .map_or(base.display_time, DisplayTime::from_value),
        text_wrap: read_text_wrap(keys).unwrap_or(base.text_wrap),
        angle: keys.float("angle").unwrap_or(base.angle),
        axis_angles: Vec2::new(
            keys.float("xangle").unwrap_or(base.axis_angles.x),
            keys.float("yangle").unwrap_or(base.axis_angles.y),
        ),
    }
}

/// `textwrap`, read as the comment on [`NO_WRAP_INITIAL`] says. `None` when it isn't written or
/// is written empty, which doesn't wrap either: [`ValueSource::text`] trims the value and reads a
/// blank one as absent.
fn read_text_wrap(keys: &KeyGroup) -> Option<TextWrap> {
    let value = keys.text("textwrap")?;
    Some(
        if value == NO_WRAP_ZERO || starts_with_ignore_case(value, NO_WRAP_INITIAL) {
            TextWrap::None
        } else if starts_with_ignore_case(value, CHARACTERS_WRAP_INITIAL) {
            TextWrap::Characters
        } else {
            TextWrap::Words
        },
    )
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn read(keys: &str, prefix: &str) -> ElementDefinition {
        let file = TextFile::parse(&format!("[Select Info]\n{keys}"));
        ElementDefinition::from_section(file.section("Select Info").unwrap(), prefix)
    }

    #[test]
    fn reads_what_an_element_draws() {
        let element = read("a.spr = 1,2\na.anim = 160\na.font = 1\n", "a");
        assert_eq!(
            element.element_type,
            ElementType::Animation(160),
            "an action over a sprite"
        );
        assert_eq!(
            element.fallback_sprite,
            Some(SpriteId::new(1, 2)),
            "the sprite kept for an action the file lacks"
        );
        assert_eq!(read("a.spr = 1,2\n", "a").fallback_sprite, None, "a sprite alone");
        assert_eq!(read("a.anim = 160\n", "a").fallback_sprite, None, "an action alone");
        let element = read("a.font = 1\na.spr = 1,2\n", "a");
        assert_eq!(
            element.element_type,
            ElementType::Static(SpriteId::new(1, 2)),
            "a sprite over a text"
        );
        let element = read("p1.cursor.active.anim = 160\n", "p1.cursor.active");
        assert_eq!(element.element_type, ElementType::Animation(160));
        let element = read("title.font = 3,2\ntitle.text = \"VS\"\n", "title");
        let ElementType::Text { font, text } = element.element_type else {
            panic!("text")
        };
        assert_eq!((font.font, font.bank, text.as_str()), (3, 2, "VS"));
        assert!(!read("", "p1.face").draws_something());
    }

    #[test]
    fn an_element_read_as_a_text_writes_its_font_whatever_picture_is_beside_it() {
        let file = TextFile::parse(
            "[Name]\na.spr = 1,2\na.anim = 160\na.font = 3,1\na.text = KFM\nb.spr = 1,2\nc.anim = 160\n",
        );
        let section = file.section("Name").unwrap();
        let ElementType::Text { font, text } = ElementDefinition::text_from_section(section, "a").element_type else {
            panic!("a text")
        };
        assert_eq!((font.font, font.bank, text.as_str()), (3, 1, "KFM"));
        for prefix in ["b", "c"] {
            let element = ElementDefinition::text_from_section(section, prefix);
            assert!(!element.draws_something(), "{prefix}: a picture alone draws nothing");
            assert_eq!(element.fallback_sprite, None);
        }
    }

    /// What [`ElementPicture`] an element shows, by number.
    #[derive(PartialEq, Debug)]
    enum Shown {
        Nothing,
        Still(SpriteId),
        Action(i32),
        Text,
    }

    /// An element written with `keys`, with action 99 in its file when `has_action`: what it
    /// shows, and the sprite each of its first two ticks shows, as
    /// [`ElementDefinition::animation_frame`] gives it.
    fn sprites_shown(keys: &str, has_action: bool) -> (Shown, Vec<Option<SpriteId>>) {
        let action = if has_action {
            "[Begin Action 99]\n2,0, 0,0, 1\n2,1, 0,0, 1\n"
        } else {
            ""
        };
        let file = TextFile::parse(&format!("[Select Info]\n{keys}{action}"));
        let element = ElementDefinition::from_section(file.section("Select Info").unwrap(), "a");
        let animations = AnimationFile::from_text(&file);
        let mut state = ElementState::new();
        let sprites = (0..2)
            .map(|_| {
                element.step_animation(&animations, &mut state);
                element.animation_frame(&animations, &state).map(|frame| frame.sprite)
            })
            .collect();
        let shown = match element.picture_in(&animations) {
            ElementPicture::Nothing => Shown::Nothing,
            ElementPicture::Still(sprite) => Shown::Still(sprite),
            ElementPicture::Action(animation) => Shown::Action(animation.number),
            ElementPicture::Text => Shown::Text,
        };
        (shown, sprites)
    }

    #[test]
    fn an_action_the_file_lacks_shows_the_sprite_written_beside_it() {
        let both = "a.anim = 99\na.spr = 1,0\n";
        let (shown, sprites) = sprites_shown(both, false);
        assert_eq!(shown, Shown::Still(SpriteId::new(1, 0)));
        assert_eq!(sprites, [Some(SpriteId::new(1, 0)); 2], "sprite 1,0, still");
        let (shown, sprites) = sprites_shown(both, true);
        assert_eq!(shown, Shown::Action(99));
        assert_eq!(
            sprites,
            [Some(SpriteId::new(2, 0)), Some(SpriteId::new(2, 1))],
            "the action, when the file has it"
        );
        assert_eq!(
            sprites_shown("a.anim = 99\n", false),
            (Shown::Nothing, vec![None, None]),
            "no sprite to fall back on"
        );
        let (shown, sprites) = sprites_shown("a.spr = 1,0\n", false);
        assert_eq!(shown, Shown::Still(SpriteId::new(1, 0)), "a sprite alone");
        assert_eq!(sprites, [None, None], "a sprite element plays no action");
        assert_eq!(sprites_shown("a.font = 1\n", false).0, Shown::Text);
    }

    /// The text an element of `keys` draws.
    fn text_of(keys: &str) -> String {
        let file = TextFile::parse(&format!("[Select Info]\n{keys}"));
        let section = file.section("Select Info").unwrap();
        match ElementDefinition::from_section(section, "a").element_type {
            ElementType::Text { text, .. } => text,
            other => panic!("a text, not {other:?}"),
        }
    }

    #[test]
    fn a_quoted_text_has_its_escapes_read_and_keeps_its_spaces() {
        assert_eq!(text_of("a.font = 1\na.text = \"  One\\nTwo\\t \"\n"), "  One\nTwo\t ");
        assert_eq!(
            text_of("a.font = 1\na.text = One\\nTwo\\t\n"),
            "One\nTwo\\t",
            "unquoted, only a written line break is read"
        );
        assert_eq!(text_of("a.font = 1\n"), "", "no text");
    }

    #[test]
    fn only_a_negative_facing_flips() {
        let flip = |facing: &str| {
            read(
                &format!("a.spr = 1,1\na.facing = {facing}\na.vfacing = {facing}\n"),
                "a",
            )
            .flip
        };
        let flipped = Flip {
            horizontal: true,
            vertical: true,
        };
        assert_eq!(flip("-1"), flipped);
        assert_eq!(flip("-2"), flipped, "any negative number");
        assert_eq!(flip("1"), Flip::default());
        assert_eq!(flip("0"), Flip::default());
        assert_eq!(flip("H"), Flip::default(), "no number");
        assert_eq!(
            read("a.spr = 1,1\na.facing = -1\n", "a").flip,
            Flip {
                horizontal: true,
                vertical: false
            }
        );
    }

    #[test]
    fn reads_the_text_wrap() {
        let wrap = |value: &str| read(&format!("a.font = 1\na.textwrap = {value}\n"), "a").text_wrap;
        for words in ["w", "W", "1", "words", "pt", "l", "00", "x"] {
            assert_eq!(wrap(words), TextWrap::Words, "{words:?} wraps words");
        }
        for characters in ["c", "C", "chars"] {
            assert_eq!(
                wrap(characters),
                TextWrap::Characters,
                "{characters:?} wraps characters"
            );
        }
        for none in ["0", "n", "N", "none", " none "] {
            assert_eq!(wrap(none), TextWrap::None, "{none:?} doesn't wrap");
        }
        assert_eq!(wrap(""), TextWrap::None, "an empty value reads as none written");
        assert_eq!(
            read("a.font = 1\n", "a").text_wrap,
            TextWrap::None,
            "nor does a text without it"
        );
    }

    #[test]
    fn reads_placement_and_a_window_in_either_order() {
        let element = read(
            "a.spr = 1,1\na.offset = 4,5\na.scale = 2,3\na.layerno = 1\na.window = 739,959, 0,0\n",
            "a",
        );
        assert_eq!(element.offset, Vec2::new(4.0, 5.0));
        assert_eq!(element.scale, Vec2::new(2.0, 3.0));
        assert_eq!(element.layer, 1);
        assert_eq!(
            element.window.map(|window| window.rectangle()),
            Some(mugen_geometry::Rectangle::new(0.0, 0.0, 739.0, 959.0))
        );
    }
}
