//! [`FightScreenView`]: the bars and the rest drawn around a fight.
//!
//! Everything goes on shared layers, which the engine keeps cached. An animated
//! element that shows changes only when its frame does, and a bar's clip only when
//! its value does. Each side's life bars, faces and names follow its layout: the plain one,
//! Simul's with its partner, or Turns' with a row of the members not fighting.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_characters::CharacterData;
use mugen_elements::{ElementDefinition, ElementState, ElementType};
use mugen_fight::{
    BarElements, BarSpan, ComboState, FightScreenCombo, FightScreenDefinition, FightScreenLayer, FightScreenLayout,
    FightScreenName, FightScreenTeammates, FightScreenWinIcons, FightState, PowerBar, WinIcon, WinIconPlaces,
    WinIconsState, WonRound, BACKGROUND_ELEMENT_COUNT, FACE_BACKGROUND_ELEMENT_COUNT, MOST_CHARACTERS, SIDE_COUNT,
};
use mugen_fonts::TextWrap;
use mugen_geometry::{CoordinateSpace, Rectangle, Vec2};
use retro_mugen_game::FightResources;

use crate::images::{item_clip, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{element_clip, element_wrap, screen_left, screen_right, ElementSource, ElementView};
use crate::views::fight_sprite_cache::FightSpriteCache;
use crate::views::portrait_view::{FightPortraitsView, PortraitCharacters};
use crate::views::text::{MotifFonts, TextLine};
use crate::views::turned_letters::LetterTurn;

/// What a timer without a limit shows.
const NO_LIMIT_TEXT: &str = "o";
/// Every letter a timer or a count of wins can come to, made while the fight prepares.
const ALL_COUNTER_TEXT: &str = "0123456789o";
/// Room for an `i32` written in decimal.
const NUMBER_TEXT_ROOM: usize = 11;

/// `value` written in decimal into `room`, without allocating: what a counter shows each time
/// it changes.
fn number_text(value: i32, room: &mut [u8; NUMBER_TEXT_ROOM]) -> &str {
    let mut left = value.unsigned_abs();
    let mut start = room.len();
    loop {
        start -= 1;
        room[start] = b'0' + (left % 10) as u8;
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if value < 0 {
        start -= 1;
        room[start] = b'-';
    }
    std::str::from_utf8(&room[start..]).unwrap_or_default()
}

/// What a count of hits or wins writes its number in place of. Follows Ikemen-GO: only the first
/// `%i` of a text is replaced; anything else is written as it is.
const COUNT_PLACEHOLDER: &str = "%i";
/// What a count without a text of its own writes: the number alone. Follows Ikemen-GO.
const DEFAULT_COUNT_FORMAT: &str = COUNT_PLACEHOLDER;

/// A text a count is written into: what comes before its placeholder, and what comes after it
/// when it has one. Read once, then written again for each count without allocating.
#[derive(Clone, PartialEq, Debug)]
struct CountText {
    before: String,
    after: Option<String>,
}

impl CountText {
    /// What a count drawn by `element` is written into: its own `text`, or the count alone when
    /// it has none. Follows Ikemen-GO, for the power bars' counters and the win icons' alike: the
    /// count takes the place of the first `%i`, so `Lv %i` writes `Lv 3` for power level 3.
    fn of(element: &ElementDefinition) -> Self {
        match &element.element_type {
            ElementType::Text { text, .. } if !text.is_empty() => Self::parse(text),
            _ => Self::parse(DEFAULT_COUNT_FORMAT),
        }
    }

    /// Reads `text`, split at its first placeholder.
    fn parse(text: &str) -> Self {
        match text.split_once(COUNT_PLACEHOLDER) {
            Some((before, after)) => Self {
                before: before.to_string(),
                after: Some(after.to_string()),
            },
            None => Self {
                before: text.to_string(),
                after: None,
            },
        }
    }

    /// The most bytes it writes, for any count.
    fn most_bytes(&self) -> usize {
        self.before.len() + self.after.as_ref().map_or(0, |after| NUMBER_TEXT_ROOM + after.len())
    }

    /// How many line breaks it writes.
    fn line_breaks(&self) -> usize {
        let breaks = |text: &str| text.matches('\n').count();
        breaks(&self.before) + self.after.as_deref().map_or(0, breaks)
    }

    /// Writes it whole with `count` into `written`, which it clears first: nothing is allocated
    /// when that has room for [`most_bytes`](Self::most_bytes).
    fn write_into(&self, count: i32, written: &mut String) {
        let mut digits = [0; NUMBER_TEXT_ROOM];
        self.write_value_into(number_text(count, &mut digits), written);
    }

    /// Writes it with `value` in place of its placeholder, as [`write_into`](Self::write_into)
    /// does.
    fn write_value_into(&self, value: &str, written: &mut String) {
        written.clear();
        written.push_str(&self.before);
        if let Some(after) = &self.after {
            written.push_str(value);
            written.push_str(after);
        }
    }
}

/// What `fight`'s portraits are drawn from.
fn portrait_characters(fight: &FightResources) -> PortraitCharacters<'_> {
    PortraitCharacters {
        characters: &fight.characters,
        local_width: fight.fight_screen.local_width,
    }
}

/// How many layers a fight screen draws on: `layerno` 0, 1 and 2.
pub(crate) const FIGHT_SCREEN_LAYER_COUNT: usize = 3;
/// The highest `layerno` a fight screen draws on.
const HIGHEST_LAYER_NUMBER: i32 = 2;

/// The layer `element` is drawn on, if any. Follows Ikemen-GO: a `layerno` past 2 draws on
/// layer 2, and a negative one, which Ikemen-GO keeps for a pass of its own, draws nothing here.
pub(crate) fn drawn_layer(element: &ElementDefinition) -> Option<FightScreenLayer> {
    FightScreenLayer::of(element)
        .or_else(|| (element.layer > HIGHEST_LAYER_NUMBER).then_some(FightScreenLayer::OverStage))
}

/// Where `layer` is among the fight screen's layers, from the lowest.
pub(crate) fn layer_index(layer: FightScreenLayer) -> usize {
    match layer {
        FightScreenLayer::UnderPlayers => 0,
        FightScreenLayer::OverPlayers => 1,
        FightScreenLayer::OverStage => 2,
    }
}

/// The fight screen's layers.
pub(crate) struct FightScreenLayers {
    pub(crate) under_players: DrawLayer,
    pub(crate) over_players: DrawLayer,
    pub(crate) over_stage: DrawLayer,
    /// The layers the combo counters are drawn on, by `layerno`, each just over the layer of the
    /// rest of the fight screen of the same `layerno`. Follows Ikemen-GO: a combo is drawn on its
    /// own `layerno` after the bars and the rest of that layer, and `NoBarDisplay` leaves it
    /// alone.
    pub(crate) combos: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
}

impl FightScreenLayers {
    /// The layer an element goes on, `None` for one that isn't drawn.
    pub(crate) fn of(&mut self, element: &ElementDefinition) -> Option<&mut DrawLayer> {
        drawn_layer(element).map(|layer| self.get(layer))
    }

    fn get(&mut self, layer: FightScreenLayer) -> &mut DrawLayer {
        match layer {
            FightScreenLayer::UnderPlayers => &mut self.under_players,
            FightScreenLayer::OverPlayers => &mut self.over_players,
            FightScreenLayer::OverStage => &mut self.over_stage,
        }
    }

    /// The layer the combo counters of `layer` are drawn on.
    fn combos_of(&mut self, layer: FightScreenLayer) -> &mut DrawLayer {
        &mut self.combos[layer_index(layer)]
    }
}

/// The layer `combo` is drawn on, if any. Our own rule: a combo is drawn whole on its counter's
/// layer, the default layer of both its parts.
fn combo_layer(combo: &FightScreenCombo) -> Option<FightScreenLayer> {
    drawn_layer(&combo.counter)
}

/// What making an element takes.
struct ElementMaker<'a, 'b> {
    renderer: &'a mut Renderer,
    images: &'a mut ScreenImages,
    layers: &'a mut FightScreenLayers,
    source: ElementSource<'b>,
}

impl ElementMaker<'_, '_> {
    /// `element` at `anchor`, hidden, on the layer its `layerno` names: nothing for one that isn't
    /// drawn.
    fn element(&mut self, element: &ElementDefinition, anchor: Vec2) -> anyhow::Result<ElementView> {
        let Some(layer) = self.layers.of(element) else {
            return Ok(ElementView::empty());
        };
        ElementView::create_on_layer(self.renderer, self.images, layer, self.source, element, anchor)
    }

    /// One element per background, in the order they are drawn: a bar's three, or the four of a
    /// face or a row of teammates.
    fn backgrounds<const COUNT: usize>(
        &mut self,
        elements: &[ElementDefinition; COUNT],
        anchor: Vec2,
    ) -> anyhow::Result<[ElementView; COUNT]> {
        let mut views = std::array::from_fn(|_| ElementView::empty());
        for (view, element) in views.iter_mut().zip(elements) {
            *view = self.element(element, anchor)?;
        }
        Ok(views)
    }

    /// A counter that is a sprite or an animation, which shows in place of what it would
    /// write; empty for any other.
    ///
    /// Our own rule: the documentation says a number can't be drawn with a sprite or an
    /// animation, and says nothing of what one given so does; it is drawn as any other sprite or
    /// animation of the fight screen is, where the number would be, and the number isn't shown.
    fn counter_picture(&mut self, element: &ElementDefinition, anchor: Vec2) -> anyhow::Result<ElementView> {
        match element.element_type {
            ElementType::Static(_) | ElementType::Animation(_) => self.element(element, anchor),
            ElementType::None | ElementType::Text { .. } => Ok(ElementView::empty()),
        }
    }

    /// A counter showing `text`, made now so its glyphs upload with the rest, clipped to the
    /// element's window and facing as it says. `None` when it isn't a text, or its window is empty.
    fn counter(
        &mut self,
        element: &ElementDefinition,
        anchor: Vec2,
        text: &str,
    ) -> anyhow::Result<Option<CounterView>> {
        let Some(font) = element.font() else {
            return Ok(None);
        };
        let Some(layer) = drawn_layer(element) else {
            return Ok(None);
        };
        let Some(clip) = element_clip(element, &self.source.space)? else {
            return Ok(None);
        };
        let space = self.source.space;
        let position = space.to_output(anchor + element.offset);
        let mut line = TextLine::new(
            font,
            position,
            Vec2::splat(space.scale) * element.scale,
            self.source.right_aligned_shift,
        )
        .flipped(element.flip)
        .shifted_when_flipped(self.source.flip_pixel)
        .wrapped(element_wrap(element, &space))
        .turned(LetterTurn::of(element, self.source.perspective));
        line.set_text(
            self.renderer,
            self.images,
            self.layers.get(layer),
            self.source.fonts,
            text,
        )?;
        if let Some(clip) = clip {
            line.set_clip(self.renderer, clip)?;
        }
        Ok(Some(CounterView { line, layer }))
    }
}

/// A bar's `mid` or `front` that is a wrapping text without a window.
///
/// Our own rule, after how a sprite fill shows: it is drawn where the bar is, clipped to the
/// stretch its fill covers, and wraps within that stretch as within a window, kept to the screen
/// when the stretch goes past it. It is laid out again only when the room that leaves changes.
struct FillText {
    line: TextLine,
    layer: FightScreenLayer,
}

impl FillText {
    /// Shows it clipped to `clip`, wrapped within `stretch`, its left and right edges in output
    /// pixels; hides it without a clip.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        fonts: &MotifFonts,
        clip: Option<ItemClip>,
        (left, right): (f32, f32),
    ) -> anyhow::Result<()> {
        let Some(clip) = clip else {
            return self.line.set_visible(renderer, false);
        };
        self.line
            .wrap_within(renderer, images, layers.get(self.layer), fonts, left, right)?;
        self.line.set_clip(renderer, clip)?;
        self.line.set_visible(renderer, true)
    }
}

