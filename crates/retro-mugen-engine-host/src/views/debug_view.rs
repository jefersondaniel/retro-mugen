//! [`DebugView`]: a fight's debug display, which Ctrl+D shows when `mugen.cfg` allows it: the
//! name and `ID` of the player it is on, and what `DisplayToClipboard` and `AppendToClipboard`
//! wrote in that player's clipboard.
//!
//! Here it is the clipboard, in the bundled font.
//!
//! Nothing is made until it first shows, and while it is hidden a frame does nothing for it.

use engine::prelude::*;
use engine::Renderer;
use mugen_fight::CLIPBOARD_LINES;
use mugen_fonts::{FontSelection, TextAlignment, TextWrap, Tint};
use mugen_geometry::CoordinateSpace;
use retro_mugen_game::{CombatScreenState, FightResources};

use crate::images::ScreenImages;
use crate::views::built_in_text::{built_in_font, BUILT_IN_WIDTH};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{screen_left, screen_right};
use crate::views::text::{screen_pixel_shift, text_units_per_output_pixel, LineWrap, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

/// How tall its text is, in pixels of a motif 320 wide. Our own rule: small, a little larger than
/// online play's statistics line.
const TEXT_HEIGHT: u32 = 8;
/// How far its text stays from the screen's left edge, and its last line's baseline above the
/// bottom, in the same pixels. Near the bottom left, as Ikemen-GO's.
const LEFT: f32 = 2.0;
const BOTTOM: f32 = 2.0;
/// Its lines: the player's, then the most the clipboard keeps.
const LINES: usize = 1 + CLIPBOARD_LINES;
const LINE_BREAK: char = '\n';

/// What is made once it first shows.
struct DebugText {
    layer: DrawLayer,
    fonts: MotifFonts,
    line: TextLine,
}

/// The debug display of a fight.
pub(crate) struct DebugView {
    /// The priority its layer takes once made: over the rest of the fight.
    priority: i32,
    text: Option<DebugText>,
    /// What it writes this frame, kept for its room.
    written: String,
    shown: bool,
}

impl DebugView {
    /// A debug display that makes nothing until it shows, its layer to be drawn at `priority`.
    pub(crate) fn new(priority: i32) -> Self {
        Self {
            priority,
            text: None,
            written: String::new(),
            shown: false,
        }
    }

    /// Shows the clipboard of the player the fight's debug display is on, and hides it when it is
    /// on nobody.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        space: CoordinateSpace,
        fight: &FightResources,
        state: &CombatScreenState,
    ) -> anyhow::Result<()> {
        let Some(slot) = state.debug_display else {
            if self.shown {
                self.shown = false;
                if let Some(text) = &mut self.text {
                    text.line.set_visible(renderer, false)?;
                }
            }
            return Ok(());
        };
        self.write(fight, state, slot);
        if self.text.is_none() {
            self.text = Some(self.make(renderer, view_layers, space)?);
        }
        let Some(text) = &mut self.text else {
            return Ok(());
        };
        text.line
            .set_text(renderer, images, &mut text.layer, &text.fonts, &self.written)?;
        text.line.set_visible(renderer, true)?;
        self.shown = true;
        Ok(())
    }

    /// The player's name and `ID`, then each line of its clipboard, a letter that isn't whole
    /// written as `�`.
    fn write(&mut self, fight: &FightResources, state: &CombatScreenState, slot: usize) {
        self.written.clear();
        let fighting = &state.fight;
        if let Some(player) = fighting.players.reached().get(slot).filter(|player| player.in_use) {
            let character = &fight.characters[player.character];
            self.written.push_str(&character.name);
            self.written.push(' ');
            push_number(&mut self.written, player.id());
        }
        for line in fighting.clipboards.of(slot).lines() {
            self.written.push(LINE_BREAK);
            for chunk in line.utf8_chunks() {
                self.written.push_str(chunk.valid());
                if !chunk.invalid().is_empty() {
                    self.written.push(char::REPLACEMENT_CHARACTER);
                }
            }
        }
    }

    fn make(
        &self,
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        space: CoordinateSpace,
    ) -> anyhow::Result<DebugText> {
        let layer = DrawLayer::from_layer(view_layers.create_unfaded_layer_at(renderer, self.priority)?);
        let motif_width = space.local.width.max(1);
        let motif_scale = motif_width as f32 / BUILT_IN_WIDTH as f32;
        let font = built_in_font((TEXT_HEIGHT * motif_width / BUILT_IN_WIDTH).max(1));
        let line_height = font.line_height();
        let mut fonts: MotifFonts = Default::default();
        fonts[0] = Some(font);
        let selection = FontSelection {
            font: 0,
            bank: 0,
            alignment: TextAlignment::Left,
            tint: Tint::NONE,
        };
        // Room for all its lines above the bottom margin, the first one highest.
        let first_baseline = space.local.height as f32 - BOTTOM * motif_scale - (LINES - 1) as f32 * line_height;
        let position = space.to_output(Vec2::new(LEFT * motif_scale, first_baseline));
        let line = TextLine::new(
            selection,
            position,
            Vec2::splat(space.scale),
            screen_pixel_shift(&space),
        )
        .wrapped(Some(LineWrap {
            wrap: TextWrap::Words,
            left: screen_left(&space),
            right: screen_right(&space),
            units_per_output_pixel: text_units_per_output_pixel(&space),
        }));
        Ok(DebugText { layer, fonts, line })
    }
}

/// Writes `number` in decimal, without allocating.
fn push_number(written: &mut String, number: i32) {
    use std::fmt::Write as _;
    let _ = write!(written, "{number}");
}
