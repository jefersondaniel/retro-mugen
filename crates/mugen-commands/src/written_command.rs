//! Reads a command as a `.cmd` file writes it, such as `~30$D, $F, x+y`.

use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::{TextFile, ValueSource};

use crate::step_key::{CommandKey, StepKey, ATTACK_BUTTONS};

/// The section that swaps a file's buttons for others.
const REMAP_SECTION: &str = "Remap";
const ATTACK_LETTERS: [char; 7] = ['a', 'b', 'c', 'x', 'y', 'z', 's'];
/// What separates the steps of a command.
const STEP_SEPARATOR: char = ',';
/// What joins the keys of one step.
const KEY_SEPARATOR: char = '+';
const STRICT_PREFIX: char = '>';
const RELEASE_PREFIX: char = '~';
const HOLD_PREFIX: char = '/';
const ANY_DIRECTION_PREFIX: char = '$';
/// What the number after `~` or `/` is written in: ten.
const DECIMAL: u32 = 10;

/// What each button letter of a file means after its `[Remap]`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ButtonNames {
    buttons: [PlayerButton; ATTACK_LETTERS.len()],
}

impl ButtonNames {
    /// Reads `[Remap]`, or `[<language>.Remap]` where the file has it: `old = new` makes the
    /// letter `old` mean the button `new`. Follows Ikemen-GO: the value is read without regard
    /// to case, and one that isn't a single button letter, a blank one too, leaves the letter
    /// meaning its own button.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let mut buttons = ATTACK_BUTTONS;
        if let Some(section) = text.localized_section(REMAP_SECTION, language) {
            for (letter, button) in ATTACK_LETTERS.iter().zip(&mut buttons) {
                let remapped = section.text(&letter.to_string()).and_then(attack_button);
                if let Some(remapped) = remapped {
                    *button = remapped;
                }
            }
        }
        Self { buttons }
    }

    fn button(&self, letter: char) -> Option<PlayerButton> {
        let index = ATTACK_LETTERS.iter().position(|known| *known == letter)?;
        Some(self.buttons[index])
    }
}

/// The button a `[Remap]` value names: a single button letter, in either case.
fn attack_button(value: &str) -> Option<PlayerButton> {
    let mut letters = value.chars();
    let letter = letters.next()?.to_ascii_lowercase();
    if letters.next().is_some() {
        return None;
    }
    let index = ATTACK_LETTERS.iter().position(|known| *known == letter)?;
    Some(ATTACK_BUTTONS[index])
}

/// One step of a command as written: its keys, each with what it asks of it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct WrittenStep {
    pub keys: Vec<StepKey>,
    /// `>`: nothing else may happen between this step and the one before.
    pub strict: bool,
}

impl WrittenStep {
    /// Whether it is one direction, or `N`, alone: what a repeat of is told apart from holding
    /// it. Follows Ikemen-GO: pressed or let go, with whatever else it asks.
    pub fn names_a_direction(&self) -> bool {
        matches!(self.keys.as_slice(), [key] if key.names_a_direction())
    }

    /// Whether it is `other` again: the same keys, each asked the same, and `>` the same.
    fn same_keys_as(&self, other: &Self) -> bool {
        self == other
    }

    /// Whether it was written blank, with no key: it is met on any tick.
    pub fn is_blank(&self) -> bool {
        self.keys.is_empty()
    }
}

/// Reads the steps of a command. `None` when it names no key at all, or has a key that can't be
/// read.
///
/// Follows Ikemen-GO, as it reads a character made for M.U.G.E.N, which every character read
/// here is:
/// - a step written blank, as after a last comma (`x,`), between two (`x,,y`) or before the
///   first (`,x`), is a step with no key, which is met on any tick it is tried, so `x,` is true
///   on the tick after x;
/// - a command written blank makes nothing true;
/// - a direction, or `N`, repeated as the very same step (`F, F`) has `>~F` put between, and
///   the repeat made `>` (`F, >~F, >F`), so that holding it is no repeat; the step put
///   between lets go of what the step presses, or presses what it lets go of, with its `$`,
///   and asks for no hold or charge;
/// - a `/` on any key of a step holds every key of it.
///
/// Our own rules, where Ikemen-GO goes on with what it could read: a command with a key nobody
/// knows, or a prefix with no key after it, is left out, so its name is never true by it; and
/// so is one made only of `,` and `+`, which Ikemen-GO would make true on nearly every tick.
pub(crate) fn read_steps(written: &str, names: &ButtonNames) -> Option<Vec<WrittenStep>> {
    let mut read = Vec::new();
    for text in written.split(STEP_SEPARATOR) {
        read.push(read_step(text, names)?);
    }
    if read.iter().all(WrittenStep::is_blank) {
        return None;
    }
    let mut steps: Vec<WrittenStep> = Vec::with_capacity(read.len());
    for (index, step) in read.iter().enumerate() {
        let repeated = index > 0 && step.names_a_direction() && step.same_keys_as(&read[index - 1]);
        if repeated {
            let key = step.keys[0];
            let between = StepKey {
                release: !key.release,
                hold: false,
                charge: 0,
                ..key
            };
            steps.push(WrittenStep {
                keys: vec![between],
                strict: true,
            });
            steps.push(WrittenStep {
                keys: step.keys.clone(),
                strict: true,
            });
        } else {
            steps.push(step.clone());
        }
    }
    for step in &mut steps {
        if step.keys.iter().any(|key| key.hold) {
            for key in &mut step.keys {
                key.hold = true;
            }
        }
    }
    Some(steps)
}

