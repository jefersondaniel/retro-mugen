//! [`TitleScreenState`]: the running title screen, and the logic that moves
//! it from tick to tick.

use mugen_animations::AnimationFile;
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_geometry::Vec2;
use mugen_input::{FunctionKey, TickInput};
use mugen_sounds::SoundId;
use mugen_sprites::Color;

use crate::choose_buttons::choosing_player;
use crate::title::held_directions::{HeldDirections, MenuStep};
use crate::{BoxCursor, Fade, MainMenuOption, MenuChoice, MenuWindow, TitleScreenDefinition};

/// How much of what is left between the shown scroll and its target each tick takes away;
/// under a pixel left, the scroll is on its target. Follows Ikemen-GO's default menu tween.
const SCROLL_TWEEN_FACTOR: f32 = 0.5;
/// How much of what is left between the box cursor and its row each tick takes away; under a
/// pixel left, it is on its row. Follows Ikemen-GO's default `menu.boxcursor.tween.factor`.
const BOX_CURSOR_TWEEN_FACTOR: f32 = 0.5;
/// The player Esc's Exit is reported for: Esc is nobody's, and the game quits on it.
const ESC_PLAYER: usize = 0;

/// Something the title screen asks the host to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitleScreenEvent {
    PlaySound(SoundId),
    /// An item was chosen, and the fade-out starts: what the item leads to can
    /// start loading now.
    Chosen(MainMenuOption),
    /// The fade-out after a choice has ended: leave the screen.
    /// [`MainMenuOption::Exit`] quits the game.
    Finished {
        item: MainMenuOption,
        player: usize,
    },
}

/// Everything about the title screen that changes over time.
#[derive(Clone, PartialEq, Debug)]
pub struct TitleScreenState {
    /// Ticks since the screen started.
    pub tick: u32,
    /// The index of the selected item among the shown items.
    pub selected: usize,
    /// How far the menu is scrolled, in motif pixels.
    pub scroll: i32,
    scroll_target: i32,
    pub fade: Fade,
    /// The fade the frame of the last tick is drawn with: as it was before that tick moved it on.
    pub(crate) shown_fade: Fade,
    pub background: BackgroundState,
    /// The item chosen and the player who chose it.
    chosen: Option<MenuChoice>,
    /// Whether the box F1 opens shows over the title.
    information_box_shown: bool,
    /// How long the menu's directions have been held, for their repeats.
    held_directions: HeldDirections,
    /// Where the box cursor's top row is, in motif pixels: it glides to the selected item's row
    /// on its own.
    box_cursor_y: f32,
}

impl TitleScreenState {
    /// Whether an item has been chosen, and the screen is fading out to it.
    pub fn is_leaving(&self) -> bool {
        self.chosen.is_some()
    }

    /// The screen as it starts, with `initial` selected (or the next shown
    /// item when it is hidden).
    pub fn new(definition: &TitleScreenDefinition, background: &BackgroundDefinition, initial: MainMenuOption) -> Self {
        let items = &definition.menu.items;
        let initial_order = MainMenuOption::ALL
            .iter()
            .position(|&kind| kind == initial)
            .unwrap_or(0);
        let selected = items
            .iter()
            .position(|item| {
                MainMenuOption::ALL
                    .iter()
                    .position(|&kind| kind == item.kind)
                    .unwrap_or(0)
                    >= initial_order
            })
            .unwrap_or(0);
        Self {
            tick: 0,
            selected,
            scroll: 0,
            scroll_target: 0,
            fade: Fade::fade_in(definition.fade_in_time),
            shown_fade: Fade::fade_in(definition.fade_in_time),
            background: BackgroundState::new(background),
            chosen: None,
            information_box_shown: false,
            held_directions: HeldDirections::default(),
            box_cursor_y: definition.menu.position.y,
        }
    }

    /// Runs one tick.
    ///
    /// While the title fades in, or out once an item is chosen, the menu takes nothing: Esc or a
    /// pad's East only ends the fade, which brings what was chosen at once, and nothing moves,
    /// chooses or opens the information box. While the box shows, the menu stands still and the
    /// next key or button closes the box. Otherwise Esc leaves the game, F1 or the host's pause key
    /// opens the box, and the menu follows the rest. Then the background moves on, the fade the
    /// frame shows is kept and moves on, and the scroll and the box cursor glide.
    ///
    /// Follows Ikemen-GO, whose menu ignores its inputs while a fade runs but for Esc and its
    /// cancel key, which end the fade; a pad's East is the project's cancel button.
    pub fn tick(
        &mut self,
        definition: &TitleScreenDefinition,
        background: &BackgroundDefinition,
        animations: &AnimationFile,
        input: &TickInput,
    ) -> Vec<TitleScreenEvent> {
        let mut events = Vec::new();
        if let Some(choice) = self.chosen {
            self.fade.end_on_back(input);
            if self.fade.is_finished() {
                events.push(TitleScreenEvent::Finished {
                    item: choice.item,
                    player: choice.player,
                });
                return events;
            }
        } else if self.fade.is_fading() {
            self.fade.end_on_back(input);
        } else if self.information_box_shown {
            self.update_information_box(definition, input, &mut events);
        } else if input.exit.pressed {
            self.choose_exit(&mut events);
            return events;
        } else if input.function_key(FunctionKey::F1).pressed || input.pause.pressed {
            self.information_box_shown = true;
            self.held_directions = HeldDirections::default();
        } else {
            self.update_menu(definition, input, &mut events);
        }
        self.background.step(background, animations);
        self.step_fade();
        self.update_scroll(definition);
        self.update_box_cursor(definition);
        self.tick = self.tick.saturating_add(1);
        events
    }