impl ElementMaker<'_, '_> {
    /// `element` as a [`FillText`], hidden, when it is one.
    fn fill_text(&mut self, element: &ElementDefinition, anchor: Vec2) -> anyhow::Result<Option<FillText>> {
        let (ElementType::Text { font, text }, TextWrap::Characters | TextWrap::Words, None) =
            (&element.element_type, element.text_wrap, element.window)
        else {
            return Ok(None);
        };
        let Some(layer) = drawn_layer(element) else {
            return Ok(None);
        };
        let space = self.source.space;
        let mut line = TextLine::new(
            *font,
            space.to_output(anchor + element.offset),
            Vec2::splat(space.scale) * element.scale,
            self.source.right_aligned_shift,
        )
        .flipped(element.flip)
        .shifted_when_flipped(self.source.flip_pixel)
        .wrapped(element_wrap(element, &space))
        .turned(LetterTurn::of(element, self.source.perspective));
        line.set_visible(self.renderer, false)?;
        // Room for its every line, so that wrapping it again as the fill moves makes nothing.
        let line_breaks = text.matches('\n').count();
        line.prepare(
            self.renderer,
            self.images,
            self.layers.get(layer),
            self.source.fonts,
            text.len(),
            line_breaks,
        )?;
        line.set_text(
            self.renderer,
            self.images,
            self.layers.get(layer),
            self.source.fonts,
            text,
        )?;
        Ok(Some(FillText { line, layer }))
    }
}

/// The line that writes `written`, a member's name, as a root player's `name` element says, made
/// hidden. `None` when the element isn't written with a font, or its window is empty: a name is a
/// text only, and one given as a sprite or an animation shows nothing. Follows Ikemen-GO, which
/// reads and draws a fight screen's name as a text alone.
fn name_line(maker: &mut ElementMaker, name: &FightScreenName, written: &str) -> anyhow::Result<Option<CounterView>> {
    let mut line = maker.counter(&name.name, name.anchor(), written)?;
    if let Some(line) = &mut line {
        line.line.set_visible(maker.renderer, false)?;
    }
    Ok(line)
}

