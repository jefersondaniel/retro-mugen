//! Where a character's files ask what kind of fight they are in: one against the computer, or
//! one between people.
//!
//! `AILevel` is two questions in one word. Asked of a player's own side alone it is the
//! character's own computer player asking whether to play, and no fight runs that player: the
//! answer is 0. Asked of the enemy it is the game asking who its player fights, to pick a screen
//! or keep a count, and a controller that asks that is told the truth about everyone it asks of.
//!
//! That there are two answers is our own rule. The documentation and Ikemen-GO have one: the
//! level the computer plays the player asked of at, and 0 for a person's, whoever asks.

use mugen_expressions::{parse_expression_list, without_resource_prefix, Names, Node, Redirection, Trigger};
use mugen_text::TextSection;

use crate::character_states::{read_trigger_lines, trigger_group};

/// The word a character asks who plays a player with, as [`mugen_expressions`] reads it.
const WHO_PLAYS_WORD: &[u8] = b"ailevel";

/// Whether `section`, a controller, asks who plays the enemy, in a trigger or in a parameter:
/// `enemy, AILevel`, or `enemynear`. Its `AILevel`s then say who plays, its own player's too
/// ([`Names::tell_who_plays`]).
///
/// A trigger past a gap in the numbers asks nothing, as it is never read: its triggers are read
/// as the states keep them ([`read_trigger_lines`]).
pub(crate) fn controller_asks_what_kind_of_fight(section: &TextSection, names: &mut Names) -> bool {
    // Worked out again only for the few controllers that write the word.
    if !section.entries().any(|entry| writes_the_word(entry.value)) {
        return false;
    }
    let in_triggers = read_trigger_lines(section, names)
        .is_ok_and(|lines| lines.iter().any(|line| asks_who_plays_the_enemy(&line.node)));
    in_triggers
        || section
            .entries()
            .filter(|entry| trigger_group(entry.key).is_none() && writes_the_word(entry.value))
            .any(|entry| asks_who_plays_the_enemy_in(entry.value, names))
}

/// Whether `text` has the word in it at all, which few lines of a character do: the rest are
/// never read twice, and cost one look at each of their letters.
fn writes_the_word(text: &str) -> bool {
    let letters = text.as_bytes();
    let first = WHO_PLAYS_WORD[0];
    let Some(last_start) = letters.len().checked_sub(WHO_PLAYS_WORD.len()) else {
        return false;
    };
    (0..=last_start).any(|start| {
        letters[start].eq_ignore_ascii_case(&first)
            && letters[start..start + WHO_PLAYS_WORD.len()].eq_ignore_ascii_case(WHO_PLAYS_WORD)
    })
}

fn asks_who_plays_the_enemy_in(text: &str, names: &mut Names) -> bool {
    // A parameter may start with the letter of the common files: `anim = F7600 + enemy, AILevel`.
    let nodes = parse_expression_list(text, names)
        .ok()
        .or_else(|| parse_expression_list(without_resource_prefix(text)?, names).ok());
    nodes.is_some_and(|nodes| nodes.iter().flatten().any(asks_who_plays_the_enemy))
}

/// Whether `node` reads `AILevel` through `enemy` or `enemynear`, anywhere in it.
fn asks_who_plays_the_enemy(node: &Node) -> bool {
    let any = |nodes: &[&Node]| nodes.iter().any(|node| asks_who_plays_the_enemy(node));
    match node {
        Node::Int(_) | Node::Float(_) => false,
        Node::Unary { operand, .. } => asks_who_plays_the_enemy(operand),
        Node::Binary { left, right, .. } => any(&[left, right]),
        Node::Interval { value, low, high, .. } => any(&[value, low, high]),
        Node::Assign { index, value, .. } => any(&[index, value]),
        Node::Read { arguments, .. } | Node::Math { arguments, .. } => arguments.iter().any(asks_who_plays_the_enemy),
        Node::IfElse {
            condition,
            when_true,
            when_false,
        }
        | Node::Cond {
            condition,
            when_true,
            when_false,
        } => any(&[condition, when_true, when_false]),
        Node::Redirected {
            redirection,
            argument,
            read,
        } => {
            let of_the_enemy = matches!(redirection, Redirection::Enemy | Redirection::EnemyNear);
            (of_the_enemy && crate::requirements::mentions(read, asks_who_plays))
                || argument.as_deref().is_some_and(asks_who_plays_the_enemy)
                || asks_who_plays_the_enemy(read)
        }
    }
}

/// Whether `trigger` is `AILevel`, as either of its questions.
pub(crate) fn asks_who_plays(trigger: Trigger) -> bool {
    matches!(trigger, Trigger::AiLevel | Trigger::ComputerLevel)
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    /// Whether a controller with `lines` asks what kind of fight it is in.
    fn asks(lines: &str) -> bool {
        let file = TextFile::parse(&format!("[State 0, asks]\ntype = Null\n{lines}\n"));
        controller_asks_what_kind_of_fight(&file.sections()[0], &mut Names::default())
    }

    #[test]
    fn asking_who_plays_the_enemy_is_asking_what_kind_of_fight_it_is() {
        assert!(asks("trigger1 = enemy, AILevel = 0"));
        assert!(asks("trigger1 = AILevel > 0\ntrigger1 = EnemyNear, ailevel < 1"));
        assert!(asks(
            "trigger1 = root, AILevel > 0 && ishometeam && enemy(0), AILevel = 0"
        ));
        assert!(asks("trigger1 = enemy, cond(AILevel > 0, 1, 0)"));
        assert!(asks(
            "trigger1 = 1\nvalue = cond(!AILevel && !enemy, AILevel, 710, 181)"
        ));
        assert!(asks("trigger1 = 1\nanim = F7600 + enemy, AILevel"));
        assert!(asks("triggerall = enemy, AILevel = 0\ntrigger1 = AILevel > 0"));
        assert!(asks("trigger1 = AILevel > 0\ntrigger2 = enemy, AILevel = 0"));
    }

    #[test]
    fn a_trigger_past_a_gap_in_the_numbers_asks_nothing() {
        assert!(!asks("trigger1 = AILevel > 0\ntrigger3 = enemy, AILevel = 0"));
        assert!(
            !asks("triggerall = AILevel > 0\ntrigger2 = enemy, AILevel = 0"),
            "no trigger1"
        );
        // The gap is the states' own: a line that doesn't read, past a gap when it is read, is
        // dropped and leaves its number missing.
        assert!(!asks(
            "trigger1 = 1\ntrigger3 = )\ntrigger2 = 1\ntrigger4 = enemy, AILevel = 0"
        ));
        assert!(asks("trigger1 = 1\ntrigger3 = enemy, AILevel = 0\ntrigger2 = 1"));
    }

    #[test]
    fn asking_of_its_own_side_alone_is_a_characters_own_computer_player() {
        assert!(!asks("trigger1 = AILevel > 0"));
        assert!(!asks("triggerall = !AILevel\ntrigger1 = 1"));
        assert!(!asks("trigger1 = root, AILevel\ntrigger2 = parent, AILevel"));
        assert!(!asks("trigger1 = helper(3), AILevel || partner, AILevel"));
        assert!(!asks("trigger1 = 1\nvalue = 10 + AILevel"));
        assert!(
            !asks("trigger1 = AILevel && enemy, life > 0"),
            "asked of the enemy, but not who plays it"
        );
        assert!(!asks("trigger1 = enemy, life > 0"));
        assert!(
            !asks("trigger1 = 1\ntext = \"enemy, AILevel\" what"),
            "what doesn't read asks nothing"
        );
    }
}