    /// Esc: the game quits at once, without a sound or a fade. Follows Ikemen-GO, whose title
    /// leaves its menu, and the game, as Esc is pressed.
    fn choose_exit(&mut self, events: &mut Vec<TitleScreenEvent>) {
        let choice = MenuChoice {
            item: MainMenuOption::Exit,
            player: ESC_PLAYER,
        };
        self.chosen = Some(choice);
        self.fade = Fade::fade_out(0);
        events.push(TitleScreenEvent::Finished {
            item: choice.item,
            player: choice.player,
        });
    }

    /// With the information box shown: any key or button of either player closes it. Esc and a
    /// pad's East play `cancel.snd`, anything else `cursor.move.snd`. Follows Ikemen-GO, whose
    /// box closes on any key with its own sounds, by default the stock title's two.
    fn update_information_box(
        &mut self,
        definition: &TitleScreenDefinition,
        input: &TickInput,
        events: &mut Vec<TitleScreenEvent>,
    ) {
        if !input.any_key_pressed() {
            return;
        }
        let cancelled = input.exit.pressed || input.menu_back.pressed;
        let sound = if cancelled {
            definition.cancel_sound
        } else {
            definition.cursor_move_sound
        };
        events.extend(sound.map(TitleScreenEvent::PlaySound));
        self.information_box_shown = false;
    }

    /// Up or Left from either player moves the selection to the item before, Down or Right to
    /// the next, round from one end to the other, with `cursor.move.snd`; a direction held down
    /// repeats ([`HeldDirections`]). Then a choose button or Start from either player chooses the
    /// selected item with `cursor.done.snd`, for that player: a move and a choice on one tick
    /// choose the item moved to. A menu with every item hidden does nothing: the game goes
    /// straight to its demo then ([`DemoModeDefinition::starts_from_title`]).
    ///
    /// Follows Ikemen-GO, but for Start, which it doesn't choose with: a pad's Start is the host's
    /// pause key here, and a keyboard's Start chooses, as on the other screens.
    ///
    /// [`DemoModeDefinition::starts_from_title`]: crate::DemoModeDefinition::starts_from_title
    fn update_menu(
        &mut self,
        definition: &TitleScreenDefinition,
        input: &TickInput,
        events: &mut Vec<TitleScreenEvent>,
    ) {
        let items = &definition.menu.items;
        if items.is_empty() {
            return;
        }
        if let Some(step) = self.held_directions.step(input) {
            self.selected = match step {
                MenuStep::Next => (self.selected + 1) % items.len(),
                MenuStep::Previous => (self.selected + items.len() - 1) % items.len(),
            };
            events.extend(definition.cursor_move_sound.map(TitleScreenEvent::PlaySound));
        }
        if let Some(player) = choosing_player(input) {
            let item = items[self.selected].kind;
            events.extend(definition.cursor_done_sound.map(TitleScreenEvent::PlaySound));
            events.push(TitleScreenEvent::Chosen(item));
            self.choose(item, player, definition);
        }
    }

    /// Remembers the chosen item and player, and starts the fade-out.
    fn choose(&mut self, item: MainMenuOption, player: usize, definition: &TitleScreenDefinition) {
        self.chosen = Some(MenuChoice { item, player });
        self.fade = Fade::fade_out(definition.fade_out_time);
    }

    /// Moves the fade on a tick, and keeps the one the frame of this tick is drawn with.
    /// Follows Ikemen-GO: a fade's first frame shows it as it starts.
    fn step_fade(&mut self) {
        self.shown_fade = self.fade;
        self.fade.step();
    }

