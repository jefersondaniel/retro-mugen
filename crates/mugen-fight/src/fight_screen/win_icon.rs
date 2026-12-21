//! [`FightScreenWinIcons`]: one side's part of `[WinIcon]`, the rounds it has won.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

use crate::MatchScore;

/// How a round was won, which is the icon it shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum WinIcon {
    /// `n`: by a normal attack.
    Normal,
    /// `s`: by a special attack.
    Special,
    /// `h`: by a hyper attack.
    Hyper,
    /// `throw`: by a normal throw.
    Throw,
    /// `c`: by damage through a guard.
    Cheese,
    /// `t`: by having more life when time ran out.
    Time,
    /// `suicide`: the loser lost its life by itself.
    Suicide,
    /// `teammate`: the loser was beaten by its own side.
    Teammate,
}

impl WinIcon {
    /// Every icon, in the order of [`FightScreenWinIcons::icons`].
    pub const ALL: [Self; 8] = [
        Self::Normal,
        Self::Special,
        Self::Hyper,
        Self::Throw,
        Self::Cheese,
        Self::Time,
        Self::Suicide,
        Self::Teammate,
    ];

    /// The keys after a side's name.
    const fn key(self) -> &'static str {
        match self {
            Self::Normal => "n",
            Self::Special => "s",
            Self::Hyper => "h",
            Self::Throw => "throw",
            Self::Cheese => "c",
            Self::Time => "t",
            Self::Suicide => "suicide",
            Self::Teammate => "teammate",
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// `useiconupto` when it isn't written. Follows Ikemen-GO. It has no highest value.
const DEFAULT_ICONS_SHOWN: i32 = 4;

/// One side's win icons.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenWinIcons {
    /// `pos`, in motif pixels.
    pub position: IVec2,
    /// `iconoffset`: from one icon to the next.
    pub icon_offset: IVec2,
    /// `bg0`: what shows where each win can go.
    pub background: ElementDefinition,
    /// `counter`: the number of wins, shown instead of icons past `useiconupto`.
    pub counter: ElementDefinition,
    /// One per [`WinIcon`], in its order.
    pub icons: [ElementDefinition; WinIcon::ALL.len()],
    /// `perfect`: drawn over the icon of a round won without losing life.
    pub perfect: ElementDefinition,
}

impl FightScreenWinIcons {
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        let element = |name: &str| ElementDefinition::from_section(section, &format!("{player}.{name}"));
        Self {
            position: section.get_or(&format!("{player}.pos"), IVec2::ZERO),
            icon_offset: section.get_or(&format!("{player}.iconoffset"), IVec2::ZERO),
            background: element("bg0"),
            counter: element("counter"),
            icons: WinIcon::ALL.map(|icon| element(icon.key())),
            perfect: element("perfect"),
        }
    }

    /// Where its first icon is drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }

    /// Where icon `index`, from 0, is drawn from.
    pub fn icon_anchor(&self, index: usize) -> Vec2 {
        self.anchor() + self.icon_offset.as_vec2() * index as f32
    }

    pub fn icon(&self, icon: WinIcon) -> &ElementDefinition {
        &self.icons[icon.index()]
    }
}

/// What a side's win icons show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WinIconPlaces {
    /// How many places show `bg0`.
    pub places: i32,
    /// Whether the count shows, in place of the icons.
    pub counted: bool,
}

impl WinIconPlaces {
    /// For `side` with `score`, showing icons up to `shown_up_to` wins. Follows Ikemen-GO: `bg0`
    /// shows at a place for each win needed, up to `useiconupto`, whatever the wins; an icon shows
    /// for each win while the side has no more than `useiconupto` of them, and past that the count
    /// shows in their place.
    pub fn of(score: &MatchScore, side: usize, shown_up_to: i32) -> Self {
        Self {
            places: Self::most(score.wins_needed[side], shown_up_to),
            counted: score.won_rounds[side].count() > shown_up_to,
        }
    }

    /// The most places a side needing `wins_needed` wins shows, showing icons up to `shown_up_to`
    /// wins: every place where `bg0` or an icon can show.
    pub fn most(wins_needed: i32, shown_up_to: i32) -> i32 {
        shown_up_to.min(wins_needed).max(0)
    }
}

/// Where each kind of icon of a side is in its animation. Follows Ikemen-GO: the icons of a kind
/// share one animation, which starts again as a round is won with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WinIconsState {
    pub icons: [ElementState; WinIcon::ALL.len()],
    pub perfect: ElementState,
    /// `bg0`, behind every place, and the count, when they are animations.
    pub background: ElementState,
    pub counter: ElementState,
    /// The wins a text count writes: the side's wins now, on every tick. Follows Ikemen-GO.
    pub written_wins: i32,
}

