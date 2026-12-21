//! [`AnnouncementsView`]: what a round announces.
//!
//! Follows Ikemen-GO: each announcement is drawn on its own `layerno`, over the rest of the fight
//! screen of that layer, and a draw is written as it is.

use engine::Renderer;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fight::{AnnouncementKind, Announcements, FightScreenLayer, FightScreenRound, NUMBERED_ROUNDS, SIDE_COUNT};

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView};
use crate::views::fight_screen_view::{drawn_layer, layer_index, FIGHT_SCREEN_LAYER_COUNT};

/// The rounds whose call is made ready with the fight. A later one, which only draws can lead
/// to, is made when it comes, with its letters already loaded.
const ROUNDS_PREPARED: i32 = 9;
/// What every number is written with, to load their letters ahead.
const ALL_DIGITS: &str = "0123456789";

/// One announcement, made ready.
struct AnnouncementItem {
    kind: AnnouncementKind,
    /// For a side's win, or a draw, the member of the team it names, by member index.
    member: Option<usize>,
    view: ElementView,
    /// The layer it is drawn on.
    layer: FightScreenLayer,
    shown: bool,
}

impl AnnouncementItem {
    /// The side whose members it names, for a win. A draw names no one.
    fn named_side(&self) -> Option<usize> {
        match self.kind {
            AnnouncementKind::Win(side) | AnnouncementKind::TeamWin(side) => Some(side),
            _ => None,
        }
    }
}

/// What each side's win writes, by the member of its team fighting: its leader's and its
/// partner's names in Simul, else the one name of whoever won.
pub(crate) type WinNames = [Vec<Vec<String>>; SIDE_COUNT];

/// Every announcement a fight can make, made hidden when the fight is prepared, so that showing
/// one uploads nothing.
pub(crate) struct AnnouncementsView {
    /// The layers announcements are drawn on, by `layerno`.
    layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    items: Vec<AnnouncementItem>,
}

impl AnnouncementsView {
    /// Makes every announcement, hidden, each on the one of `layers`, by `layerno`, that it names.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        mut layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
        source: ElementSource,
        round: &FightScreenRound,
        win_names: WinNames,
    ) -> anyhow::Result<Self> {
        let mut kinds: Vec<AnnouncementKind> = (0..NUMBERED_ROUNDS).map(AnnouncementKind::NumberedRound).collect();
        kinds.extend((1..=ROUNDS_PREPARED).map(AnnouncementKind::Round));
        kinds.extend([
            AnnouncementKind::Fight,
            AnnouncementKind::KnockOut,
            AnnouncementKind::DoubleKnockOut,
            AnnouncementKind::TimeOver,
            AnnouncementKind::Draw,
        ]);
        let mut items = Vec::new();
        for kind in kinds {
            let text = numbered_text(round, kind);
            items.extend(make_item(renderer, images, &mut layers, source, round, kind, text)?);
        }
        for (side, names) in win_names.iter().enumerate() {
            make_named(renderer, images, &mut layers, source, round, side, names, &mut items)?;
        }
        let default = &round.round_default.element;
        if let (Some(font), Some(layer)) = (default.font(), drawn_layer(default)) {
            // The letters of every round's number, for those made later.
            let digits = ElementDefinition {
                element_type: ElementType::Text {
                    font,
                    text: ALL_DIGITS.to_string(),
                },
                ..default.clone()
            };
            let layer = &mut layers[layer_index(layer)];
            ElementView::create_on_layer(renderer, images, layer, source, &digits, round.anchor())?.remove(renderer)?;
        }
        Ok(Self { layers, items })
    }

    /// Writes again what names `side`'s members, by member, with `win_names`. Another character
    /// has taken a member's place, as survival's next member of the computer's team does.
    pub(crate) fn rename_wins(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: ElementSource,
        round: &FightScreenRound,
        side: usize,
        win_names: &[Vec<String>],
    ) -> anyhow::Result<()> {
        let mut index = 0;
        while index < self.items.len() {
            if self.items[index].named_side() == Some(side) {
                self.items.remove(index).view.remove(renderer)?;
            } else {
                index += 1;
            }
        }
        make_named(
            renderer,
            images,
            &mut self.layers,
            source,
            round,
            side,
            win_names,
            &mut self.items,
        )
    }

    /// Shows what the round is announcing, a win or a draw naming the members fighting, by
    /// member index for each side, and hides what it no longer is.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: ElementSource,
        round: &FightScreenRound,
        announcements: &Announcements,
        fighting_members: [usize; SIDE_COUNT],
    ) -> anyhow::Result<()> {
        for shown in announcements.iter() {
            if !self.items.iter().any(|item| item.kind == shown.kind) {
                let text = numbered_text(round, shown.kind);
                let item = make_item(renderer, images, &mut self.layers, source, round, shown.kind, text)?;
                self.items.extend(item);
            }
        }
        for item in &mut self.items {
            // Made as the round goes, so nothing else writes a text that waited for a face.
            let layer = &mut self.layers[layer_index(item.layer)];
            item.view.write_waiting_text(renderer, images, layer, source.fonts)?;
            let names_fighting = match (item.named_side(), item.member) {
                (Some(side), Some(member)) => fighting_members[side] == member,
                _ => true,
            };
            let showing = announcements
                .iter()
                .find(|shown| shown.kind == item.kind)
                .filter(|_| names_fighting);
            if item.shown != showing.is_some() {
                item.shown = showing.is_some();
                item.view.set_visible(renderer, item.shown)?;
            }
            if let Some(shown) = showing {
                let element = &item.kind.of(round).element;
                let frame = element.kept_picture_frame(source.animations, &shown.animation);
                item.view.show_frame(renderer, images, source.sprites, frame)?;
            }
        }
        Ok(())
    }
}