/// A root player's name over its background: a line for each member it can be, of which the one
/// fighting shows.
struct NameView {
    background: ElementView,
    /// By member index. Their letters change only when another character takes a member's place,
    /// as survival's computer team's next member does.
    names: Vec<Option<CounterView>>,
    /// The fight's character each member is, by member index.
    characters: Vec<usize>,
    /// The member whose name shows, as last applied.
    shown: Option<usize>,
}

impl NameView {
    fn create_background(maker: &mut ElementMaker, name: &FightScreenName) -> anyhow::Result<ElementView> {
        let mut background = maker.element(&name.background, name.anchor())?;
        background.set_visible(maker.renderer, true)?;
        Ok(background)
    }

    /// The names of `characters`, by member index, hidden until the first update.
    fn create(
        maker: &mut ElementMaker,
        name: &FightScreenName,
        background: ElementView,
        fight: &FightResources,
        characters: Vec<usize>,
    ) -> anyhow::Result<Self> {
        let mut names = Vec::new();
        for &character in &characters {
            names.push(name_line(maker, name, fight.display_name(character))?);
        }
        Ok(Self {
            background,
            names,
            characters,
            shown: None,
        })
    }

    /// Writes again the name of each member that is the fight's character at `character`, which
    /// another character has taken the place of.
    fn rename(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        fight: &FightResources,
        character: usize,
    ) -> anyhow::Result<()> {
        for (member, name) in self.names.iter_mut().enumerate() {
            let Some(name) = name.as_mut().filter(|_| self.characters[member] == character) else {
                continue;
            };
            name.line.set_text(
                renderer,
                images,
                layers.get(name.layer),
                source.fonts,
                fight.display_name(character),
            )?;
            name.line.set_visible(renderer, self.shown == Some(member))?;
        }
        Ok(())
    }

    /// Writes again each name that waits for a face, as names are written only when a member's
    /// character changes: called each frame, they are written once the face is here.
    fn write_waiting(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        fonts: &MotifFonts,
    ) -> anyhow::Result<()> {
        for name in self.names.iter_mut().flatten() {
            name.line
                .write_waiting(renderer, images, layers.get(name.layer), fonts)?;
        }
        Ok(())
    }

    /// Shows `member`'s name, and only it.
    fn show_member(&mut self, renderer: &mut Renderer, member: usize) -> anyhow::Result<()> {
        if self.shown == Some(member) {
            return Ok(());
        }
        self.shown = Some(member);
        for (index, name) in self.names.iter_mut().enumerate() {
            if let Some(name) = name {
                name.line.set_visible(renderer, index == member)?;
            }
        }
        Ok(())
    }
}

/// A side's combo counter: the number, then the text after it, or before it from the right.
/// Each part is a text, a sprite or an animation, and keeps to its own window.
///
/// Follows Ikemen-GO: from the left, the number is drawn where the combo is and the text after
/// it, as far along as the number is wide; from the right, the text is drawn where the combo is
/// and the number before it, as far back as the text is wide. Only a part written with a font is
/// measured: one that isn't moves the other by nothing.
struct ComboView {
    /// What each part writes, when it is written with a font: shown, and measured when it places
    /// the other part.
    counter: Option<ComboLine>,
    text: Option<ComboLine>,
    /// Each part when it is a sprite or an animation.
    counter_picture: ElementView,
    text_picture: ElementView,
    applied: Option<ComboPlacement>,
    space: CoordinateSpace,
}

/// What places a combo's parts, as last applied.
#[derive(Clone, Copy, PartialEq)]
struct ComboPlacement {
    /// The hits both parts write. Follows Ikemen-GO: those shown, which the measured part is
    /// measured with too.
    hits: i32,
    /// Where the counter is across, in motif pixels.
    x: f32,
    /// How big the counter is drawn, as a part of its size, while it pulses.
    counter_scale: f32,
    shown: bool,
    /// Whether each part's own `displaytime` is over, which hides it until the counter comes in
    /// again.
    counter_time_over: bool,
    text_time_over: bool,
}

/// A line of a combo counter, written from its text.
struct ComboLine {
    line: TextLine,
    /// Its text, read once: the hits are written into it each time they change.
    format: CountText,
    /// What it shows, kept so writing it again allocates nothing.
    written: String,
    /// Whether it shows: a text does unless its window is empty.
    shows: bool,
    /// Whether it is measured to place the other part: the counter from the left, the text
    /// from the right.
    measured: bool,
    /// What its measured width is scaled by: its part's `scale` across.
    measuring_scale: f32,
    /// How wide it measures, in motif pixels. Follows Ikemen-GO: its width at its `scale`,
    /// signed as the scale is and not rounded.
    width: f32,
    /// Output pixels to a font pixel, as it was made: what a pulse scales.
    scale: Vec2,
}

/// What a counter without a text of its own writes: the hits alone.
const DEFAULT_COUNTER_FORMAT: &str = DEFAULT_COUNT_FORMAT;

impl ComboLine {
    /// Makes the line of a combo part. `None` for a part that isn't written with a font, which
    /// neither shows a text nor is measured, and for one whose window is empty and isn't measured.
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        source: &ElementSource,
        element: &ElementDefinition,
        default_format: &str,
        measured: bool,
    ) -> anyhow::Result<Option<Self>> {
        let ElementType::Text { font, text } = &element.element_type else {
            return Ok(None);
        };
        let space = source.space;
        let clip = element_clip(element, &space)?;
        let shows = clip.is_some();
        if !shows && !measured {
            return Ok(None);
        }
        let format = CountText::parse(if text.is_empty() { default_format } else { text });
        let most_bytes = format.most_bytes();
        let line_breaks = format.line_breaks();
        let scale = Vec2::splat(space.scale) * element.scale;
        let mut line = TextLine::new(
            *font,
            space.to_output(element.offset),
            scale,
            source.right_aligned_shift,
        )
        .flipped(element.flip)
        .shifted_when_flipped(source.flip_pixel)
        .wrapped(element_wrap(element, &space))
        .turned(LetterTurn::of(element, source.perspective));
        match clip {
            Some(clip) => {
                line.set_visible(renderer, false)?;
                line.prepare(renderer, images, layer, source.fonts, most_bytes, line_breaks)?;
                if let Some(clip) = clip {
                    line.set_clip(renderer, clip)?;
                }
            }
            None => line.prepare_measuring(renderer, images, source.fonts, most_bytes, line_breaks)?,
        }
        Ok(Some(Self {
            line,
            format,
            written: String::with_capacity(most_bytes),
            shows,
            measured,
            measuring_scale: element.scale.x,
            width: 0.0,
            scale,
        }))
    }

    /// Shows the line's text with `hits`, and measures it when it is measured.
    fn write(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        hits: i32,
    ) -> anyhow::Result<()> {
        self.format.write_into(hits, &mut self.written);
        let font_width = if self.shows {
            self.line.set_text(renderer, images, layer, fonts, &self.written)?;
            self.line.font_width()
        } else if self.measured {
            self.line.measure(renderer, images, fonts, &self.written)?
        } else {
            return Ok(());
        };
        self.width = if self.measured {
            font_width * self.measuring_scale
        } else {
            0.0
        };
        Ok(())
    }

    /// How far it moves the other part, in motif pixels: its width when it is measured.
    fn measured_width(line: &Option<Self>) -> f32 {
        line.as_ref()
            .filter(|line| line.measured)
            .map_or(0.0, |line| line.width)
    }

    /// Moves it so it is written from `at`, in motif pixels, and shows it or not.
    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        space: &CoordinateSpace,
        at: Vec2,
        shown: bool,
    ) -> anyhow::Result<()> {
        if !self.shows {
            return Ok(());
        }
        self.line.place(renderer, images, layer, fonts, space.to_output(at))?;
        self.line.set_visible(renderer, shown)
    }

    fn waiting(line: &Option<Self>) -> bool {
        line.as_ref().is_some_and(|line| line.line.waiting())
    }
}

