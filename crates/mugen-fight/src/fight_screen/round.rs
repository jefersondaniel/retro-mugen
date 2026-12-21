//! [`FightScreenRound`]: `[Round]`, how a round goes and what it announces.

use mugen_elements::{ElementDefinition, ElementType, FormatValue, TextFormat};
use mugen_geometry::{IVec2, Vec2};
use mugen_sounds::SoundId;
use mugen_text::{TextSection, ValueSource};

use super::layer::{read_element_on_layer, FightScreenLayer};
use crate::MOST_ROOTS_A_SIDE;

/// Rounds that have an element and a sound of their own: `round1` to `round9`.
pub const NUMBERED_ROUNDS: usize = 9;

/// Defaults of the `[Round]` keys not written. Follows Ikemen-GO.
const DEFAULT_MATCH_WINS: i32 = 2;
const DEFAULT_MAX_DRAW_GAMES: i32 = 1;
const DEFAULT_START_WAIT_TIME: i32 = 30;
const DEFAULT_CONTROL_TIME: i32 = 30;
/// `callfight.time` when it isn't written: the ticks from the round's element starting to show
/// to the fight's call. Follows Ikemen-GO, whose default is the time M.U.G.E.N 1.1 always waits.
const DEFAULT_CALL_FIGHT_TIME: i32 = 60;
const DEFAULT_SLOW_TIME: i32 = 60;
const DEFAULT_OVER_WAIT_TIME: i32 = 45;
const DEFAULT_OVER_HIT_TIME: i32 = 10;
const DEFAULT_OVER_WIN_TIME: i32 = 45;
const DEFAULT_OVER_TIME: i32 = 210;
const DEFAULT_WIN_TIME: i32 = 0;
/// The least `start.waittime` and the `over.*` times can be. Follows Ikemen-GO.
const LEAST_PHASE_TIME: i32 = 1;
/// What is added to `KO.time` and `KO.sndtime`, whatever the file says. Follows Ikemen-GO, which
/// adds it for motifs written for 1.1.
const KNOCK_OUT_DELAY: i32 = 10;

/// What an element that isn't an animation shows for when `displaytime` isn't written, as the
/// notes in M.U.G.E.N 1.1's stock `fight.def` say.
const DEFAULT_DISPLAY_TIME: i32 = 1;

/// The layer of the announcements of a round's start, when they don't write one: over
/// everything. Follows Ikemen-GO.
const START_LAYER: FightScreenLayer = FightScreenLayer::OverStage;
/// The layer of the announcements of a round's end, the knockouts, the time over, the wins and
/// the draw, when they don't write one: over the players. Follows Ikemen-GO.
const END_LAYER: FightScreenLayer = FightScreenLayer::OverPlayers;

/// An element shown for a while when something happens in a round.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Announcement {
    pub element: ElementDefinition,
    /// `displaytime`: ticks it shows. `None` for an animation that doesn't say, which shows for
    /// one play of its action.
    pub display_time: Option<i32>,
}

impl Announcement {
    /// Reads the announcement of `prefix`, on `layer` unless it writes its own `layerno`.
    fn from_section(section: &TextSection, prefix: &str, layer: FightScreenLayer) -> Self {
        let element = read_element_on_layer(section, prefix, layer);
        let written = section.key_group(prefix).integer("displaytime");
        let display_time = match (&element.element_type, written) {
            (_, Some(time)) => Some(time),
            (ElementType::Animation(_), None) => None,
            _ => Some(DEFAULT_DISPLAY_TIME),
        };
        Self { element, display_time }
    }

    /// Its text as written, `None` when it doesn't draw text.
    pub fn text(&self) -> Option<&str> {
        match &self.element.element_type {
            ElementType::Text { text, .. } => Some(text),
            _ => None,
        }
    }
}

/// The sounds of the end of a round, which play from the fight screen's sounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RoundEndSounds {
    pub knock_out: Option<SoundId>,
    pub double_knock_out: Option<SoundId>,
    pub time_over: Option<SoundId>,
}

