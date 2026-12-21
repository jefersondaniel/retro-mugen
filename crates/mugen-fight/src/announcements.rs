//! [`Announcements`]: what the round is announcing, for as long as each shows.

use mugen_animations::{Animation, AnimationFile, AnimationState, ElementDuration};
use mugen_elements::ElementType;

use crate::{Announcement, FightScreenRound, NUMBERED_ROUNDS};

/// More than a round shows at once, which is a round's own element and the default one: a new
/// one past it takes the place of the oldest, so that a tick allocates nothing.
pub const ANNOUNCEMENTS_SHOWN: usize = 4;

/// The time of an announcement that shows until something clears it, as a new round does.
const FOREVER: i32 = -1;

/// Which of `[Round]`'s announcements.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AnnouncementKind {
    /// `round1` to `round9`, by index from 0.
    NumberedRound(usize),
    /// `round.default`, for round `number`.
    Round(i32),
    Fight,
    KnockOut,
    DoubleKnockOut,
    TimeOver,
    /// `win`, for the side that won, alone.
    Win(usize),
    /// `win2`, for the side that won with a partner.
    TeamWin(usize),
    Draw,
}

impl AnnouncementKind {
    /// What it shows, in `round`.
    pub fn of(self, round: &FightScreenRound) -> &Announcement {
        match self {
            Self::NumberedRound(index) => &round.rounds[index.min(NUMBERED_ROUNDS - 1)],
            Self::Round(_) => &round.round_default,
            Self::Fight => &round.fight,
            Self::KnockOut => &round.knock_out,
            Self::DoubleKnockOut => &round.double_knock_out,
            Self::TimeOver => &round.time_over,
            Self::Win(_) => &round.win,
            Self::TeamWin(_) => &round.win_two,
            Self::Draw => &round.draw,
        }
    }

    /// Whether it is the round's or the fight's call, which ends once its action reaches a last
    /// element shown for ever, where the round end's announcements show that element until they
    /// are cleared. Follows Ikemen-GO.
    fn is_a_call(self) -> bool {
        matches!(self, Self::NumberedRound(_) | Self::Round(_) | Self::Fight)
    }

    /// How long `announcement`, which is this kind's, shows, in ticks, or [`FOREVER`].
    ///
    /// Follows Ikemen-GO: a `displaytime` of 0 or more is how long; one not written for an
    /// action, or below 0 for anything, leaves it to what it draws. An action that ends shows
    /// for one play of it, and one that never does shows for ever, but a call's, once its last
    /// element is reached when that one is shown for ever. A lone sprite is an action of one
    /// element shown for ever. Text, and an action the file lacks, show for no time.
    fn time_shown(self, announcement: &Announcement, animations: &AnimationFile) -> i32 {
        if let Some(time) = announcement.display_time.filter(|time| *time >= 0) {
            return time;
        }
        match &announcement.element.element_type {
            ElementType::Animation(number) => match animations.get(*number) {
                Some(animation) => self.time_of_action(animation),
                None => 0,
            },
            ElementType::Static(_) if self.is_a_call() => 0,
            ElementType::Static(_) => FOREVER,
            ElementType::Text { .. } | ElementType::None => 0,
        }
    }

    /// How long one play of `animation` shows this kind for.
    fn time_of_action(self, animation: &Animation) -> i32 {
        if let Some(time) = animation.total_time() {
            return i32::try_from(time).unwrap_or(i32::MAX);
        }
        let Some((last, before)) = animation.elements().split_last() else {
            return 0;
        };
        if !self.is_a_call() || last.duration != ElementDuration::Forever {
            return FOREVER;
        }
        let mut time: i32 = 0;
        for element in before {
            match element.duration {
                ElementDuration::Ticks(ticks) => time = time.saturating_add(i32::try_from(ticks).unwrap_or(i32::MAX)),
                ElementDuration::Forever => return FOREVER,
            }
        }
        time
    }
}

/// One announcement showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShownAnnouncement {
    pub kind: AnnouncementKind,
    /// Ticks it has shown.
    pub age: i32,
    /// Ticks it shows for, or [`FOREVER`].
    pub time: i32,
    pub animation: AnimationState,
}

impl ShownAnnouncement {
    /// `kind` on its first tick, unless it draws nothing or shows for no time.
    fn starting(kind: AnnouncementKind, round: &FightScreenRound, animations: &AnimationFile) -> Option<Self> {
        let announcement = kind.of(round);
        let time = kind.time_shown(announcement, animations);
        (announcement.element.draws_something() && time != 0).then(|| Self {
            kind,
            age: 0,
            time,
            animation: AnimationState::new(),
        })
    }

    /// Whether it shows until something clears it.
    pub fn lasts_forever(&self) -> bool {
        self.time == FOREVER
    }
}