impl ComboView {
    /// Makes both parts, the text's first: the number is drawn over it.
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        source: ElementSource,
        combo: &FightScreenCombo,
    ) -> anyhow::Result<Self> {
        let mut text_picture = ElementView::empty();
        let mut counter_picture = ElementView::empty();
        let mut text = None;
        let mut counter = None;
        // The counter is measured from the left, which the text follows, and the text from the
        // right, which the counter goes before.
        for (element, default_format, picture, line, measured) in [
            (&combo.text, "", &mut text_picture, &mut text, combo.from_right),
            (
                &combo.counter,
                DEFAULT_COUNTER_FORMAT,
                &mut counter_picture,
                &mut counter,
                !combo.from_right,
            ),
        ] {
            if let ElementType::Static(_) | ElementType::Animation(_) = element.element_type {
                // Where it is drawn is set by each update.
                *picture = ElementView::create_on_layer(renderer, images, layer, source, element, Vec2::ZERO)?;
            }
            *line = ComboLine::create(renderer, images, layer, &source, element, default_format, measured)?;
        }
        Ok(Self {
            counter,
            text,
            counter_picture,
            text_picture,
            applied: None,
            space: source.space,
        })
    }

    fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        source: ElementSource,
        combo: &FightScreenCombo,
        state: &ComboState,
    ) -> anyhow::Result<()> {
        // Each tick, as an animation plays on: a picture only changes when its frame does.
        show_frame(
            &mut self.counter_picture,
            renderer,
            images,
            source,
            &combo.counter,
            &state.counter_picture,
        )?;
        show_frame(
            &mut self.text_picture,
            renderer,
            images,
            source,
            &combo.text,
            &state.text_picture,
        )?;
        let placement = ComboPlacement {
            hits: state.shown_hits,
            x: state.x(),
            counter_scale: state.counter_scale(),
            shown: state.shown,
            counter_time_over: state.counter_picture.time_is_over(),
            text_time_over: state.text_picture.time_is_over(),
        };
        let waiting = ComboLine::waiting(&self.counter) || ComboLine::waiting(&self.text);
        if self.applied == Some(placement) && !waiting {
            return Ok(());
        }
        self.applied = Some(placement);
        for line in [&mut self.counter, &mut self.text].into_iter().flatten() {
            line.write(renderer, images, layer, source.fonts, placement.hits)?;
        }
        // A counter written with a font pulses about where it is written from, as a shaking one
        // does when its hits change.
        if let Some(counter) = self.counter.as_mut().filter(|counter| counter.shows) {
            let scale = counter.scale * placement.counter_scale;
            counter.line.set_scale(renderer, images, layer, source.fonts, scale)?;
        }
        let x = placement.x;
        let (counter_x, text_x) = if combo.from_right {
            (x - ComboLine::measured_width(&self.text), x)
        } else {
            (x, x + ComboLine::measured_width(&self.counter))
        };
        let y = combo.position.y as f32;
        let counter_at = Vec2::new(counter_x, y) + combo.counter.offset;
        let text_at = Vec2::new(text_x, y) + combo.text.offset;
        let counter_shown = placement.shown && !placement.counter_time_over;
        let text_shown = placement.shown && !placement.text_time_over;
        let space = self.space;
        if let Some(counter) = &mut self.counter {
            counter.place(renderer, images, layer, source.fonts, &space, counter_at, counter_shown)?;
        }
        if let Some(text) = &mut self.text {
            text.place(renderer, images, layer, source.fonts, &space, text_at, text_shown)?;
        }
        for (picture, at, shown) in [
            (&mut self.counter_picture, counter_at, counter_shown),
            (&mut self.text_picture, text_at, text_shown),
        ] {
            picture.move_picture(renderer, images, source.sprites, space.to_output(at))?;
            picture.set_visible(renderer, shown)?;
        }
        Ok(())
    }
}

/// A number that changes now and then.
struct CounterView {
    line: TextLine,
    layer: FightScreenLayer,
}

/// A part of a bar that shows in a stretch of the output, which can change.
struct ClippedElement {
    view: ElementView,
    /// The part instead of `view`, when it is a fill text.
    text: Option<FillText>,
    /// `None` until the first frame, then what was applied.
    applied: Option<Option<BarSpan>>,
}

impl ClippedElement {
    fn new(view: ElementView) -> Self {
        Self {
            view,
            text: None,
            applied: None,
        }
    }

    /// The part `element`, made by `maker`: as a [`FillText`] when it is one.
    fn create(maker: &mut ElementMaker, element: &ElementDefinition, anchor: Vec2) -> anyhow::Result<Self> {
        match maker.fill_text(element, anchor)? {
            Some(text) => Ok(Self {
                view: ElementView::empty(),
                text: Some(text),
                applied: None,
            }),
            None => Ok(Self::new(maker.element(element, anchor)?)),
        }
    }

    /// Shows the element in `span`, or hides it when there is none. The frame of a
    /// hidden animation isn't looked at, so a bar that doesn't show costs nothing.
    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        element: &ElementDefinition,
        animation: &ElementState,
        span: Option<BarSpan>,
    ) -> anyhow::Result<()> {
        if self.applied != Some(span) {
            self.applied = Some(span);
            let clip = span.map(|span| span_clip(span, &source.space)).transpose()?.flatten();
            self.view.set_visible(renderer, clip.is_some())?;
            if let Some(clip) = clip {
                self.view.set_clip(renderer, clip)?;
            }
            if let Some(text) = &mut self.text {
                // Within the fill's stretch, kept to the screen.
                let screen = (screen_left(&source.space), screen_right(&source.space));
                let offset = source.space.offset.x;
                let stretch = span.map_or(screen, |span| {
                    (
                        (span.left as f32 + offset).max(screen.0),
                        (span.right as f32 + offset).min(screen.1),
                    )
                });
                text.show(renderer, images, layers, source.fonts, clip, stretch)?;
            }
        }
        if span.is_some() {
            show_frame(&mut self.view, renderer, images, source, element, animation)?;
        }
        Ok(())
    }
}

