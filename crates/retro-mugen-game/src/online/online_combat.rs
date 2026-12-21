//! [`OnlineCombat`]: what the combat screen holds while its fight is played online, and what it
//! leaves there for the game's flow after each tick.

use mugen_input::ButtonSet;
use netplay::{AdvanceReport, DatagramBytes};

use crate::fight_tick::FightTick;
use crate::online::online_fight::OnlineFight;

/// An online fight with the time the game's flow gives it and what its last tick left: the
/// datagram to send, what the session reported, and whether the person here asked to leave.
#[derive(Clone, PartialEq, Debug)]
pub struct OnlineCombat {
    pub fight: OnlineFight,
    /// Milliseconds since the match began, which the game's flow moves on before each tick.
    pub now_milliseconds: u64,
    /// The datagram the last tick wrote, for the game's flow to send.
    pub outgoing: DatagramBytes,
    /// What the session reported on the last tick, events included.
    pub last_report: Option<AdvanceReport>,
    /// Esc or the host's back button was pressed on the last tick. An online fight doesn't stop
    /// for it: the game's flow asks first.
    pub leave_pressed: bool,
}

impl OnlineCombat {
    pub fn new(fight: OnlineFight) -> Self {
        Self {
            fight,
            now_milliseconds: 0,
            outgoing: DatagramBytes::new(),
            last_report: None,
            leave_pressed: false,
        }
    }

    /// Runs the tick that is due with `local_held` on the local seat.
    pub fn tick(&mut self, local_held: ButtonSet, fight_tick: FightTick) -> AdvanceReport {
        let report = self
            .fight
            .tick(self.now_milliseconds, local_held, fight_tick, &mut self.outgoing);
        self.last_report = Some(report);
        report
    }
}