/// `[Round]`.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenRound {
    /// `match.wins`: rounds a side needs to win the match.
    pub match_wins: i32,
    /// `match.maxdrawgames`: draws before a draw counts as a win for both.
    pub max_draw_games: i32,
    /// `start.waittime`: ticks before the intro starts.
    pub start_wait_time: i32,
    /// `callfight.time`: ticks from the round's element starting to show, `round.time` into the
    /// round's call, to the fight being called. Follows Ikemen-GO.
    pub call_fight_time: i32,
    /// `shutter.time`, when written: how long the bars a skipped intro closes take to close, and
    /// as long to open again. Follows Ikemen-GO.
    pub shutter_time: Option<i32>,
    /// `pos`: where every announcement is drawn from, in motif pixels.
    pub position: IVec2,
    /// `round.default`: what announces a round with no element of its own.
    pub round_default: Announcement,
    /// `round1` to `round9`.
    pub rounds: [Announcement; NUMBERED_ROUNDS],
    /// `round.time` and `round.sndtime`: when in the intro a round is announced and heard.
    pub round_time: i32,
    pub round_sound_time: i32,
    /// `round1.snd` to `round9.snd`.
    pub round_sounds: [Option<SoundId>; NUMBERED_ROUNDS],
    /// `round.default.snd`: what is heard for a round with no sound of its own.
    pub round_default_sound: Option<SoundId>,
    pub fight: Announcement,
    /// `fight.time` and `fight.sndtime`: when in the fight it is announced and heard.
    pub fight_time: i32,
    pub fight_sound_time: i32,
    pub fight_sound: Option<SoundId>,
    /// `ctrl.time`: ticks into the fight players get control, `RoundState` becomes 2 and the timer
    /// starts. `None` below 0: the round gives nobody control, for a game whose characters must
    /// never have it, as an author found -1 does. Ikemen-GO gives it after a tick:
    /// <https://mugenguild.com/forum/topics/mugen-enabling-ctrl-even-when-flag-is-set-0--103341.msg948618.html#msg948618>.
    pub control_time: Option<i32>,
    pub knock_out: Announcement,
    pub double_knock_out: Announcement,
    pub time_over: Announcement,
    /// `KO.time` and `KO.sndtime`, from the start of the round's end, each with a fixed delay
    /// added; they serve KO, DKO and TO.
    pub knock_out_time: i32,
    pub knock_out_sound_time: i32,
    pub end_sounds: RoundEndSounds,
    /// `win.time`: ticks into the win poses the winner is announced.
    pub win_time: i32,
    pub win: Announcement,
    /// `win2`: the winner of a side of two.
    pub win_two: Announcement,
    pub draw: Announcement,
    /// `slow.time`: ticks a knockout slows the fight for.
    pub slow_time: i32,
    /// `over.waittime`: ticks into the round's end players stop taking input.
    pub over_wait_time: i32,
    /// `over.hittime`: ticks into the round's end players can still take damage.
    pub over_hit_time: i32,
    /// `over.wintime`: ticks into the win poses' part of the round's end, `RoundState` 4, before
    /// players go to their poses.
    pub over_win_time: i32,
    /// `over.time`: ticks of the win poses before the next round.
    pub over_time: i32,
}

impl Default for FightScreenRound {
    fn default() -> Self {
        Self::from_section(&TextSection::default())
    }
}