/// A span as a clip the height of the output.
fn span_clip(span: BarSpan, space: &CoordinateSpace) -> anyhow::Result<Option<ItemClip>> {
    let left = span.left as f32 + space.offset.x;
    let right = span.right as f32 + space.offset.x;
    item_clip(Rectangle::new(
        left,
        space.offset.y,
        right,
        space.offset.y + space.size().y,
    ))
}

/// Shows the frame of `element`, which `view` was made from, that `animation` is at, when it is
/// an animation, and hides the element while its time is over, whatever it draws.
fn show_frame(
    view: &mut ElementView,
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    source: ElementSource,
    element: &ElementDefinition,
    animation: &ElementState,
) -> anyhow::Result<()> {
    debug_assert!(
        view.plays_action_of(element),
        "a view shows the element it was made from"
    );
    view.hide_when_time_is_over(renderer, animation)?;
    view.show_action_frame(
        renderer,
        images,
        source.sprites,
        source.animations,
        animation.animation(),
    )
}

/// What a power bar's counter can show.
const ALL_POWER_LEVEL_DIGITS: &str = "0123456789";

/// A power bar's counter written with a font, and the text it writes the power level into.
struct PowerCounterView {
    counter: CounterView,
    /// Its text, read once: the level is written into it each time it changes.
    text: CountText,
    /// What it shows, kept so writing it again allocates nothing.
    written: String,
}

impl PowerCounterView {
    /// `element`'s counter, made with every digit its text can write, so their glyphs upload
    /// with the rest. `None` when it isn't written with a font.
    fn create(maker: &mut ElementMaker, element: &ElementDefinition, anchor: Vec2) -> anyhow::Result<Option<Self>> {
        let text = CountText::of(element);
        let mut written = String::with_capacity(text.most_bytes());
        text.write_value_into(ALL_POWER_LEVEL_DIGITS, &mut written);
        let counter = maker.counter(element, anchor, &written)?;
        written.clear();
        Ok(counter.map(|counter| Self { counter, text, written }))
    }

    /// Writes power `level` into its text and shows it.
    fn write(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        fonts: &MotifFonts,
        level: i32,
    ) -> anyhow::Result<()> {
        self.text.write_into(level, &mut self.written);
        let counter = &mut self.counter;
        counter
            .line
            .set_text(renderer, images, layers.get(counter.layer), fonts, &self.written)
    }
}

/// The parts of a life or power bar but its backgrounds.
struct BarView {
    mid: ClippedElement,
    front: ClippedElement,
}

impl BarView {
    /// A bar's fill parts: its `mid`, then its `front` over it.
    fn create(maker: &mut ElementMaker, bar: &BarElements) -> anyhow::Result<Self> {
        let anchor = bar.anchor();
        let mid = ClippedElement::create(maker, &bar.mid, anchor)?;
        let front = ClippedElement::create(maker, &bar.front, anchor)?;
        Ok(Self { mid, front })
    }
}

/// A bar's backgrounds and its fill parts. Follows Ikemen-GO: each bar draws its `bg0`, `bg1`
/// and `bg2`, then its fill, before the next bar draws anything.
fn bar_with_backgrounds(
    maker: &mut ElementMaker,
    bar: &BarElements,
) -> anyhow::Result<([ElementView; BACKGROUND_ELEMENT_COUNT], BarView)> {
    let backgrounds = maker.backgrounds(&bar.backgrounds, bar.anchor())?;
    let fill = BarView::create(maker, bar)?;
    Ok((backgrounds, fill))
}

/// A timer: its background and its count.
struct TimeView {
    background: ElementView,
    counter: Option<CounterView>,
    /// The counter when it is a sprite or an animation.
    counter_picture: ElementView,
    applied_count: Option<Option<i32>>,
}

/// What the fight screen shows of a root player: its life bar, face and name, from its side's
/// layout.
struct RootView {
    layout: FightScreenLayout,
    /// Its `pN` in the layout, from 0: its player number less one.
    player: usize,
    life_backgrounds: [ElementView; BACKGROUND_ELEMENT_COUNT],
    life: BarView,
    face_backgrounds: [ElementView; FACE_BACKGROUND_ELEMENT_COUNT],
    name: NameView,
}

/// A side's row of teammates, when it fights in turns. The faces are portraits.
struct TeammatesView {
    side: usize,
    /// By place.
    backgrounds: Vec<[ElementView; FACE_BACKGROUND_ELEMENT_COUNT]>,
    /// The knocked-out mark of each place, by place. Follows Ikemen-GO: a place shows it over
    /// the face of a member knocked out.
    knocked_out: Vec<ElementView>,
}

impl TeammatesView {
    /// `side`'s row, with a place for each of its members but the one fighting. Follows
    /// Ikemen-GO: the furthest place is drawn first, each place its backgrounds, then its face,
    /// then its knocked-out mark.
    fn create(
        maker: &mut ElementMaker,
        portraits: &mut FightPortraitsView,
        row: &FightScreenTeammates,
        side: usize,
        characters: Vec<usize>,
    ) -> anyhow::Result<Self> {
        let places = characters.len().saturating_sub(1);
        let mut backgrounds = Vec::with_capacity(places);
        let mut knocked_out = Vec::with_capacity(places);
        for place in (0..places).rev() {
            let anchor = row.anchor(place);
            backgrounds.push(maker.backgrounds(&row.backgrounds, anchor)?);
            portraits.plan_teammate(maker.layers, &row.face, anchor, side, place, characters.clone());
            knocked_out.push(maker.element(&row.knocked_out, anchor)?);
        }
        backgrounds.reverse();
        knocked_out.reverse();
        Ok(Self {
            side,
            backgrounds,
            knocked_out,
        })
    }
}

/// The fight screen's items.
pub(crate) struct FightScreenView {
    /// By root slot.
    roots: Vec<RootView>,
    power_backgrounds: Vec<[ElementView; BACKGROUND_ELEMENT_COUNT]>,
    power_bars: Vec<BarView>,
    power_counters: Vec<Option<PowerCounterView>>,
    /// Each side's power counter when it is a sprite or an animation.
    power_counter_pictures: Vec<ElementView>,
    applied_levels: [Option<i32>; SIDE_COUNT],
    teammates: Vec<TeammatesView>,
    portraits: FightPortraitsView,
    /// Each side's combo counter and the layer it is drawn on: `None` for one that isn't drawn.
    combos: [Option<(FightScreenLayer, ComboView)>; SIDE_COUNT],
    time: TimeView,
    win_icons: [SideWinIconsView; SIDE_COUNT],
    /// What [`FightSpriteCache::revision`] said of each character when its portraits and names
    /// were last made. What [`FightSpriteCache::face_revision`] said when its faces were, the
    /// portraits keep.
    applied_revisions: [u32; MOST_CHARACTERS],
}

