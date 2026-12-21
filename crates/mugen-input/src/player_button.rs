//! The buttons of a M.U.G.E.N player and their names in `mugen.cfg`.

/// The buttons of a M.U.G.E.N player.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PlayerButton {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    C,
    X,
    Y,
    Z,
    Start,
}

impl PlayerButton {
    /// How many buttons a player has.
    pub const COUNT: usize = 11;

    pub const ALL: [PlayerButton; PlayerButton::COUNT] = [
        PlayerButton::Up,
        PlayerButton::Down,
        PlayerButton::Left,
        PlayerButton::Right,
        PlayerButton::A,
        PlayerButton::B,
        PlayerButton::C,
        PlayerButton::X,
        PlayerButton::Y,
        PlayerButton::Z,
        PlayerButton::Start,
    ];

    /// The key name in `mugen.cfg` (`Jump` is up and `Crouch` is down).
    pub fn config_name(self) -> &'static str {
        match self {
            PlayerButton::Up => "Jump",
            PlayerButton::Down => "Crouch",
            PlayerButton::Left => "Left",
            PlayerButton::Right => "Right",
            PlayerButton::A => "A",
            PlayerButton::B => "B",
            PlayerButton::C => "C",
            PlayerButton::X => "X",
            PlayerButton::Y => "Y",
            PlayerButton::Z => "Z",
            PlayerButton::Start => "Start",
        }
    }

    /// The button's place in [`PlayerButton::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }

    pub(crate) const fn bit(self) -> u16 {
        1 << self as u16
    }
}