impl FightScreenRound {
    pub(crate) fn from_section(section: &TextSection) -> Self {
        let start = |prefix: &str| Announcement::from_section(section, prefix, START_LAYER);
        let end = |prefix: &str| Announcement::from_section(section, prefix, END_LAYER);
        let round_time = section.get_or("round.time", 0);
        let fight_time = section.get_or("fight.time", 0);
        let knock_out_time = section.get_or("KO.time", 0);
        let sound = |key: &str| section.get::<SoundId>(key).filter(|sound| sound.group >= 0);
        Self {
            match_wins: section.get_or("match.wins", DEFAULT_MATCH_WINS),
            max_draw_games: section.get_or("match.maxdrawgames", DEFAULT_MAX_DRAW_GAMES),
            start_wait_time: section
                .get_or("start.waittime", DEFAULT_START_WAIT_TIME)
                .max(LEAST_PHASE_TIME),
            call_fight_time: section.get_or("callfight.time", DEFAULT_CALL_FIGHT_TIME),
            shutter_time: section.get("shutter.time"),
            position: section.get_or("pos", IVec2::ZERO),
            round_default: start("round.default"),
            rounds: std::array::from_fn(|index| start(&format!("round{}", index + 1))),
            round_time,
            round_sound_time: section.get_or("round.sndtime", round_time),
            round_sounds: std::array::from_fn(|index| sound(&format!("round{}.snd", index + 1))),
            round_default_sound: sound("round.default.snd"),
            fight: start("fight"),
            fight_time,
            fight_sound_time: section.get_or("fight.sndtime", fight_time),
            fight_sound: sound("fight.snd"),
            control_time: Some(section.get_or("ctrl.time", DEFAULT_CONTROL_TIME)).filter(|time| *time >= 0),
            knock_out: end("KO"),
            double_knock_out: end("DKO"),
            time_over: end("TO"),
            knock_out_time: knock_out_time + KNOCK_OUT_DELAY,
            knock_out_sound_time: section.get_or("KO.sndtime", knock_out_time) + KNOCK_OUT_DELAY,
            end_sounds: RoundEndSounds {
                knock_out: sound("KO.snd"),
                double_knock_out: sound("DKO.snd"),
                time_over: sound("TO.snd"),
            },
            win_time: section.get_or("win.time", DEFAULT_WIN_TIME),
            win: end("win"),
            win_two: end("win2"),
            draw: end("draw"),
            slow_time: section.get_or("slow.time", DEFAULT_SLOW_TIME),
            over_wait_time: section
                .get_or("over.waittime", DEFAULT_OVER_WAIT_TIME)
                .max(LEAST_PHASE_TIME),
            over_hit_time: section
                .get_or("over.hittime", DEFAULT_OVER_HIT_TIME)
                .max(LEAST_PHASE_TIME),
            over_win_time: section
                .get_or("over.wintime", DEFAULT_OVER_WIN_TIME)
                .max(LEAST_PHASE_TIME),
            over_time: section.get_or("over.time", DEFAULT_OVER_TIME).max(LEAST_PHASE_TIME),
        }
    }

    /// How many ticks into the round's call the fight is called: `callfight.time` after the
    /// round's element starts to show, `round.time` into the call. Follows Ikemen-GO, whose
    /// round's element starts at once when `round.time` is below none, and whose fight's call
    /// waits for nothing when `callfight.time` is.
    pub fn fight_call_time(&self) -> i32 {
        self.round_time.max(0) + self.call_fight_time.max(0)
    }

    /// Where its announcements are drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }

    /// What announces round `number`, from 1: `round.default`, and with it the round's own
    /// element when it has one that draws something. Follows Ikemen-GO, which shows both; of
    /// their texts, see [`round_text`](Self::round_text) and
    /// [`own_round_text`](Self::own_round_text).
    pub fn round_announcements(&self, number: i32) -> impl Iterator<Item = &Announcement> {
        std::iter::once(&self.round_default).chain(self.own_round(number))
    }