impl FightScreenView {
    /// Makes every element of `fight`'s fight screen, hidden. Their first frame shows them.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        fight: &FightResources,
    ) -> anyhow::Result<Self> {
        let definition = &fight.fight_screen;
        let roots = fight.teams.roots();
        let layouts: [FightScreenLayout; SIDE_COUNT] = FightScreenLayout::of_each_side(&fight.teams);
        // Follows Ikemen-GO: each kind of part is drawn side by side, and on a side from its
        // leader on, every part of the kind before the next kind: on each layer the life bars,
        // then the power bars, the faces, the names, the timer and the win icons.
        let mut drawing_order: Vec<usize> = (0..roots.len()).collect();
        drawing_order.sort_by_key(|&slot| (roots[slot].side, slot));
        let mut maker = ElementMaker {
            renderer,
            images,
            layers,
            source,
        };
        let parts = |slot: usize| definition.layout(layouts[roots[slot].side]);
        let player = |slot: usize| roots[slot].player_number - 1;
        let mut lives: Vec<Option<([ElementView; BACKGROUND_ELEMENT_COUNT], BarView)>> =
            std::iter::repeat_with(|| None).take(roots.len()).collect();
        for &slot in &drawing_order {
            let life = &parts(slot).life_bars[player(slot)];
            lives[slot] = Some(bar_with_backgrounds(&mut maker, &life.bar)?);
        }
        let mut power_backgrounds = Vec::with_capacity(SIDE_COUNT);
        let mut power_bars = Vec::with_capacity(SIDE_COUNT);
        let mut power_counters = Vec::with_capacity(SIDE_COUNT);
        let mut power_counter_pictures = Vec::with_capacity(SIDE_COUNT);
        for power in &definition.power_bars {
            let (backgrounds, bar) = bar_with_backgrounds(&mut maker, &power.bar)?;
            power_backgrounds.push(backgrounds);
            power_bars.push(bar);
            let anchor = power.bar.anchor();
            power_counters.push(PowerCounterView::create(&mut maker, &power.counter, anchor)?);
            power_counter_pictures.push(maker.counter_picture(&power.counter, anchor)?);
        }
        let mut portraits = FightPortraitsView::new();
        let mut teammates = Vec::new();
        let mut faces: Vec<Option<[ElementView; FACE_BACKGROUND_ELEMENT_COUNT]>> =
            std::iter::repeat_with(|| None).take(roots.len()).collect();
        for &slot in &drawing_order {
            let side = roots[slot].side;
            let characters: Vec<usize> = fight.teams.characters_of(slot).collect();
            // A side's row of teammates goes under its leader's face.
            if slot == fight.teams.leader_of(side) && layouts[side] == FightScreenLayout::Turns {
                let row = &definition.teammates[side];
                teammates.push(TeammatesView::create(
                    &mut maker,
                    &mut portraits,
                    row,
                    side,
                    characters.clone(),
                )?);
            }
            let face = &parts(slot).faces[player(slot)];
            faces[slot] = Some(maker.backgrounds(&face.backgrounds, face.anchor())?);
            portraits.plan_root(maker.layers, &face.portrait, face.anchor(), side, slot, characters);
        }
        let mut names: Vec<Option<NameView>> = std::iter::repeat_with(|| None).take(roots.len()).collect();
        for &slot in &drawing_order {
            let name = &parts(slot).names[player(slot)];
            let background = NameView::create_background(&mut maker, name)?;
            let characters = fight.teams.characters_of(slot).collect();
            names[slot] = Some(NameView::create(&mut maker, name, background, fight, characters)?);
        }
        let time = &definition.time;
        let time_view = TimeView {
            background: maker.element(&time.background, time.anchor())?,
            counter: maker.counter(&time.counter, time.anchor(), ALL_COUNTER_TEXT)?,
            counter_picture: maker.counter_picture(&time.counter, time.anchor())?,
            applied_count: None,
        };
        let wins_needed = fight.teams.wins_needed(definition.round.match_wins);
        let mut win_icons = Vec::with_capacity(SIDE_COUNT);
        for (icons, wins_needed) in definition.win_icons.iter().zip(wins_needed) {
            win_icons.push(SideWinIconsView::create(&mut maker, icons, definition, wins_needed)?);
        }
        let mut combos = Vec::with_capacity(SIDE_COUNT);
        for combo in &definition.combos {
            let view = match combo_layer(combo) {
                Some(layer) => {
                    let combo_layer = maker.layers.combos_of(layer);
                    let view = ComboView::create(maker.renderer, maker.images, combo_layer, maker.source, combo)?;
                    Some((layer, view))
                }
                None => None,
            };
            combos.push(view);
        }
        let mut roots_views = Vec::with_capacity(roots.len());
        for (slot, ((life, face), name)) in lives.into_iter().zip(faces).zip(names).enumerate() {
            let (Some((life_backgrounds, life)), Some(face_backgrounds), Some(name)) = (life, face, name) else {
                anyhow::bail!("every root player's parts are made");
            };
            roots_views.push(RootView {
                layout: layouts[roots[slot].side],
                player: player(slot),
                life_backgrounds,
                life,
                face_backgrounds,
                name,
            });
        }
        let into_sides = |name: &str, len: usize| anyhow::anyhow!("{len} {name}, not one a side");
        Ok(Self {
            roots: roots_views,
            power_backgrounds,
            power_bars,
            power_counters,
            power_counter_pictures,
            applied_levels: [None; SIDE_COUNT],
            teammates,
            portraits,
            combos: combos
                .try_into()
                .map_err(|combos: Vec<_>| into_sides("combos", combos.len()))?,
            time: time_view,
            win_icons: win_icons
                .try_into()
                .map_err(|icons: Vec<_>| into_sides("win icons", icons.len()))?,
            applied_revisions: [0; MOST_CHARACTERS],
        })
    }

    /// Makes again what shows a character that has taken another's place since the last frame,
    /// survival's next member of the computer's team, once its images are: its portraits and its
    /// names. Says which characters that was. Then makes again each root player's face whose
    /// character's remaps changed the palette it shows in, which the sprite cache was told of
    /// before ([`FightSpriteCache::follow_face_remaps`]).
    pub(crate) fn follow_arrivals(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        textures: &FightSpriteCache,
        fight: &FightResources,
    ) -> anyhow::Result<[bool; MOST_CHARACTERS]> {
        let mut arrived = [false; MOST_CHARACTERS];
        for (character, applied) in self.applied_revisions.iter_mut().enumerate() {
            let revision = textures.revision(character);
            if *applied == revision {
                continue;
            }
            *applied = revision;
            arrived[character] = true;
            self.portraits.make_again(
                renderer,
                layers,
                textures,
                portrait_characters(fight),
                source.space,
                character,
            )?;
            for root in &mut self.roots {
                root.name.rename(renderer, images, layers, source, fight, character)?;
            }
        }
        self.portraits
            .follow_face_palettes(renderer, layers, textures, portrait_characters(fight), source.space)?;
        Ok(arrived)
    }

    /// Makes the portraits, once the characters' images are made.
    pub(crate) fn make_portraits_once(
        &mut self,
        renderer: &mut Renderer,
        layers: &mut FightScreenLayers,
        textures: &FightSpriteCache,
        fight: &FightResources,
        space: CoordinateSpace,
    ) -> anyhow::Result<()> {
        self.portraits
            .make_once(renderer, layers, textures, portrait_characters(fight), space)
    }

    /// Changes what differs from the last frame shown. The portraits are drawn from `textures`
    /// of `characters`, the fight's. `bars_shown` is false while `NoBarDisplay` hides the bars.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        definition: &FightScreenDefinition,
        state: &FightState,
        textures: &FightSpriteCache,
        characters: &[Arc<CharacterData>],
        bars_shown: bool,
    ) -> anyhow::Result<()> {
        let hud = &state.fight_screen;
        // Follows Ikemen-GO: `NoBarDisplay` doesn't hide the combos, only the rest, which
        // doesn't change while it is hidden.
        for (side, combo) in self.combos.iter_mut().enumerate() {
            if let Some((layer, view)) = combo {
                view.update(
                    renderer,
                    images,
                    layers.combos_of(*layer),
                    source,
                    &definition.combos[side],
                    &hud.combos[side],
                )?;
            }
        }
        if !bars_shown {
            return Ok(());
        }
        let scale = source.space.scale;
        for (slot, view) in self.roots.iter_mut().enumerate() {
            let parts = definition.layout(view.layout);
            let player = &state.players.roots()[slot];
            let life = &parts.life_bars[view.player];
            let life_state = &hud.life_bars[slot];
            show_backgrounds(
                &mut view.life_backgrounds,
                renderer,
                images,
                source,
                &life.bar.backgrounds,
                life_state.background_animations(),
            )?;
            view.life.mid.update(
                renderer,
                images,
                layers,
                source,
                &life.bar.mid,
                life_state.mid_animation(),
                life.mid_span(player, life_state, scale),
            )?;
            view.life.front.update(
                renderer,
                images,
                layers,
                source,
                &life.bar.front,
                life_state.front_animation(),
                life.front_span(player, life_state, scale),
            )?;
            show_backgrounds(
                &mut view.face_backgrounds,
                renderer,
                images,
                source,
                &parts.faces[view.player].backgrounds,
                &hud.faces[slot].backgrounds,
            )?;
            show_frame(
                &mut view.name.background,
                renderer,
                images,
                source,
                &parts.names[view.player].background,
                &hud.names[slot].background,
            )?;
            view.name.write_waiting(renderer, images, layers, source.fonts)?;
            view.name
                .show_member(renderer, state.score.teams[player.side].fighting_member())?;
        }
        for side in 0..SIDE_COUNT {
            // A side's power is its leader's, which the whole side shares.
            let player = &state.players[state.players.leader_of(side)];
            let power = &definition.power_bars[side];
            let power_state = &hud.power_bars[side];
            show_backgrounds(
                &mut self.power_backgrounds[side],
                renderer,
                images,
                source,
                &power.bar.backgrounds,
                power_state.background_animations(),
            )?;
            // The mid, from the front's end to the power it falls behind, then the front over it.
            // Follows Ikemen-GO.
            self.power_bars[side].mid.update(
                renderer,
                images,
                layers,
                source,
                &power.bar.mid,
                power_state.mid_animation(),
                power.mid_span(player, power_state, scale),
            )?;
            self.power_bars[side].front.update(
                renderer,
                images,
                layers,
                source,
                &power.bar.front,
                power_state.front_animation(),
                power.front_span(player, power_state, scale),
            )?;
            let picture = &mut self.power_counter_pictures[side];
            picture.set_visible(renderer, true)?;
            show_frame(
                picture,
                renderer,
                images,
                source,
                &power.counter,
                power_state.counter_animation(),
            )?;
            let level = PowerBar::level(power_state);
            let waiting = self.power_counters[side]
                .as_ref()
                .is_some_and(|power_counter| power_counter.counter.line.waiting());
            if self.applied_levels[side] != Some(level) || waiting {
                self.applied_levels[side] = Some(level);
                if let Some(power_counter) = &mut self.power_counters[side] {
                    power_counter.write(renderer, images, layers, source.fonts, level)?;
                }
            }
        }
        for view in &mut self.teammates {
            let row = &definition.teammates[view.side];
            let row_state = &hud.teammates[view.side];
            for backgrounds in &mut view.backgrounds {
                show_backgrounds(
                    backgrounds,
                    renderer,
                    images,
                    source,
                    &row.backgrounds,
                    &row_state.backgrounds,
                )?;
            }
            // Each place's mark shows while the member there is knocked out.
            let mut placed = 0;
            for (mark, place) in view
                .knocked_out
                .iter_mut()
                .zip(row.places(&state.score.teams[view.side]))
            {
                placed += 1;
                mark.set_visible(renderer, place.knocked_out)?;
                if place.knocked_out {
                    show_frame(mark, renderer, images, source, &row.knocked_out, &row_state.knocked_out)?;
                }
            }
            for mark in view.knocked_out.iter_mut().skip(placed) {
                mark.set_visible(renderer, false)?;
            }
        }
        self.portraits
            .update(renderer, definition, &state.score, &hud.faces, textures, characters)?;
        let time = &definition.time;
        self.time.background.set_visible(renderer, true)?;
        show_frame(
            &mut self.time.background,
            renderer,
            images,
            source,
            &time.background,
            &hud.time.background,
        )?;
        self.time.counter_picture.set_visible(renderer, true)?;
        show_frame(
            &mut self.time.counter_picture,
            renderer,
            images,
            source,
            &time.counter,
            &hud.time.counter,
        )?;
        let count = time.count(state.round.time_left);
        let waiting = self.time.counter.as_ref().is_some_and(|counter| counter.line.waiting());
        if self.time.applied_count != Some(count) || waiting {
            self.time.applied_count = Some(count);
            if let Some(counter) = &mut self.time.counter {
                let mut room = [0; NUMBER_TEXT_ROOM];
                let text = count.map_or(NO_LIMIT_TEXT, |count| number_text(count, &mut room));
                counter
                    .line
                    .set_text(renderer, images, layers.get(counter.layer), source.fonts, text)?;
            }
        }
        for (side, view) in self.win_icons.iter_mut().enumerate() {
            view.update(
                renderer,
                images,
                layers,
                source,
                definition,
                state,
                side,
                &hud.win_icons[side],
            )?;
        }
        Ok(())
    }
}

