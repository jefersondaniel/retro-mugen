//! What the host samples once per display frame and hands to the game.

use crate::{ButtonSet, FunctionKeySet, HeldDifference, InputSource};

/// The buttons held during one display frame. The game turns it into
/// [`TickInput`](crate::TickInput)s, one per tick it runs. A button tapped
/// and released within the frame counts as held, so short taps are kept.
///
/// A frame has three readings, as a pad's buttons mean something else in menus than in a
/// fight, the way consoles have it: [`FrameInput::held`] is what a fight reads,
/// [`FrameInput::for_menus`] what menus read, and [`FrameInput::for_picking`] what the select
/// screen picks characters with. The host says how the last two differ from the first. Keys
/// read the same in all three, so an input that only sets [`FrameInput::held`] is read alike
/// everywhere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FrameInput {
    /// What each player holds in a fight: player 1, then player 2.
    pub held: [ButtonSet; 2],
    /// How what each player holds in menus differs from [`FrameInput::held`]: a pad confirms
    /// only with South, and moves with its directions.
    pub menu_difference: [HeldDifference; 2],
    /// How what each player picks characters with on the select screen differs from
    /// [`FrameInput::held`]: a pad's East goes back instead.
    pub picking_difference: [HeldDifference; 2],
    /// The host's back button, which leaves the current screen: Esc, or what
    /// the host has instead, such as Android Back.
    pub exit_held: bool,
    /// Any pad's East, which menus read as the back button too, except the title.
    pub menu_back_held: bool,
    /// Whether the East of each player's own pad is held: player 1's, then player 2's. Any
    /// pad's East sets [`FrameInput::menu_back_held`]; this says whose it was, for where two
    /// people play with a pad each and only one of them goes back. A pad no player holds is
    /// nobody's.
    pub pad_back_held: [bool; 2],
    /// The button that pauses a fight: the keyboard's Pause, or what the host
    /// has for it, such as a remote's Menu or a pad's Start.
    pub pause_held: bool,
    /// Whether the Start of each player's own pad is held: player 1's, then player 2's. Any
    /// pad's Start sets [`FrameInput::pause_held`], as the keyboard's Pause does; this says
    /// whose it was, as whoever pauses a fight with their pad is the one who leaves it with
    /// it. A pad no player holds is nobody's.
    pub pad_pause_held: [bool; 2],
    /// The keyboard's Scroll Lock, which steps a paused screen on by one tick.
    /// Hosts without a keyboard have no step.
    pub step_held: bool,
    /// What minimizes training's menu and brings it back: the keyboard's M, as the 1.1 readme
    /// says. Our own rule for pads, which the readme doesn't tell of: any pad's Select.
    pub minimize_held: bool,
    /// Ctrl and D held together, which shows the debug display and moves it from one player to
    /// the next, when `mugen.cfg` allows it.
    pub debug_held: bool,
    /// The keyboard's F1 to F4, which the options screens read whatever the controls say, as
    /// they read Esc.
    pub function_keys_held: FunctionKeySet,
    /// What each player holds on their pad's default layout and the stock keys, whether or not
    /// the controls are switched on or bound so, read as menus read them. Only the title and
    /// the options screen read it, beside what menus hold, so a player who switched every
    /// control off can still reach the options and switch them on again. Fights, select and
    /// anything a replay keeps never do.
    pub menu_fallback_held: [ButtonSet; 2],
    /// The first key, pad button or stick direction pressed this frame, for a screen that
    /// asks the player to press what a button should be bound to.
    pub first_pressed: Option<InputSource>,
}

impl FrameInput {
    /// Nothing held and nothing pressed.
    pub const NONE: FrameInput = FrameInput {
        held: [ButtonSet::EMPTY; 2],
        menu_difference: [HeldDifference::NONE; 2],
        picking_difference: [HeldDifference::NONE; 2],
        exit_held: false,
        menu_back_held: false,
        pad_back_held: [false; 2],
        pause_held: false,
        pad_pause_held: [false; 2],
        step_held: false,
        minimize_held: false,
        debug_held: false,
        function_keys_held: FunctionKeySet::EMPTY,
        menu_fallback_held: [ButtonSet::EMPTY; 2],
        first_pressed: None,
    };

