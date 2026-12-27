//! The leave choice through the game's input, with two games on the same files in memory.

use netplay::{ScriptedTransport, TransportEvent, TransportScript};

use super::*;
use crate::online::{engine_version, OnlineFight, OnlinePage, OnlineView};

struct Pair {
    host: SessionHost,
    transport: ScriptedTransport,
    other: Box<RetroMugenGame>,
    here: Box<RetroMugenGame>,
}

const DOWN: FrameInput = FrameInput {
    held: [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY],
    ..FrameInput::NONE
};

impl Pair {
    fn fighting() -> Option<Self> {
        if engine_version().is_none() {
            eprintln!("this build doesn't know its engine version, so it isn't offered online play; skipping");
            return None;
        }
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        add_fight_files(&mut host.files);
        let [other, here] = [1, 2].map(|seed| {
            let mut game = Box::new(RetroMugenGame::new(seed));
            game.set_online_transport_available(true);
            game.set_online_service(Some("scripted".to_string()));
            game
        });
        let mut pair = Self {
            host,
            transport: ScriptedTransport::new(1, TransportScript::PERFECT),
            other,
            here,
        };
        // Walk to Online. South chooses it, accepts the notice, chooses Quick match and picks.
        for frame in 0..10 * TICKS_PER_SECOND {
            if [&pair.other, &pair.here]
                .iter()
                .all(|game| matches!(game.screen(), Screen::Fight(_)))
            {
                return Some(pair);
            }
            for game in [&mut pair.other, &mut pair.here] {
                let input = match game.screen() {
                    _ if frame % 2 == 1 => FrameInput::NONE,
                    Screen::Title(_) if title_item(game) != MainMenuOption::Online => DOWN,
                    Screen::Title(_) | Screen::Online(_) | Screen::Select(_) => pad_south(),
                    _ => FrameInput::NONE,
                };
                pair.host.frame(game, input);
            }
            pair.transport.step(&mut pair.other.online, &mut pair.here.online);
        }
        panic!("the games took over ten seconds to reach the fight");
    }

    fn hold(&mut self, input: FrameInput, frames: u32) {
        for _ in 0..frames {
            self.host.frame(&mut self.other, FrameInput::NONE);
            self.host.frame(&mut self.here, input);
            self.transport.step(&mut self.other.online, &mut self.here.online);
        }
    }

    fn fight(&self) -> &OnlineFight {
        match self.here.screen() {
            Screen::Fight(state) if !state.paused => &state.online.as_ref().unwrap().fight,
            _ => panic!("the fight should be running"),
        }
    }

    fn choice(&self) -> Option<&'static str> {
        self.here.online_overlay().and_then(OnlineView::selected)
    }
}

// One frame to press, then just over a second: TICK rounds down to whole nanoseconds.
const LONG_HOLD: u32 = 1 + TICKS_PER_SECOND + 1;

#[test]
fn holding_start_on_the_local_pad_asks_before_leaving() {
    let Some(mut pair) = Pair::fighting() else { return };
    pair.hold(pad_start(), LONG_HOLD - 1);
    assert_eq!(pair.choice(), None, "less than a second since the press");
    pair.hold(pad_start(), 1);
    assert_eq!(pair.choice(), Some("Keep playing"));
    assert!(pair.other.online_overlay().is_none());

    let opened = pair.fight().current_tick();
    pair.hold(pad_start().union(DOWN), 1);
    assert_eq!(pair.choice(), Some("Keep playing"));
    pair.hold(pad_start().union(pad_south()), LONG_HOLD);
    assert_eq!(pair.choice(), Some("Keep playing"), "let go of Start first");
    let fight = pair.fight();
    assert!(fight.confirmed_tick().is_some_and(|tick| tick > opened));
    assert!(fight
        .confirmed_inputs(opened..u32::MAX)
        .all(|input| input.buttons[fight.local_seat()].is_empty()));
    pair.hold(pad_south(), 1);
    assert_eq!(pair.choice(), Some("Keep playing"), "South was already held");
    pair.hold(pad_east(), 1);
    assert_eq!(pair.choice(), None);
    assert!(!pair.here.state().online.as_ref().unwrap().buttons_held_back);

    pair.hold(pad_start(), LONG_HOLD);
    pair.hold(FrameInput::NONE, 1);
    pair.hold(DOWN, 1);
    assert_eq!(pair.choice(), Some("Leave"));
    pair.hold(pad_south(), 1);
    assert!(matches!(pair.here.screen(), Screen::Online(screen) if screen.page == OnlinePage::Menu));
}

#[test]
fn only_an_unbroken_hold_on_the_first_pad_asks() {
    let Some(mut pair) = Pair::fighting() else { return };
    pair.hold(pad_start(), 1);
    assert_eq!(pair.choice(), None);
    pair.hold(pad_east(), 1);
    assert_eq!(pair.choice(), None, "East is a fighter's button");

    // The first pad goes away. The second pad's Start keeps Pause held.
    pair.hold(pad_start(), TICKS_PER_SECOND / 2);
    let other_start = FrameInput {
        pad_pause_held: [false, true],
        ..pad_start()
    };
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    for input in [other_start, pause, pad_button(PlayerButton::Start, false)] {
        pair.hold(input, LONG_HOLD);
        assert_eq!(pair.choice(), None);
    }

    // East and the fighter's Start still reach the session.
    let fight = pair.fight();
    for button in [PlayerButton::B, PlayerButton::Start] {
        assert!(fight
            .confirmed_inputs(0..u32::MAX)
            .any(|input| input.buttons[fight.local_seat()].contains(button)));
    }

    pair.hold(pad_start(), LONG_HOLD);
    assert_eq!(pair.choice(), Some("Keep playing"));
    pair.hold(pad_start().union(EXIT), 1);
    pair.hold(pad_start(), LONG_HOLD);
    assert_eq!(pair.choice(), None, "the same hold can't ask again");
    pair.hold(EXIT, 1);
    assert_eq!(
        pair.choice(),
        Some("Keep playing"),
        "Esc or Android Back still asks at once"
    );
    pair.hold(pad_south(), 1);
    assert_eq!(pair.choice(), None);
}

#[test]
fn losing_the_other_player_ends_the_fight_even_as_start_is_held() {
    let Some(mut pair) = Pair::fighting() else { return };
    pair.hold(pad_start(), LONG_HOLD - 1);
    pair.here.online.deliver(TransportEvent::PeerLeft).unwrap();
    pair.hold(pad_start(), 1);
    assert!(matches!(pair.here.screen(), Screen::Online(screen) if screen.page == OnlinePage::Message));
    assert!(pair.here.online_overlay().is_none());
}