/// Shows each background's frame: a bar's three, or the four of a face or a row of teammates.
fn show_backgrounds<const COUNT: usize>(
    views: &mut [ElementView; COUNT],
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    source: ElementSource,
    elements: &[ElementDefinition; COUNT],
    animations: &[ElementState; COUNT],
) -> anyhow::Result<()> {
    for ((view, element), animation) in views.iter_mut().zip(elements).zip(animations) {
        view.set_visible(renderer, true)?;
        show_frame(view, renderer, images, source, element, animation)?;
    }
    Ok(())
}

/// One place a win can show: what goes behind it, each icon, and the mark of a perfect round.
struct WinSlotView {
    background: ElementView,
    icons: [ElementView; WinIcon::ALL.len()],
    perfect: ElementView,
}

/// One side's win icons.
///
/// Follows Ikemen-GO: a place shows `bg0` for each round the side needs to win, as far as
/// `useiconupto` goes; every `bg0` is drawn before any icon. Each round won shows its icon in
/// its place, with the perfect mark over it. Past `useiconupto` wins, the icons give way to the
/// count, written where the first place is.
struct SideWinIconsView {
    /// By place.
    slots: Vec<WinSlotView>,
    counter: Option<CounterView>,
    /// What the counter writes its count into.
    counter_text: CountText,
    /// What it wrote last, kept so writing it again allocates nothing.
    counter_written: String,
    /// The counter when it is a sprite or an animation, which shows in place of the count.
    counter_picture: ElementView,
    /// What was last shown.
    applied: Option<WinIconsShown>,
    /// How the round of each place was won, as last shown: one for each place, so that what is
    /// compared and kept each tick has its room from the start.
    applied_won: Vec<Option<WonRound>>,
}