    /// What either input holds, in each reading. The first pressed is this input's, else
    /// `later`'s.
    pub fn union(self, later: FrameInput) -> FrameInput {
        let held: [ButtonSet; 2] = std::array::from_fn(|player| self.held[player].union(later.held[player]));
        let menu_held: [ButtonSet; 2] =
            std::array::from_fn(|player| self.menu_held(player).union(later.menu_held(player)));
        let picking_held: [ButtonSet; 2] =
            std::array::from_fn(|player| self.picking_held(player).union(later.picking_held(player)));
        FrameInput {
            held,
            menu_difference: std::array::from_fn(|player| HeldDifference::between(held[player], menu_held[player])),
            picking_difference: std::array::from_fn(|player| {
                HeldDifference::between(held[player], picking_held[player])
            }),
            exit_held: self.exit_held || later.exit_held,
            menu_back_held: self.menu_back_held || later.menu_back_held,
            pad_back_held: std::array::from_fn(|player| self.pad_back_held[player] || later.pad_back_held[player]),
            pause_held: self.pause_held || later.pause_held,
            pad_pause_held: std::array::from_fn(|player| self.pad_pause_held[player] || later.pad_pause_held[player]),
            step_held: self.step_held || later.step_held,
            minimize_held: self.minimize_held || later.minimize_held,
            debug_held: self.debug_held || later.debug_held,
            function_keys_held: self.function_keys_held.union(later.function_keys_held),
            menu_fallback_held: std::array::from_fn(|player| {
                self.menu_fallback_held[player].union(later.menu_fallback_held[player])
            }),
            first_pressed: self.first_pressed.or(later.first_pressed),
        }
    }

    /// What `player` holds in menus.
    pub fn menu_held(&self, player: usize) -> ButtonSet {
        self.menu_difference[player].applied_to(self.held[player])
    }

    /// What `player` picks characters with on the select screen.
    pub fn picking_held(&self, player: usize) -> ButtonSet {
        self.picking_difference[player].applied_to(self.held[player])
    }

    /// This input as menus read it: each player holds what menus hold, and a pad's East is the
    /// back button. The title reads its back button from [`FrameInput::exit_held`] alone.
    pub fn for_menus(self) -> FrameInput {
        self.read_as(std::array::from_fn(|player| self.menu_held(player)))
    }

    /// This input as the select screen picks characters with it: each player holds what they
    /// pick with, and a pad's East is the back button.
    pub fn for_picking(self) -> FrameInput {
        self.read_as(std::array::from_fn(|player| self.picking_held(player)))
    }

    /// This input with each player holding their
    /// [`menu fallback`](FrameInput::menu_fallback_held) too, for the title and the options
    /// screen, after [`FrameInput::for_menus`].
    pub fn with_menu_fallback(self) -> FrameInput {
        FrameInput {
            held: std::array::from_fn(|player| self.held[player].union(self.menu_fallback_held[player])),
            ..self
        }
    }