/// The announcements showing, oldest first. They step on every tick, slowed or paused, with the
/// screen and not the fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Announcements {
    shown: [Option<ShownAnnouncement>; ANNOUNCEMENTS_SHOWN],
}

/// Whether `shown`, which doesn't last for ever and shows `announcement`, has shown for its time
/// and goes on this step, before it would be drawn again.
///
/// Follows Ikemen-GO, which counts an announcement's ticks from 1 on the first it is drawn, and
/// ends it on the tick its count reaches a written `displaytime`, so one of N ticks is drawn on
/// N - 1 of them; one shown for its action ends once the action has played through, after as many
/// ticks as the action lasts.
fn is_over(shown: &ShownAnnouncement, announcement: &Announcement) -> bool {
    let counted_from_one = shown.age + 1;
    if announcement.display_time.is_some_and(|time| time >= 0) {
        counted_from_one >= shown.time
    } else {
        shown.age >= shown.time
    }
}

impl Announcements {
    pub fn iter(&self) -> impl Iterator<Item = &ShownAnnouncement> {
        self.shown.iter().flatten()
    }

    /// Shows `kind`, unless it is showing already, draws nothing, or shows for no time.
    pub fn show(&mut self, kind: AnnouncementKind, round: &FightScreenRound, animations: &AnimationFile) {
        if self.iter().any(|shown| shown.kind == kind) {
            return;
        }
        let Some(shown) = ShownAnnouncement::starting(kind, round, animations) else {
            return;
        };
        match self.shown.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(shown),
            None => {
                self.shown.rotate_left(1);
                self.shown[ANNOUNCEMENTS_SHOWN - 1] = Some(shown);
            }
        }
    }

    /// What shows as `before` shows `now` in its place, or nothing without one, for what is left of
    /// `now`'s written time, or through its action. Follows Ikemen-GO, whose round end shows the
    /// element of the round's result on each frame.
    pub(crate) fn change(
        &mut self,
        before: AnnouncementKind,
        now: Option<AnnouncementKind>,
        round: &FightScreenRound,
        animations: &AnimationFile,
    ) {
        if now == Some(before) {
            return;
        }
        let Some(slot) = self
            .shown
            .iter_mut()
            .find(|slot| slot.is_some_and(|shown| shown.kind == before))
        else {
            return;
        };
        let age = slot.map_or(0, |shown| shown.age);
        *slot = now.and_then(|kind| ShownAnnouncement::starting(kind, round, animations));
        if let Some(shown) = slot {
            if shown.kind.of(round).display_time.is_some_and(|time| time >= 0) {
                shown.age = age;
            }
        }
    }

    /// One tick more of each, and those whose time is up go.
    pub(crate) fn step(&mut self, round: &FightScreenRound, animations: &AnimationFile) {
        for slot in &mut self.shown {
            let Some(shown) = slot else { continue };
            let announcement = shown.kind.of(round);
            if !shown.lasts_forever() && is_over(shown, announcement) {
                *slot = None;
                continue;
            }
            shown.age += 1;
            announcement.element.step_kept_picture(animations, &mut shown.animation);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.shown = Default::default();
    }
}