    /// Round `number`'s own element, when it has one that draws something.
    fn own_round(&self, number: i32) -> Option<&Announcement> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        self.rounds.get(index).filter(|round| round.element.draws_something())
    }

    /// The default round announcement's text for round `number`.
    /// Follows Ikemen-GO: printf-style, `%i` as `%d`, and `%%` a percent sign; and empty when
    /// the round's own element writes a text, which shows in its place.
    pub fn round_text(&self, number: i32) -> Option<String> {
        let text = self.round_default.text()?;
        if self.own_round(number).and_then(Announcement::text).is_some() {
            return Some(String::new());
        }
        Some(TextFormat::parse(text).written(&[FormatValue::Integer(number)]))
    }

    /// Round `number`'s own announcement's text, with the number written into it as
    /// [`round_text`](Self::round_text) writes it. `None` when it has no element that writes a
    /// text. Follows Ikemen-GO.
    pub fn own_round_text(&self, number: i32) -> Option<String> {
        let text = self.own_round(number)?.text()?;
        Some(TextFormat::parse(text).written(&[FormatValue::Integer(number)]))
    }

    /// The win announcement's text for a side whose players are `names`: `win`'s for one,
    /// `win2`'s for two, each name in turn written for a `%s`, printf-style. Follows Ikemen-GO,
    /// whose texts for more players are its own.
    pub fn win_text(&self, names: &[&str]) -> Option<String> {
        let announcement = if names.len() > 1 { &self.win_two } else { &self.win };
        let text = announcement.text()?;
        let mut values = [FormatValue::Text(""); MOST_ROOTS_A_SIDE];
        let count = names.len().min(MOST_ROOTS_A_SIDE);
        for (value, name) in values.iter_mut().zip(names) {
            *value = FormatValue::Text(name);
        }
        Some(TextFormat::parse(text).written(&values[..count]))
    }

    /// The sound of round `number`, from 1, if it has one: `round<n>.snd` for the numbered rounds,
    /// and for any other, or a numbered one without a sound, `round.default.snd`. Follows
    /// Ikemen-GO, whose `round.default` stands in for a round's own sound as for its element.
    pub fn round_sound(&self, number: i32) -> Option<SoundId> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        self.round_sounds
            .get(index)
            .copied()
            .flatten()
            .or(self.round_default_sound)
    }

    /// Every element it can draw, for what has to be loaded.
    pub fn elements(&self) -> impl Iterator<Item = &ElementDefinition> {
        self.rounds
            .iter()
            .chain([
                &self.round_default,
                &self.fight,
                &self.knock_out,
                &self.double_knock_out,
                &self.time_over,
                &self.win,
                &self.win_two,
                &self.draw,
            ])
            .map(|announcement| &announcement.element)
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn read(text: &str) -> FightScreenRound {
        FightScreenRound::from_section(TextFile::parse(text).section_or_empty("Round"))
    }

    #[test]
    fn reads_the_stock_keys() {
        let round = read(
            "[Round]\nmatch.wins = 3\npos = 10,20\nround.default.font = 1,0,0\n\
             round.default.text = \"Round %i\"\nround.default.displaytime = 60\nround2.snd = 0,2\n\
             fight.anim = 80\nfight.time = 4\nctrl.time = 30\nKO.time = 2\nKO.snd = 2,0\n\
             over.hittime = 30\nover.time = 210\n",
        );
        assert_eq!(round.match_wins, 3);
        assert_eq!(round.anchor(), Vec2::new(10.0, 20.0));
        assert_eq!(round.round_default.display_time, Some(60));
        assert_eq!(round.round_text(3).as_deref(), Some("Round 3"));
        assert_eq!(round.round_sound(2), Some(SoundId::new(0, 2)));
        assert_eq!(round.round_sound(1), None);
        assert_eq!(round.round_sound(10), None);
        assert_eq!(round.round_default_sound, None);
        assert_eq!(round.fight.display_time, None, "an animation shows for one play");
        assert_eq!(round.fight_sound_time, 4, "the sound comes with it unless it says");
        assert_eq!(round.control_time, Some(30));
        assert_eq!(round.knock_out_time, 2 + KNOCK_OUT_DELAY);
        assert_eq!(
            round.knock_out_sound_time,
            2 + KNOCK_OUT_DELAY,
            "the sound comes with it unless it says"
        );
        assert_eq!(round.end_sounds.knock_out, Some(SoundId::new(2, 0)));
        assert_eq!(round.over_hit_time, 30);
        assert_eq!(round.over_time, 210);
    }

    #[test]
    fn the_round_keys_not_written_take_their_defaults() {
        let round = read("[Round]\n");
        assert_eq!((round.match_wins, round.max_draw_games), (2, 1));
        assert_eq!(
            (round.start_wait_time, round.control_time, round.slow_time),
            (30, Some(30), 60)
        );
        assert_eq!(
            (
                round.over_wait_time,
                round.over_hit_time,
                round.over_win_time,
                round.over_time
            ),
            (45, 10, 45, 210)
        );
        assert_eq!(round.win_time, 0);
        assert_eq!((round.knock_out_time, round.knock_out_sound_time), (10, 10));
        assert_eq!(round.call_fight_time, DEFAULT_CALL_FIGHT_TIME);
        assert_eq!(round.shutter_time, None);
    }

    #[test]
    fn callfight_time_is_read_as_written_and_the_fight_is_called_that_long_after_the_round() {
        let round = read("[Round]\nround.time = 20\ncallfight.time = 45\n");
        assert_eq!(round.call_fight_time, 45);
        assert_eq!(round.fight_call_time(), 65);
        let round = read("[Round]\nround.time = 20\n");
        assert_eq!(round.fight_call_time(), 20 + DEFAULT_CALL_FIGHT_TIME);
        let round = read("[Round]\nround.time = -5\ncallfight.time = -5\n");
        assert_eq!(round.call_fight_time, -5, "as written");
        assert_eq!(round.fight_call_time(), 0, "neither waits below none");
    }

    #[test]
    fn intro_time_is_no_key_of_the_round() {
        let written = read("[Round]\nround.time = 20\nintro.time = 1\n");
        assert_eq!(written, read("[Round]\nround.time = 20\n"));
    }

    #[test]
    fn shutter_time_is_read_when_written() {
        assert_eq!(read("[Round]\nshutter.time = 25\n").shutter_time, Some(25));
        assert_eq!(read("[Round]\n").shutter_time, None);
    }

    #[test]
    fn the_round_end_times_are_at_least_one_tick() {
        let round = read("[Round]\nstart.waittime = 0\nover.hittime = -5\nover.time = 0\n");
        assert_eq!((round.start_wait_time, round.over_hit_time, round.over_time), (1, 1, 1));
    }

    /// Which announcements show for each round: their element's sprites' groups.
    fn announced(round: &FightScreenRound, number: i32) -> Vec<i32> {
        round
            .round_announcements(number)
            .map(|announcement| match announcement.element.element_type {
                ElementType::Static(sprite) => sprite.group,
                _ => -1,
            })
            .collect()
    }

    #[test]
    fn a_round_with_its_own_element_shows_the_default_too() {
        let round = read("[Round]\nround.default.spr = 1,0\nround2.spr = 2,0\nround9.spr = 9,0\n");
        assert_eq!(announced(&round, 1), [1], "no element of its own");
        assert_eq!(announced(&round, 2), [1, 2]);
        assert_eq!(announced(&round, 9), [1, 9]);
        assert_eq!(announced(&round, 10), [1], "past the numbered ones");
        assert_eq!(announced(&round, 0), [1]);
    }

    #[test]
    fn a_rounds_own_text_takes_the_place_of_the_defaults_and_both_write_the_number() {
        let round = read(
            "[Round]\nround.default.font = 1,0\nround.default.text = \"Round %i\"\n\
             round3.font = 1,0\nround3.text = \"Final %i\"\nround4.spr = 4,0\n",
        );
        assert_eq!(round.round_text(2).as_deref(), Some("Round 2"));
        assert_eq!(round.round_text(3).as_deref(), Some(""), "the round's own shows");
        assert_eq!(round.own_round_text(3).as_deref(), Some("Final 3"));
        assert_eq!(
            round.round_text(4).as_deref(),
            Some("Round 4"),
            "a sprite writes no text"
        );
        assert_eq!(round.own_round_text(4), None);
        assert_eq!(round.own_round_text(2), None);
    }

    #[test]
    fn the_start_announcements_are_over_everything_and_the_end_ones_over_the_players() {
        let round = read(
            "[Round]\nround.default.font = 1,0\nround1.spr = 1,0\nfight.anim = 80\nKO.anim = 81\n\
             DKO.anim = 82\nTO.anim = 83\nwin.font = 1,0\nwin2.font = 1,0\ndraw.font = 1,0\n\
             fight.layerno = 0\nKO.layerno = 2\n",
        );
        assert_eq!(
            [round.round_default.element.layer, round.rounds[0].element.layer],
            [2, 2]
        );
        let end = [
            &round.double_knock_out,
            &round.time_over,
            &round.win,
            &round.win_two,
            &round.draw,
        ];
        assert_eq!(end.map(|announcement| announcement.element.layer), [1; 5]);
        assert_eq!(
            [round.fight.element.layer, round.knock_out.element.layer],
            [0, 2],
            "as written"
        );
    }

    #[test]
    fn a_win_names_its_winners() {
        let round =
            read("[Round]\nwin.font = 1,0\nwin.text = \"%s Wins\"\nwin2.font = 1,0\nwin2.text = \"%s and %s Win\"\n");
        assert_eq!(round.win_text(&["Kung Fu Man"]).as_deref(), Some("Kung Fu Man Wins"));
        assert_eq!(round.win_text(&["A", "B"]).as_deref(), Some("A and B Win"));
    }

    fn round_text(text: &str, number: i32) -> String {
        let round = read(&format!(
            "[Round]\nround.default.font = 1,0\nround.default.text = \"{text}\"\n"
        ));
        round.round_text(number).unwrap()
    }

    #[test]
    fn the_default_round_writes_its_number_into_its_text() {
        assert_eq!(round_text("Round %02d", 3), "Round 03");
        assert_eq!(round_text("Round %i", 12), "Round 12");
        assert_eq!(round_text("Final", 3), "Final");
    }

    #[test]
    fn a_doubled_percent_sign_in_the_round_text_is_a_percent_sign() {
        assert_eq!(round_text("Round %i 100%%", 2), "Round 2 100%");
        assert_eq!(round_text("Round %%i", 2), "Round %i");
    }

    #[test]
    fn a_win_of_two_writes_both_names_into_win2_and_one_into_win() {
        let round = read("[Round]\nwin.font = 1,0\nwin.text = \"%s Wins\"\nwin2.font = 1,0\nwin2.text = \"%s & %s\"\n");
        assert_eq!(round.win_text(&["A"]).as_deref(), Some("A Wins"));
        assert_eq!(round.win_text(&["A", "B"]).as_deref(), Some("A & B"));
        let alone = read("[Round]\nwin.font = 1,0\nwin.text = \"%s Wins\"\n");
        assert_eq!(alone.win_text(&["A", "B"]), None, "two need win2");
    }

    #[test]
    fn a_draw_shows_its_text_as_written() {
        let round = read("[Round]\ndraw.font = 1,0\ndraw.text = \"Draw %s 100%%\"\n");
        assert_eq!(round.draw.text(), Some("Draw %s 100%%"));
        assert_eq!(read("[Round]\n").draw.text(), None, "no text");
    }

    #[test]
    fn an_announcement_text_is_kept_whole() {
        let long = "W".repeat(100);
        let round = read(&format!("[Round]\nwin.font = 1,0\nwin.text = \"{long} %s\"\n"));
        assert_eq!(round.win_text(&["A"]), Some(format!("{long} A")));
        assert_eq!(round_text(&long, 1), long);
    }

    #[test]
    fn a_round_without_a_sound_of_its_own_plays_the_default_one() {
        let round = read("[Round]\nround.default.snd = 0,9\nround1.snd = 0,1\nround2.snd = -1,0\n");
        assert_eq!(round.round_sound(1), Some(SoundId::new(0, 1)));
        assert_eq!(round.round_sound(2), Some(SoundId::new(0, 9)), "written as none");
        assert_eq!(round.round_sound(3), Some(SoundId::new(0, 9)), "not written");
        assert_eq!(
            round.round_sound(10),
            Some(SoundId::new(0, 9)),
            "past the numbered rounds"
        );
        assert_eq!(round.round_sound(0), None, "no such round");
    }
}