/// One step: its keys joined by `+`, none for a blank one. Follows Ikemen-GO: spaces around a
/// key are left out, and a `+` with no key beside it is too. `None` when a key can't be read.
fn read_step(text: &str, names: &ButtonNames) -> Option<WrittenStep> {
    let mut step = WrittenStep::default();
    for part in text.split(KEY_SEPARATOR) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        read_key(part, names, &mut step)?;
    }
    Some(step)
}

/// Reads one key, with its prefixes, into `step`, and says what comes after it. `None` when
/// it isn't a key.
///
/// Follows Ikemen-GO: the prefixes `>`, `~`, `/` and `$` come in any order, spaces after each
/// are left out, and a number after `~` or `/` is how long the key must have been held, or let
/// go; `>` holds for the whole step, `$` means nothing to a button, and what follows the key in
/// the same part is left out (`xy` is `x`). `L`, `R` and buttons other than M.U.G.E.N's are
/// Ikemen-GO's own, and nobody's key here.
fn read_key<'a>(text: &'a str, names: &ButtonNames, step: &mut WrittenStep) -> Option<&'a str> {
    let mut key = StepKey::plain(CommandKey::Neutral, false);
    let mut rest = text.trim_start();
    loop {
        let mut letters = rest.chars();
        let prefix = letters.next()?;
        match prefix {
            STRICT_PREFIX => step.strict = true,
            RELEASE_PREFIX => key.release = true,
            HOLD_PREFIX => key.hold = true,
            ANY_DIRECTION_PREFIX => key.any_direction = true,
            _ => break,
        }
        rest = letters.as_str().trim_start();
        if matches!(prefix, RELEASE_PREFIX | HOLD_PREFIX) {
            let (charge, after) = read_charge(rest);
            if charge > 0 {
                key.charge = charge;
            }
            rest = after;
        }
    }
    let mut letters = rest.chars();
    let letter = letters.next()?;
    key.key = match letter {
        'U' | 'D' => {
            let side = letters.clone().next();
            if side.is_some_and(|side| matches!(side, 'L' | 'R')) {
                return None;
            }
            if side.is_some_and(|side| matches!(side, 'B' | 'F')) {
                letters.next();
            }
            let written = &rest[..rest.len() - letters.as_str().len()];
            CommandKey::Directions(direction_buttons(written))
        }
        'B' | 'F' => CommandKey::Directions(direction_buttons(&rest[..letter.len_utf8()])),
        'N' => CommandKey::Neutral,
        _ => {
            key.any_direction = false;
            CommandKey::button(names.button(letter)?)
        }
    };
    step.keys.push(key);
    Some(letters.as_str())
}

/// The number `text` starts with, spaces between its digits left out, saturated to 16 bits,
/// and what follows it.
fn read_charge(text: &str) -> (u16, &str) {
    let mut charge: u16 = 0;
    let mut rest = text;
    while let Some(digit) = rest.chars().next().and_then(|letter| letter.to_digit(DECIMAL)) {
        charge = charge.saturating_mul(DECIMAL as u16).saturating_add(digit as u16);
        rest = rest[1..].trim_start();
    }
    (charge, rest)
}

