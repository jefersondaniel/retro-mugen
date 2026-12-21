//! [`PadsGoingBack`]: whose pad's East goes back from a screen.

use mugen_input::TickInput;

/// Whose pad's East goes back from a screen. Esc and the host's back button always do.
///
/// A pad's East is the back button of menus, and also a fighter's button, which two people on
/// one side press all through a fight. On the screens of a run they play together, the East of
/// the partner, who doesn't lead the run, mustn't take both back and drop it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PadsGoingBack {
    /// Any pad's, a pad no player holds included.
    Any,
    /// Only the pad of `player`: the one who leads a mode two people play on one side.
    OnlyOf { player: usize },
}

impl PadsGoingBack {
    /// Whether `input` goes back on this tick. It is the menus' input with the host's back
    /// button alone in its `exit` ([`TickInput::with_exit_of`]), so that a pad's East is read
    /// here, by whose pad it is.
    pub fn goes_back(self, input: &TickInput) -> bool {
        let pad_goes_back = match self {
            Self::Any => input.menu_back.pressed,
            Self::OnlyOf { player } => input.pad_back[player].pressed,
        };
        input.exit.pressed || pad_goes_back
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, FrameInput};

    use super::*;

    /// East pressed on `player`'s own pad, or, without one, on a pad no player holds.
    fn pad_east(player: Option<usize>) -> TickInput {
        let mut pad_back_held = [false; 2];
        if let Some(player) = player {
            pad_back_held[player] = true;
        }
        TickInput::default().next_frame(FrameInput {
            menu_back_held: true,
            pad_back_held,
            ..FrameInput::NONE
        })
    }

    #[test]
    fn any_pad_goes_back_or_one_players_alone_and_esc_always() {
        let esc = TickInput::default().next([ButtonSet::EMPTY; 2], true);
        let first_alone = PadsGoingBack::OnlyOf { player: 0 };
        for pad in [Some(0), Some(1), None] {
            assert!(PadsGoingBack::Any.goes_back(&pad_east(pad)), "{pad:?}");
            assert_eq!(first_alone.goes_back(&pad_east(pad)), pad == Some(0), "{pad:?}");
        }
        assert!(PadsGoingBack::Any.goes_back(&esc) && first_alone.goes_back(&esc));
        assert!(!PadsGoingBack::Any.goes_back(&TickInput::default()));
        // Held on, it isn't pressed again.
        let held = pad_east(Some(0)).next_frame(FrameInput {
            menu_back_held: true,
            pad_back_held: [true, false],
            ..FrameInput::NONE
        });
        assert!(!PadsGoingBack::Any.goes_back(&held) && !first_alone.goes_back(&held));
    }
}