/// What a side's win icons show.
#[derive(Clone, Copy, PartialEq)]
struct WinIconsShown {
    places: WinIconPlaces,
    /// The wins the count writes.
    written_wins: i32,
}

impl SideWinIconsView {
    /// Makes a place for each the side can show: one for each win it needs, as far as
    /// `useiconupto` goes, which has no highest value.
    fn create(
        maker: &mut ElementMaker,
        icons: &FightScreenWinIcons,
        definition: &FightScreenDefinition,
        wins_needed: i32,
    ) -> anyhow::Result<Self> {
        let most_places = WinIconPlaces::most(wins_needed, definition.win_icons_shown);
        let place_count = usize::try_from(most_places).unwrap_or(0);
        let mut backgrounds = Vec::with_capacity(place_count);
        for place in 0..place_count {
            backgrounds.push(maker.element(&icons.background, icons.icon_anchor(place))?);
        }
        let mut slots = Vec::with_capacity(place_count);
        for (place, background) in backgrounds.into_iter().enumerate() {
            let anchor = icons.icon_anchor(place);
            let mut kinds = Vec::with_capacity(WinIcon::ALL.len());
            for icon in WinIcon::ALL {
                kinds.push(maker.element(icons.icon(icon), anchor)?);
            }
            let Ok(icons_of_place) = kinds.try_into() else {
                anyhow::bail!("an icon for each way to win");
            };
            slots.push(WinSlotView {
                background,
                icons: icons_of_place,
                perfect: maker.element(&icons.perfect, anchor)?,
            });
        }
        let counter_text = CountText::of(&icons.counter);
        let mut counter_written = String::with_capacity(counter_text.most_bytes());
        // Every digit, so the glyphs it can write are made with the rest.
        counter_text.write_value_into(ALL_COUNTER_TEXT, &mut counter_written);
        let mut counter = maker.counter(&icons.counter, icons.anchor(), &counter_written)?;
        if let Some(counter) = &mut counter {
            counter.line.set_visible(maker.renderer, false)?;
        }
        counter_written.clear();
        Ok(Self {
            slots,
            counter,
            counter_text,
            counter_written,
            counter_picture: maker.counter_picture(&icons.counter, icons.anchor())?,
            applied: None,
            applied_won: vec![None; place_count],
        })
    }

    #[allow(clippy::too_many_arguments)]
    /// Shows `side`'s wins.
    fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layers: &mut FightScreenLayers,
        source: ElementSource,
        definition: &FightScreenDefinition,
        fight: &FightState,
        side: usize,
        animations: &WinIconsState,
    ) -> anyhow::Result<()> {
        let icons = &definition.win_icons[side];
        let shown = WinIconsShown {
            places: WinIconPlaces::of(&fight.score, side, definition.win_icons_shown),
            written_wins: animations.written_wins,
        };
        let won_changed = self
            .applied_won
            .iter()
            .enumerate()
            .any(|(place, applied)| fight.win_shown(side, place) != *applied);
        let waiting = self.counter.as_ref().is_some_and(|counter| counter.line.waiting());
        if self.applied != Some(shown) || won_changed || waiting {
            self.applied = Some(shown);
            for (place, applied) in self.applied_won.iter_mut().enumerate() {
                *applied = fight.win_shown(side, place);
            }
            let places = usize::try_from(shown.places.places).unwrap_or(0);
            for (place, slot) in self.slots.iter_mut().enumerate() {
                slot.background.set_visible(renderer, place < places)?;
                let won = self.applied_won[place].filter(|_| !shown.places.counted);
                for (icon, view) in WinIcon::ALL.iter().zip(&mut slot.icons) {
                    view.set_visible(renderer, won.is_some_and(|won| won.icon == *icon))?;
                }
                slot.perfect.set_visible(renderer, won.is_some_and(|won| won.perfect))?;
            }
            self.counter_picture.set_visible(renderer, shown.places.counted)?;
            if let Some(counter) = &mut self.counter {
                if shown.places.counted {
                    self.counter_text
                        .write_into(shown.written_wins, &mut self.counter_written);
                    counter.line.set_text(
                        renderer,
                        images,
                        layers.get(counter.layer),
                        source.fonts,
                        &self.counter_written,
                    )?;
                }
                counter.line.set_visible(renderer, shown.places.counted)?;
            }
        }
        // Each tick, as the animations play on: a picture only changes when its frame does.
        for slot in &mut self.slots {
            show_frame(
                &mut slot.background,
                renderer,
                images,
                source,
                &icons.background,
                &animations.background,
            )?;
            for ((icon, view), animation) in WinIcon::ALL.iter().zip(&mut slot.icons).zip(&animations.icons) {
                show_frame(view, renderer, images, source, icons.icon(*icon), animation)?;
            }
            show_frame(
                &mut slot.perfect,
                renderer,
                images,
                source,
                &icons.perfect,
                &animations.perfect,
            )?;
        }
        show_frame(
            &mut self.counter_picture,
            renderer,
            images,
            source,
            &icons.counter,
            &animations.counter,
        )
    }
}

#[cfg(test)]
#[path = "combo_tests.rs"]
mod combo_tests;

#[cfg(test)]
#[path = "combo_allocation_tests.rs"]
pub(crate) mod combo_allocation_tests;

#[cfg(test)]
#[path = "combo_window_tests.rs"]
mod combo_window_tests;

#[cfg(test)]
#[path = "combo_picture_tests.rs"]
mod combo_picture_tests;

#[cfg(test)]
#[path = "combo_true_color_tests.rs"]
mod combo_true_color_tests;

#[cfg(test)]
#[path = "combo_measuring_tests.rs"]
mod combo_measuring_tests;

#[cfg(test)]
#[path = "hud_counter_tests.rs"]
mod hud_counter_tests;

#[cfg(test)]
#[path = "text_facing_tests.rs"]
mod text_facing_tests;

#[cfg(test)]
#[path = "bar_text_tests.rs"]
mod bar_text_tests;

#[cfg(test)]
#[path = "text_turn_tests.rs"]
mod text_turn_tests;