/// The buttons of directions written as letters. `F` is `Right` and `B` is `Left`, as a fight reads
/// them once relative to facing.
fn direction_buttons(letters: &str) -> ButtonSet {
    let mut buttons = ButtonSet::EMPTY;
    for letter in letters.chars() {
        buttons.insert(match letter {
            'U' => PlayerButton::Up,
            'D' => PlayerButton::Down,
            'F' => PlayerButton::Right,
            _ => PlayerButton::Left,
        });
    }
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: ButtonNames = ButtonNames {
        buttons: ATTACK_BUTTONS,
    };

    fn steps(written: &str) -> Option<Vec<WrittenStep>> {
        read_steps(written, &NAMES)
    }

    fn key(key: CommandKey) -> StepKey {
        StepKey::plain(key, false)
    }

    fn button(button: PlayerButton) -> CommandKey {
        CommandKey::button(button)
    }

    fn directions(buttons: &[PlayerButton]) -> CommandKey {
        CommandKey::Directions(buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button)))
    }

    #[test]
    fn prefixes_come_in_any_order_and_spaces_around_keys_are_left_out() {
        let charged = StepKey {
            release: true,
            any_direction: true,
            charge: 30,
            ..key(directions(&[PlayerButton::Down]))
        };
        assert_eq!(steps("~30$D").unwrap()[0].keys, [charged]);
        assert_eq!(steps("$~30D").unwrap()[0].keys, [charged]);
        assert_eq!(steps(" ~ 30 $ D ").unwrap()[0].keys, [charged]);
        let both = steps("x + y").unwrap();
        assert_eq!(
            both[0].keys,
            [key(button(PlayerButton::X)), key(button(PlayerButton::Y))]
        );
        assert_eq!(
            steps("x+").unwrap()[0].keys,
            [key(button(PlayerButton::X))],
            "a stray '+'"
        );
        assert_eq!(
            steps("xy").unwrap()[0].keys,
            [key(button(PlayerButton::X))],
            "the rest left out"
        );
    }

    #[test]
    fn prefixes_go_with_their_own_key_but_a_strict_one_with_the_step() {
        let step = &steps("~a+>b").unwrap()[0];
        assert!(step.strict);
        let let_go = StepKey {
            release: true,
            ..key(button(PlayerButton::A))
        };
        assert_eq!(step.keys, [let_go, key(button(PlayerButton::B))]);
        let held = &steps("/B+a").unwrap()[0];
        assert!(
            held.keys.iter().all(|key| key.hold),
            "a '/' holds every key of its step"
        );
        assert!(
            !steps("$x").unwrap()[0].keys[0].any_direction,
            "'$' means nothing to a button"
        );
    }

    #[test]
    fn what_nobody_knows_cant_be_read() {
        for written in ["q", "x, ~", "", " ", ",", " , + ", "L", "DR", "d", "x, *F"] {
            assert_eq!(steps(written), None, "{written:?}");
        }
        assert_eq!(
            steps("DB").unwrap()[0].keys,
            [key(directions(&[PlayerButton::Down, PlayerButton::Left]))]
        );
    }

    /// Follows Ikemen-GO: a blank step is kept, with no key.
    #[test]
    fn a_blank_step_is_a_step_with_no_key() {
        let x = key(button(PlayerButton::X));
        let blank = WrittenStep::default();
        let pressed_x = WrittenStep {
            keys: vec![x],
            strict: false,
        };
        assert_eq!(steps("x,").unwrap(), [pressed_x.clone(), blank.clone()]);
        assert_eq!(steps(",x").unwrap(), [blank.clone(), pressed_x.clone()]);
        assert_eq!(steps(" , x").unwrap(), [blank.clone(), pressed_x.clone()]);
        let y = WrittenStep {
            keys: vec![key(button(PlayerButton::Y))],
            strict: false,
        };
        assert_eq!(steps("x,,y").unwrap(), [pressed_x.clone(), blank.clone(), y]);
        assert_eq!(steps("x, +").unwrap(), [pressed_x, blank], "only a stray '+'");
        assert_eq!(steps("F, , F").unwrap().len(), 3, "no repeat across a blank step");
    }

    #[test]
    fn a_repeated_direction_is_told_apart_from_holding_it() {
        let forward = key(directions(&[PlayerButton::Right]));
        let let_go = StepKey {
            release: true,
            ..forward
        };
        let expanded = steps("F, F").unwrap();
        assert_eq!(expanded.len(), 3);
        assert_eq!((expanded[1].keys[0], expanded[1].strict), (let_go, true));
        assert_eq!((expanded[2].keys[0], expanded[2].strict), (forward, true));
        let released = steps("~F, ~F").unwrap();
        assert_eq!(released[1].keys[0], forward, "a release repeated has a press between");
        assert_eq!(steps("F, F, F").unwrap().len(), 5);
        for not_repeated in ["F, >F", "~10F, ~F", "x, x", "F+x, F+x", "F, $F"] {
            assert_eq!(steps(not_repeated).unwrap().len(), 2, "{not_repeated}");
        }
        let held = steps("/F, /F").unwrap();
        assert_eq!(held.len(), 3);
        assert!(
            !held[1].keys[0].hold && held[1].keys[0].release,
            "what is put between holds nothing"
        );
    }

    #[test]
    fn a_remapped_letter_is_its_new_button_and_anything_else_leaves_it() {
        let file = TextFile::parse("[Remap]\nx = Y\ny = q\nz =\na = bb\n");
        let names = ButtonNames::from_text(&file, mugen_text::NO_LANGUAGE);
        assert_eq!(names.button('x'), Some(PlayerButton::Y), "in either case");
        assert_eq!(names.button('y'), Some(PlayerButton::Y), "not a button");
        assert_eq!(names.button('z'), Some(PlayerButton::Z), "blank");
        assert_eq!(names.button('a'), Some(PlayerButton::A), "more than one letter");
        assert_eq!(names.button('q'), None);
    }
}
