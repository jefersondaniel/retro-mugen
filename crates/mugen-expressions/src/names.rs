//! [`Names`]: the commands and the texts a character's expressions refer to by number.

/// What a character's expressions compare by name. Reading one turns `Command = "x"` into
/// a number once, so a tick never compares text to find a command.
#[derive(Clone, Default, Debug)]
pub struct Names {
    commands: Vec<String>,
    texts: Vec<String>,
    tells_who_plays: bool,
}

impl Names {
    /// A character whose `.cmd` file names `commands`, which are case sensitive.
    pub fn new(commands: impl IntoIterator<Item = String>) -> Self {
        let mut names = Self::default();
        for command in commands {
            if !names.commands.contains(&command) {
                names.commands.push(command);
            }
        }
        names
    }

    /// Whether what is read from here on has `AILevel` say who plays a player
    /// ([`Trigger::ComputerLevel`](crate::Trigger::ComputerLevel)), as it does where a character
    /// asks what kind of fight it is in. Not until it is asked to: anywhere else the word is a
    /// character's own computer player asking whether to play, which is answered 0.
    pub fn tell_who_plays(&mut self, tells: bool) {
        self.tells_who_plays = tells;
    }

    pub(crate) fn tells_who_plays(&self) -> bool {
        self.tells_who_plays
    }

    pub fn commands(&self) -> &[String] {
        &self.commands
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    pub(crate) fn command(&self, name: &str) -> Option<u16> {
        self.commands
            .iter()
            .position(|command| command == name)
            .map(|index| index as u16)
    }

    /// Texts compare without regard to case, so they are kept in lower case.
    pub(crate) fn text(&mut self, text: &str) -> u16 {
        let text = text.to_ascii_lowercase();
        match self.texts.iter().position(|known| *known == text) {
            Some(index) => index as u16,
            None => {
                self.texts.push(text);
                (self.texts.len() - 1) as u16
            }
        }
    }
}