/// Makes, hidden, what names `side`'s members, one of each for each member, into `items`.
#[allow(clippy::too_many_arguments)]
fn make_named(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layers: &mut [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    source: ElementSource,
    round: &FightScreenRound,
    side: usize,
    win_names: &[Vec<String>],
    items: &mut Vec<AnnouncementItem>,
) -> anyhow::Result<()> {
    for (member, names) in win_names.iter().enumerate() {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // A side of two wins with `win2`, which writes both their names.
        let kind = match names.len() {
            0 | 1 => AnnouncementKind::Win(side),
            _ => AnnouncementKind::TeamWin(side),
        };
        let writes = matches!(kind.of(round).element.element_type, ElementType::Text { .. });
        let text = if writes { round.win_text(&names) } else { None };
        if let Some(mut item) = make_item(renderer, images, layers, source, round, kind, text)? {
            item.member = Some(member);
            items.push(item);
        }
    }
    Ok(())
}

/// The text of `round.default` for its round, which has the round's number in it.
fn numbered_text(round: &FightScreenRound, kind: AnnouncementKind) -> Option<String> {
    match kind {
        AnnouncementKind::Round(number) => round.round_text(number),
        _ => None,
    }
}

/// Makes `kind`, hidden, writing `text` instead of its own when it is text: the round's number or
/// the winners' names are in it. `None` when it draws nothing.
fn make_item(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layers: &mut [DrawLayer; FIGHT_SCREEN_LAYER_COUNT],
    source: ElementSource,
    round: &FightScreenRound,
    kind: AnnouncementKind,
    text: Option<String>,
) -> anyhow::Result<Option<AnnouncementItem>> {
    let announcement = kind.of(round);
    let (true, Some(layer)) = (
        announcement.element.draws_something(),
        drawn_layer(&announcement.element),
    ) else {
        return Ok(None);
    };
    let element = match (text, &announcement.element.element_type) {
        (Some(text), ElementType::Text { font, .. }) => ElementDefinition {
            element_type: ElementType::Text { font: *font, text },
            ..announcement.element.clone()
        },
        _ => announcement.element.clone(),
    };
    let view = ElementView::create_on_layer(
        renderer,
        images,
        &mut layers[layer_index(layer)],
        source,
        &element,
        round.anchor(),
    )?;
    Ok(Some(AnnouncementItem {
        kind,
        member: None,
        view,
        layer,
        shown: false,
    }))
}

#[cfg(test)]
#[path = "announcements_view_tests.rs"]
mod announcements_view_tests;