impl WinIconsState {
    /// One tick of `side`'s icons, as `score` has them. Follows Ikemen-GO: every kind, the
    /// perfect mark, `bg0` and the count move on every tick the fight screen steps, whether or
    /// not `NoBarDisplay` hides it or a place shows them; a round just won starts its kind again,
    /// and the perfect mark with it when it was perfect; and fewer wins, as a new match starts,
    /// start every picture again.
    pub(crate) fn step(
        &mut self,
        icons: &FightScreenWinIcons,
        score: &MatchScore,
        side: usize,
        animations: &AnimationFile,
    ) {
        let wins = score.won_rounds[side].count();
        if wins < self.written_wins {
            *self = Self::default();
        } else if wins > self.written_wins {
            if let Some(won) = score.won_rounds[side].as_slice().last() {
                self.icons[won.icon.index()] = ElementState::new();
                if won.perfect {
                    self.perfect = ElementState::new();
                }
            }
        }
        self.written_wins = wins;
        for (icon, state) in icons.icons.iter().zip(&mut self.icons) {
            icon.step_animation(animations, state);
        }
        icons.perfect.step_animation(animations, &mut self.perfect);
        icons.background.step_animation(animations, &mut self.background);
        icons.counter.step_animation(animations, &mut self.counter);
    }
}

/// `useiconupto`: past this many wins, a side shows its count instead of icons. Follows
/// Ikemen-GO: as written, 4 when it isn't.
pub(crate) fn read_icons_shown(section: &TextSection) -> i32 {
    section.get_or("useiconupto", DEFAULT_ICONS_SHOWN)
}

crate::digest_variants!(WinIcon {
    Normal => 0,
    Special => 1,
    Hyper => 2,
    Throw => 3,
    Cheese => 4,
    Time => 5,
    Suicide => 6,
    Teammate => 7,
});
crate::digest_fields!(WinIconsState {
    icons,
    perfect,
    background,
    counter,
    written_wins,
});

#[cfg(test)]
mod tests {
    use mugen_elements::ElementType;
    use mugen_sprites::SpriteId;
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn reads_each_icon() {
        let file = TextFile::parse(
            "[WinIcon]\np2.pos = 696,30\np2.iconoffset = 24,0\np2.bg0.spr = 120,0\np2.t.spr = 105,0\n\
             p2.throw.spr = 103,0\np2.perfect.spr = 110,0\nuseiconupto = 12\n",
        );
        let section = file.section("WinIcon").unwrap();
        let icons = FightScreenWinIcons::from_section(section, "p2");
        assert_eq!(icons.icon_anchor(2), Vec2::new(744.0, 30.0));
        assert_eq!(
            icons.icon(WinIcon::Time).element_type,
            ElementType::Static(SpriteId::new(105, 0))
        );
        assert_eq!(
            icons.icon(WinIcon::Throw).element_type,
            ElementType::Static(SpriteId::new(103, 0))
        );
        assert!(icons.perfect.draws_something());
        assert!(!icons.icon(WinIcon::Normal).draws_something());
        assert_eq!(read_icons_shown(section), 12, "useiconupto has no highest value");
    }

    #[test]
    fn useiconupto_is_4_unless_written() {
        assert_eq!(read_icons_shown(&TextSection::default()), DEFAULT_ICONS_SHOWN);
        assert_eq!(DEFAULT_ICONS_SHOWN, 4);
    }

    /// A match where each side needs `needed` wins and the first has `wins`.
    fn score(needed: i32, wins: i32) -> MatchScore {
        let mut score = MatchScore {
            wins_needed: [needed; crate::SIDE_COUNT],
            ..MatchScore::new(&crate::Teams::versus(), [0; crate::SIDE_COUNT])
        };
        for _ in 0..wins {
            score.won_rounds[0].push(crate::WonRound::with(WinIcon::Normal));
        }
        score
    }

    #[test]
    fn a_place_shows_for_each_win_needed_up_to_useiconupto_and_the_count_past_it() {
        let places = |needed, wins, shown_up_to| {
            let places = WinIconPlaces::of(&score(needed, wins), 0, shown_up_to);
            (places.places, places.counted)
        };
        assert_eq!(places(2, 0, 4), (2, false));
        assert_eq!(places(2, 2, 4), (2, false));
        assert_eq!(places(6, 4, 4), (4, false), "at most useiconupto places");
        assert_eq!(places(6, 5, 4), (4, true), "the places stay behind the count");
        assert_eq!(places(3, 1, 0), (0, true));
        assert_eq!(places(3, 0, -2), (0, true), "no places below none");
    }

    #[test]
    fn with_a_large_useiconupto_every_win_shows_its_icon() {
        const SHOWN_UP_TO: i32 = 40;
        for wins in 0..=SHOWN_UP_TO {
            let places = WinIconPlaces::of(&score(SHOWN_UP_TO, wins), 0, SHOWN_UP_TO);
            assert_eq!(places.places, SHOWN_UP_TO, "a place for each win needed");
            assert!(!places.counted, "{wins} wins show as icons");
        }
    }

    #[test]
    fn the_count_shows_exactly_once_the_wins_pass_useiconupto() {
        // A side that can win without end, as one facing survival's endless team.
        let without_end = i32::MAX;
        for shown_up_to in [0, 1, 4, 9, 25] {
            for wins in 0..=shown_up_to + 3 {
                let places = WinIconPlaces::of(&score(without_end, wins), 0, shown_up_to);
                assert_eq!(
                    places.counted,
                    wins > shown_up_to,
                    "{wins} wins, useiconupto {shown_up_to}"
                );
                assert_eq!(places.places, shown_up_to);
            }
        }
    }
}
