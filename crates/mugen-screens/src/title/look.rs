//! What the title screen's menu, information box and line along the bottom show, for
//! presentation to compare from one frame to the next.

use mugen_geometry::Vec2;
use mugen_sprites::Color;

use crate::{ScreenFade, TitleScreenDefinition, TitleScreenState};

/// How far above the screen's bottom edge the line along the bottom is written, in the motif's
/// pixels. Follows Ikemen-GO, which writes its footer texts two of the motif's pixels above its
/// bottom.
const FOOTER_ABOVE_BOTTOM: i32 = 2;
/// What the menu's items show: which one is selected, how far the menu is scrolled, and whether
/// they hide. The items' fonts and window come from the definition.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuLook {
    pub selected: usize,
    /// In motif pixels.
    pub scroll: i32,
    /// Whether every item is hidden: while the information box shows
    /// ([`TitleScreenState::shows_information_box`]).
    pub hidden: bool,
}

/// What the line along the screen's bottom shows: the row it is written on, in the motif's
/// pixels, where a text's bottom is written, and its hint about the information box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FooterLook {
    /// The line's own row, which the version and the hint are written on, and its band is drawn
    /// around.
    pub row: i32,
    pub hint: FooterHint,
}

/// What the middle of the line along the bottom says about the information box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FooterHint {
    /// How to open it, while it doesn't show.
    Open,
    /// Nothing, while it shows: the box itself says how to close it, in the hint's words for
    /// that, so only one hint shows at a time. Our own rule; Ikemen-GO draws no footer at all
    /// while its box shows.
    Hidden,
}

/// What the box cursor shows: where the selected item is anchored, in motif
/// pixels, and the colour the cursor adds this frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BoxCursorLook {
    pub anchor: Vec2,
    pub color: Color,
}

impl TitleScreenState {
    pub fn menu_look(&self) -> MenuLook {
        MenuLook {
            selected: self.selected,
            scroll: self.scroll,
            hidden: self.shows_information_box(),
        }
    }

    /// Where the line along the bottom is written, on a motif `motif_height` pixels tall. Laid
    /// out in the motif's pixels, it scales with the screen. Follows Ikemen-GO.
    ///
    /// The line's row is [`FOOTER_ABOVE_BOTTOM`] above the motif's bottom. Its hint says how to
    /// open the information box while it doesn't show, and hides while it does ([`FooterHint`]),
    /// on the same row either way.
    pub fn footer_look(&self, motif_height: u32) -> FooterLook {
        let bottom = i32::try_from(motif_height).unwrap_or(i32::MAX);
        let row = bottom.saturating_sub(FOOTER_ABOVE_BOTTOM);
        let hint = if self.shows_information_box() {
            FooterHint::Hidden
        } else {
            FooterHint::Open
        };
        FooterLook { row, hint }
    }

    /// `None` while the cursor is hidden: during fades, while the information box shows as the
    /// items are ([`TitleScreenState::shows_information_box`]), or without a box cursor or a shown
    /// item.
    /// It is anchored where its row is (see [`TitleScreenState::tick`]), with this frame's glow.
    pub fn box_cursor_look(&self, definition: &TitleScreenDefinition) -> Option<BoxCursorLook> {
        if !self.shows_box_cursor(definition) || self.shows_information_box() || definition.menu.items.is_empty() {
            return None;
        }
        Some(BoxCursorLook {
            anchor: self.box_cursor_anchor(definition),
            color: self.box_cursor_color(),
        })
    }

    /// The fade this tick's frame shows. The title always fades through
    /// black.
    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.fade_level(),
            color: Color::BLACK,
        }
    }
}