    /// This input outside a fight, holding `held`, with a pad's East as the back button.
    fn read_as(self, held: [ButtonSet; 2]) -> FrameInput {
        FrameInput {
            held,
            menu_difference: [HeldDifference::NONE; 2],
            picking_difference: [HeldDifference::NONE; 2],
            exit_held: self.exit_held || self.menu_back_held,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KeyCode, PadInput, PlayerButton};

    #[test]
    fn the_earlier_first_press_is_kept() {
        let key = FrameInput {
            first_pressed: Some(InputSource::Key(KeyCode::KeyL)),
            ..FrameInput::NONE
        };
        let pad = FrameInput {
            first_pressed: Some(InputSource::Pad(PadInput::South)),
            ..FrameInput::NONE
        };
        assert_eq!(key.union(pad).first_pressed, key.first_pressed);
        assert_eq!(FrameInput::NONE.union(pad).first_pressed, pad.first_pressed);
    }

    #[test]
    fn menus_read_the_fallback_beside_what_is_held() {
        let input = FrameInput {
            held: [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY],
            menu_fallback_held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Start)],
            ..FrameInput::NONE
        };
        let menu = input.for_menus().with_menu_fallback();
        assert_eq!(menu.held[0], ButtonSet::EMPTY.with(PlayerButton::A));
        assert_eq!(menu.held[1], ButtonSet::EMPTY.with(PlayerButton::Start));
        assert!(input.held[1].is_empty(), "what is held stays without it");
    }

    fn buttons(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button))
    }

    /// What a host reads of a pad on the default layout holding South, East and West: a fight
    /// holds A, B and X; menus only A, and go back; picks A and X, and go back.
    fn pad_south_east_and_west() -> FrameInput {
        let held = buttons(&[PlayerButton::A, PlayerButton::B, PlayerButton::X]);
        FrameInput {
            held: [held, ButtonSet::EMPTY],
            menu_difference: [
                HeldDifference::between(held, buttons(&[PlayerButton::A])),
                HeldDifference::NONE,
            ],
            picking_difference: [
                HeldDifference::between(held, buttons(&[PlayerButton::A, PlayerButton::X])),
                HeldDifference::NONE,
            ],
            menu_back_held: true,
            ..FrameInput::NONE
        }
    }

    #[test]
    fn menus_and_picks_read_a_pad_their_own_way() {
        let input = pad_south_east_and_west();
        let menu = input.for_menus();
        assert_eq!(menu.held, [buttons(&[PlayerButton::A]), ButtonSet::EMPTY]);
        assert!(menu.exit_held);
        let picking = input.for_picking();
        assert_eq!(picking.held[0], buttons(&[PlayerButton::A, PlayerButton::X]));
        assert!(picking.exit_held);
        assert!(!input.exit_held, "a fight's back button is the host's alone");
        assert_eq!(menu.for_menus(), menu, "read once");
    }

    #[test]
    fn keys_read_the_same_everywhere() {
        let keys = FrameInput {
            held: [buttons(&[PlayerButton::B]), buttons(&[PlayerButton::Up])],
            exit_held: true,
            ..FrameInput::NONE
        };
        assert_eq!(keys.for_menus(), keys);
        assert_eq!(keys.for_picking(), keys);
    }

    /// Frames that run no tick are joined: what a key held on one stays held in menus, though a
    /// pad held the same button on the other only in a fight.
    #[test]
    fn joined_frames_keep_every_reading() {
        let key_b = FrameInput {
            held: [buttons(&[PlayerButton::B]), ButtonSet::EMPTY],
            ..FrameInput::NONE
        };
        let joined = pad_south_east_and_west().union(key_b);
        assert_eq!(
            joined.held[0],
            buttons(&[PlayerButton::A, PlayerButton::B, PlayerButton::X])
        );
        assert_eq!(joined.menu_held(0), buttons(&[PlayerButton::A, PlayerButton::B]));
        assert_eq!(
            joined.picking_held(0),
            buttons(&[PlayerButton::A, PlayerButton::B, PlayerButton::X])
        );
        assert!(joined.menu_back_held);
        // Whose pad paused and went back is kept for each player.
        let second_pauses = FrameInput {
            pause_held: true,
            pad_pause_held: [false, true],
            ..FrameInput::NONE
        };
        let first_goes_back = FrameInput {
            menu_back_held: true,
            pad_back_held: [true, false],
            ..FrameInput::NONE
        };
        let joined_pads = second_pauses.union(first_goes_back);
        assert_eq!(joined_pads.pad_pause_held, [false, true]);
        assert_eq!(joined_pads.pad_back_held, [true, false]);
        assert_eq!(joined_pads.for_menus().pad_back_held, [true, false], "menus keep whose");
        let alone = pad_south_east_and_west().union(FrameInput::NONE);
        assert_eq!(alone.menu_held(0), buttons(&[PlayerButton::A]));
    }
}