/// Which announcement, then the round or side it is for.
impl crate::StateDigest for AnnouncementKind {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let (number, value) = match self {
            Self::NumberedRound(index) => (0, *index as u64),
            Self::Round(round) => (1, i64::from(*round) as u64),
            Self::Fight => (2, 0),
            Self::KnockOut => (3, 0),
            Self::DoubleKnockOut => (4, 0),
            Self::TimeOver => (5, 0),
            Self::Win(side) => (6, *side as u64),
            Self::TeamWin(side) => (7, *side as u64),
            Self::Draw => (8, 0),
        };
        hasher.write_word(number);
        hasher.write_word(value);
    }
}
crate::digest_fields!(ShownAnnouncement {
    kind,
    age,
    time,
    animation
});
crate::digest_fields!(Announcements { shown });

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;
    use crate::FightScreenDefinition;

    fn definition() -> FightScreenDefinition {
        FightScreenDefinition::from_text(
            "fight.def",
            &TextFile::parse(
                "[Round]\nround.default.font = 1,0\nround.default.text = Round %i\n\
                 round.default.displaytime = 3\nfight.anim = 80\nwin.font = 1,0\nwin.text = %s\n\
                 win.displaytime = -1\n[Begin Action 80]\n0,0, 0,0, 2\n0,1, 0,0, 3\n",
            ),
        )
    }

    /// An announcement drawing `element_type`, with `display_time` as read.
    fn announcement(element_type: ElementType, display_time: Option<i32>) -> Announcement {
        Announcement {
            element: mugen_elements::ElementDefinition {
                element_type,
                ..Default::default()
            },
            display_time,
        }
    }

    fn text() -> ElementType {
        ElementType::Text {
            font: Default::default(),
            text: "Round %i".to_string(),
        }
    }

    #[test]
    fn each_shows_for_its_written_time_and_a_lone_sprite_until_cleared() {
        let animations = AnimationFile::default();
        let sprite = ElementType::Static(mugen_sprites::SpriteId::new(0, 0));
        let written = announcement(text(), Some(3));
        assert_eq!(AnnouncementKind::Fight.time_shown(&written, &animations), 3);
        let below_zero = announcement(text(), Some(-1));
        assert_eq!(
            AnnouncementKind::Win(0).time_shown(&below_zero, &animations),
            0,
            "text leaves its time to an action it hasn't"
        );
        let lone_sprite = announcement(sprite, Some(-1));
        assert_eq!(
            AnnouncementKind::KnockOut.time_shown(&lone_sprite, &animations),
            FOREVER
        );
        assert_eq!(
            AnnouncementKind::Fight.time_shown(&lone_sprite, &animations),
            0,
            "a call is over at its last element"
        );
        let shown = ShownAnnouncement {
            kind: AnnouncementKind::KnockOut,
            age: 0,
            time: FOREVER,
            animation: AnimationState::new(),
        };
        assert!(shown.lasts_forever());
    }

    #[test]
    fn an_action_the_file_lacks_shows_only_for_a_written_time() {
        let animations = AnimationFile::default();
        let missing = announcement(ElementType::Animation(80), None);
        assert_eq!(AnnouncementKind::Fight.time_shown(&missing, &animations), 0);
        let written = announcement(ElementType::Animation(80), Some(45));
        assert_eq!(AnnouncementKind::Fight.time_shown(&written, &animations), 45);
    }

    #[test]
    fn an_action_shows_for_one_play_or_until_cleared() {
        let animations = AnimationFile::from_text(&TextFile::parse(
            "[Begin Action 80]\n0,0, 0,0, 2\n0,1, 0,0, 3\n\
             [Begin Action 81]\n0,0, 0,0, 2\n0,1, 0,0, 3\n0,2, 0,0, -1\n",
        ));
        let ends = announcement(ElementType::Animation(80), None);
        assert_eq!(AnnouncementKind::Fight.time_shown(&ends, &animations), 5, "one play");
        let stays = announcement(ElementType::Animation(81), Some(-1));
        assert_eq!(AnnouncementKind::KnockOut.time_shown(&stays, &animations), FOREVER);
        assert_eq!(
            AnnouncementKind::Round(1).time_shown(&stays, &animations),
            5,
            "until the call reaches its last element"
        );
    }

    #[test]
    fn one_already_showing_isnt_shown_twice() {
        let definition = definition();
        let mut announcements = Announcements::default();
        for _ in 0..2 {
            announcements.show(AnnouncementKind::Fight, &definition.round, &definition.animations);
        }
        assert_eq!(announcements.iter().count(), 1);
    }

    /// The ticks `kind` is drawn on: those after which it is still shown.
    fn ticks_drawn(kind: AnnouncementKind, definition: &FightScreenDefinition) -> usize {
        let mut announcements = Announcements::default();
        announcements.show(kind, &definition.round, &definition.animations);
        let mut drawn = 0;
        for _ in 0..100 {
            announcements.step(&definition.round, &definition.animations);
            if announcements.iter().count() == 0 {
                break;
            }
            drawn += 1;
        }
        drawn
    }

    #[test]
    fn a_displaytime_of_n_is_drawn_on_n_less_one_ticks_and_an_action_for_its_length() {
        let definition = definition();
        assert_eq!(definition.round.round_default.display_time, Some(3));
        assert_eq!(ticks_drawn(AnnouncementKind::Round(1), &definition), 2);
        assert_eq!(
            ticks_drawn(AnnouncementKind::Fight, &definition),
            5,
            "one play of 2 and 3"
        );
    }

    #[test]
    fn one_that_lasts_for_ever_stays_until_cleared() {
        let definition = FightScreenDefinition::from_text(
            "fight.def",
            &TextFile::parse("[Round]\nKO.anim = 81\n[Begin Action 81]\n0,0, 0,0, 2\n0,1, 0,0, -1\n"),
        );
        let mut announcements = Announcements::default();
        announcements.show(AnnouncementKind::KnockOut, &definition.round, &definition.animations);
        for _ in 0..100 {
            announcements.step(&definition.round, &definition.animations);
        }
        assert_eq!(announcements.iter().count(), 1);
        announcements.clear();
        assert_eq!(announcements.iter().count(), 0);
    }
}