    /// Keeps the selected item inside the visible rows, then moves the
    /// scroll toward that target.
    /// The target is the scroll that puts the first visible item at the top, set at once; the
    /// shown scroll then takes away a share of what is left each tick, in whole pixels. The
    /// first tick places it on its target. Follows Ikemen-GO.
    fn update_scroll(&mut self, definition: &TitleScreenDefinition) {
        let menu = &definition.menu;
        let count = menu.items.len() as i32;
        let visible = menu.visible_items.max(1);
        let last_first = (count - visible).max(0);
        let mut first = if menu.spacing != 0 {
            self.scroll_target / menu.spacing
        } else {
            0
        };
        let selected = self.selected as i32;
        if selected < first {
            first = selected;
        } else if selected > first + visible - 1 {
            first = selected - visible + 1;
        }
        self.scroll_target = first.clamp(0, last_first) * menu.spacing;
        if self.tick == 0 {
            self.scroll = self.scroll_target;
            return;
        }
        // Truncated toward the target: under a pixel left is none.
        let left = ((self.scroll - self.scroll_target) as f32 * SCROLL_TWEEN_FACTOR) as i32;
        self.scroll = self.scroll_target + left;
    }

    /// Moves the box cursor's row toward the selected item's row in the menu's window, by a share
    /// of what is left; the first tick places it there. Follows Ikemen-GO, whose box cursor glides
    /// to its row on its own, as the items glide with the scroll.
    fn update_box_cursor(&mut self, definition: &TitleScreenDefinition) {
        let target = self.box_cursor_row_position(definition).y;
        if self.tick == 0 {
            self.box_cursor_y = target;
            return;
        }
        let glided = self.box_cursor_y + (target - self.box_cursor_y) * BOX_CURSOR_TWEEN_FACTOR;
        self.box_cursor_y = if (glided - target).abs() < 1.0 { target } else { glided };
    }

    /// Where the selected item's row of the menu's window is anchored, in motif pixels: the menu's
    /// position, moved by the item spacing once for each row above it in the window. Follows
    /// Ikemen-GO, which places its box cursor by that row.
    fn box_cursor_row_position(&self, definition: &TitleScreenDefinition) -> Vec2 {
        let menu = &definition.menu;
        let first_visible = if menu.spacing != 0 {
            self.scroll_target / menu.spacing
        } else {
            0
        };
        let row = (self.selected as i32 - first_visible) as f32;
        menu.position + Vec2::new(menu.spacing_across as f32, menu.spacing as f32) * row
    }

    /// Where the box cursor is anchored this tick, in motif pixels: across, at its row; down,
    /// where its row has glided to. The information box leaves it where it is: it hides then
    /// instead ([`shows_information_box`](Self::shows_information_box)).
    pub(crate) fn box_cursor_anchor(&self, definition: &TitleScreenDefinition) -> Vec2 {
        let row = self.box_cursor_row_position(definition);
        Vec2::new(row.x, self.box_cursor_y)
    }

    /// Where item `index` is anchored this tick, in motif pixels: where the menu places it, up by
    /// the scroll. The information box leaves it where it is: it hides then instead
    /// ([`shows_information_box`](Self::shows_information_box)).
    pub fn item_position(&self, definition: &TitleScreenDefinition, index: usize) -> Vec2 {
        definition.menu.item_position(index) - Vec2::new(0.0, self.scroll as f32)
    }

    /// Whether the information box shows over the title. Meanwhile the menu's items and its box
    /// cursor hide, every one of them alike, and the count toward the demo is held where it is:
    /// the title neither counts toward its demo nor starts the count again. Once the box is closed,
    /// every item and the box cursor show where they were, and the count goes on from where it was.
    ///
    /// Follows Ikemen-GO, whose information box runs a loop of its own that draws the background,
    /// its see-through overlay and its texts, and no menu, and leaves the demo's count as it was.
    pub fn shows_information_box(&self) -> bool {
        self.information_box_shown
    }

    /// Whether the title counts as waiting for anyone, for its demo: not while it fades in or
    /// out, or once an item is chosen, and not while the information box shows
    /// ([`shows_information_box`](Self::shows_information_box)). Follows Ikemen-GO, whose title
    /// counts its wait again from the start after a fade.
    pub fn is_waiting(&self) -> bool {
        !self.information_box_shown && !self.fade.is_fading() && !self.shown_fade.is_fading() && self.chosen.is_none()
    }

    /// The rows the menu may be drawn in, as top and bottom, in motif pixels.
    pub fn menu_window(&self, definition: &TitleScreenDefinition) -> MenuWindow {
        definition.menu.window()
    }

    /// Whether the box cursor shows: it hides during fades.
    pub fn shows_box_cursor(&self, definition: &TitleScreenDefinition) -> bool {
        definition.menu.box_cursor.is_some() && !self.shown_fade.is_fading()
    }

    /// The colour the box cursor adds to the screen this frame (see
    /// [`BoxCursor::glow_color`]): its glow after as many ticks as the screen has run, this
    /// frame's included. Follows Ikemen-GO, whose glow moves on before each frame is drawn.
    pub fn box_cursor_color(&self) -> Color {
        BoxCursor::glow_color(self.tick)
    }

    /// The fade level the frame of this tick is drawn with.
    pub fn fade_level(&self) -> u16 {
        self.shown_fade.level()
    }
}
