//! Two match flows against each other over the scripted transport: the whole match, every way it
//! ends, and what a peer may not send.

mod support;

use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use netplay::match_flow::{
    AFTER_TIMEOUT_MILLISECONDS, AGREEING_TIMEOUT_MILLISECONDS, GREETING_TIMEOUT_MILLISECONDS,
    LOADING_TIMEOUT_MILLISECONDS, PICKING_TIMEOUT_MILLISECONDS, READY_TIMEOUT_MILLISECONDS,
    RESULT_TIMEOUT_MILLISECONDS, RULES_TIMEOUT_MILLISECONDS,
};
use netplay::rollback::{DEFAULT_INPUT_DELAY, DEFAULT_PREDICTION_WINDOW};
use netplay::{
    AfterChoice, AfterOutcome, ComponentDigest, ConfirmedInput, DifferingData, EndReason, KeyPart, LoadedComponent,
    LoadedDigests, MalformedReplay, MatchActionError, MatchDescription, MatchEvent, MatchFlow, MatchFlowSetup,
    MatchMessage, MatchPhase, MatchResult, MatchRules, MatchSeat, MessageKind, PeerKind, Pick, ProtocolError,
    RefusalReason, ReplayError, ReplayRecord, ScriptedTransport, TransportDesk, TransportEvent, TransportRequest,
    TransportScript, Winner, INPUT_SEATS, MAXIMUM_MESSAGE_LENGTH, MAXIMUM_NAME_LENGTH, WIRE_PROTOCOL_VERSION,
    WIRE_VERSION,
};
use netplay_protocol::{GameDataDigest, MatchKey};

use support::peers::connect;

/// What a step of the scripted transport stands for.
const MILLISECONDS_PER_STEP: u64 = 16;
/// Steps that carry every message there is, and the answers to it, on a perfect transport.
const SETTLE_STEPS: usize = 4;
/// How much earlier than the end of an exchange a phase may have begun.
const EXCHANGE_MILLISECONDS: u64 = MILLISECONDS_PER_STEP * SETTLE_STEPS as u64;
const FIRST: usize = 0;
const SECOND: usize = 1;

fn the_key() -> MatchKey {
    MatchKey {
        protocol_version: WIRE_PROTOCOL_VERSION,
        engine_version: "0.1.0".into(),
        game_data_digest: GameDataDigest::from_bytes([7; 32]),
    }
}

fn character(roster_index: u32, palette: u32) -> Pick {
    Pick {
        roster_index,
        entry_digest: [roster_index as u8; 32],
        palette,
    }
}

fn the_rules() -> MatchRules {
    MatchRules::new(vec![100, 99, 1]).unwrap()
}

const STAGE: u32 = 2;

/// The description of the `match_sequence`th match of the connection, its seed drawn from it.
fn description(match_sequence: u32) -> MatchDescription {
    /// Any odd number makes each match's seed another.
    const SEED_SCATTERING: u64 = 0x9e37_79b9_7f4a_7c15;
    MatchDescription {
        picks: [character(3, 1), character(5, 2)],
        stage: STAGE,
        seed: u64::from(match_sequence).wrapping_mul(SEED_SCATTERING),
        rules: the_rules(),
        input_delay: DEFAULT_INPUT_DELAY,
        prediction_window: DEFAULT_PREDICTION_WINDOW,
        match_sequence,
    }
}

fn digests() -> LoadedDigests {
    LoadedDigests {
        components: LoadedComponent::ALL
            .iter()
            .enumerate()
            .map(|(index, component)| ComponentDigest {
                component: *component,
                digest: [index as u8; 32],
            })
            .collect(),
        starting_state: 42,
    }
}

fn result() -> MatchResult {
    MatchResult {
        tick: 3_000,
        digest: 0xfeed,
        winner: Winner::SecondSide,
    }
}

/// Something the game does to a flow, and nothing it needs back.
type FlowAction = fn(&mut MatchFlow, &mut TransportDesk);

/// One stretch of the happy path.
type PairStep = fn(&mut Pair);

/// Two flows, their desks and the transport between them, and what each flow reported.
struct Pair {
    transport: ScriptedTransport,
    desks: [TransportDesk; 2],
    flows: [MatchFlow; 2],
    events: [Vec<MatchEvent>; 2],
}

impl Pair {
    fn new(quick_match: bool) -> Self {
        Self::with_keys(the_key(), the_key(), quick_match)
    }

    fn with_keys(first_key: MatchKey, second_key: MatchKey, quick_match: bool) -> Self {
        let mut transport = ScriptedTransport::new(1, TransportScript::PERFECT);
        let mut desks = [TransportDesk::new(), TransportDesk::new()];
        {
            let [first, second] = &mut desks;
            connect(&mut transport, first, second);
        }
        let setup = |seat, key, name: &str| MatchFlowSetup {
            seat,
            key,
            kind: PeerKind::Person,
            name: name.into(),
            quick_match,
        };
        let first = MatchFlow::new(setup(MatchSeat::First, first_key, "first"), &mut desks[FIRST]).unwrap();
        let second = MatchFlow::new(setup(MatchSeat::Second, second_key, "second"), &mut desks[SECOND]).unwrap();
        Self {
            transport,
            desks,
            flows: [first, second],
            events: [Vec::new(), Vec::new()],
        }
    }

    fn now(&self) -> u64 {
        self.transport.steps() * MILLISECONDS_PER_STEP
    }

    /// Carries everything both sides sent, and what they answer, and keeps their events.
    fn exchange(&mut self) {
        for _ in 0..SETTLE_STEPS {
            let [first, second] = &mut self.desks;
            self.transport.step(first, second);
            let now = self.now();
            for side in [FIRST, SECOND] {
                while let Some(event) = self.desks[side].next_event() {
                    match event {
                        TransportEvent::Message(bytes) => self.flows[side].receive(&bytes, now, &mut self.desks[side]),
                        TransportEvent::PeerLeft => self.flows[side].peer_left(),
                        _ => {}
                    }
                }
                self.keep_events(side);
            }
        }
    }

    fn keep_events(&mut self, side: usize) {
        while let Some(event) = self.flows[side].next_event() {
            self.events[side].push(event);
        }
    }

    /// The events `side` reported since last asked.
    fn take_events(&mut self, side: usize) -> Vec<MatchEvent> {
        self.keep_events(side);
        std::mem::take(&mut self.events[side])
    }

    fn act<Outcome>(
        &mut self,
        side: usize,
        action: impl FnOnce(&mut MatchFlow, &mut TransportDesk) -> Outcome,
    ) -> Outcome {
        action(&mut self.flows[side], &mut self.desks[side])
    }

    /// Hands `side` bytes as if the other peer sent them.
    fn inject(&mut self, side: usize, bytes: &[u8]) {
        let now = self.now();
        self.flows[side].receive(bytes, now, &mut self.desks[side]);
    }

    fn poll(&mut self, side: usize, now: u64) {
        self.flows[side].poll(now, &mut self.desks[side]);
    }

    fn phases(&self) -> [MatchPhase; 2] {
        [self.flows[FIRST].phase(), self.flows[SECOND].phase()]
    }

    fn ended(&mut self, side: usize) -> Option<EndReason> {
        self.take_events(side).into_iter().find_map(|event| match event {
            MatchEvent::Ended(reason) => Some(reason),
            _ => None,
        })
    }

    fn greet(&mut self) {
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::Rules; 2]);
    }

    fn send_rules(&mut self) {
        self.act(FIRST, |flow, desk| flow.send_rules(the_rules(), desk))
            .unwrap();
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::Picking; 2]);
    }

    fn pick_both(&mut self) {
        let [first, second] = description(0).picks;
        self.act(FIRST, |flow, desk| flow.pick(first, desk)).unwrap();
        self.act(SECOND, |flow, desk| flow.pick(second, desk)).unwrap();
        if !self.flows[FIRST].is_quick_match() {
            self.act(FIRST, |flow, desk| flow.pick_stage(STAGE, desk)).unwrap();
        }
        self.exchange();
    }

    fn agree(&mut self, match_sequence: u32) {
        self.act(FIRST, |flow, desk| flow.agree(description(match_sequence), desk))
            .unwrap();
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::Loading; 2]);
    }

    fn load_both(&mut self) {
        self.act(FIRST, |flow, desk| flow.loaded(digests(), desk)).unwrap();
        self.act(SECOND, |flow, desk| flow.loaded(digests(), desk)).unwrap();
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::Ready; 2]);
    }

    fn start(&mut self) {
        self.act(FIRST, |flow, desk| flow.start(desk)).unwrap();
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::Fighting; 2]);
    }

    fn give_results(&mut self) {
        self.act(FIRST, |flow, desk| flow.result(result(), desk)).unwrap();
        self.act(SECOND, |flow, desk| flow.result(result(), desk)).unwrap();
        self.exchange();
        assert_eq!(self.phases(), [MatchPhase::After; 2]);
    }

    fn choose(&mut self, first: AfterChoice, second: AfterChoice) {
        self.act(FIRST, |flow, desk| flow.after(first, desk)).unwrap();
        self.act(SECOND, |flow, desk| flow.after(second, desk)).unwrap();
        self.exchange();
    }

    /// Plays the happy path until both are in `phase`, the events taken.
    fn reach(&mut self, phase: MatchPhase) {
        let steps: [(MatchPhase, PairStep); 8] = [
            (MatchPhase::Greeting, |_| {}),
            (MatchPhase::Rules, Pair::greet),
            (MatchPhase::Picking, Pair::send_rules),
            (MatchPhase::Loading, |pair| {
                pair.pick_both();
                pair.agree(1);
            }),
            (MatchPhase::Ready, Pair::load_both),
            (MatchPhase::Fighting, Pair::start),
            (MatchPhase::After, Pair::give_results),
            (MatchPhase::Agreeing, |pair| {
                pair.choose(AfterChoice::Rematch, AfterChoice::Rematch)
            }),
        ];
        for (reached, step) in steps {
            step(self);
            if reached == phase {
                break;
            }
        }
        assert_eq!(self.phases(), [phase; 2]);
        self.take_events(FIRST);
        self.take_events(SECOND);
    }
}

#[test]
fn a_room_match_from_hello_to_a_rematch_and_new_characters() {
    let mut pair = Pair::new(false);
    pair.exchange();
    assert_eq!(
        pair.take_events(FIRST),
        [MatchEvent::PeerGreeted {
            kind: PeerKind::Person,
            name: "second".into()
        }]
    );
    pair.take_events(SECOND);

    pair.act(FIRST, |flow, desk| flow.send_rules(the_rules(), desk))
        .unwrap();
    pair.exchange();
    assert_eq!(pair.take_events(SECOND), [MatchEvent::RulesReceived(the_rules())]);

    pair.act(FIRST, |flow, desk| flow.move_cursor(4, desk)).unwrap();
    pair.act(SECOND, |flow, desk| flow.move_cursor(9, desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.take_events(FIRST), [MatchEvent::PeerCursorMoved { cell: 9 }]);
    assert_eq!(pair.take_events(SECOND), [MatchEvent::PeerCursorMoved { cell: 4 }]);

    let [first_pick, second_pick] = description(0).picks;
    pair.act(FIRST, |flow, desk| flow.pick(first_pick, desk)).unwrap();
    pair.act(SECOND, |flow, desk| flow.pick(second_pick, desk)).unwrap();
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.agree(description(1), desk)),
        Err(MatchActionError::NotReadyToAgree)
    );
    pair.act(FIRST, |flow, desk| flow.move_stage_cursor(1, desk)).unwrap();
    pair.act(FIRST, |flow, desk| flow.pick_stage(STAGE, desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.take_events(FIRST), [MatchEvent::PeerPicked(second_pick)]);
    assert_eq!(
        pair.take_events(SECOND),
        [
            MatchEvent::PeerPicked(first_pick),
            MatchEvent::StageCursorMoved { index: 1 },
            MatchEvent::StagePicked { index: STAGE },
        ]
    );

    pair.act(FIRST, |flow, desk| flow.agree(description(1), desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.take_events(SECOND), [MatchEvent::Agreed(description(1))]);
    assert_eq!(pair.flows[SECOND].description(), Some(&description(1)));

    pair.act(SECOND, |flow, desk| flow.loaded(digests(), desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.phases(), [MatchPhase::Loading; 2]);
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.start(desk)),
        Err(MatchActionError::WrongPhase(MatchPhase::Loading))
    );
    pair.act(FIRST, |flow, desk| flow.loaded(digests(), desk)).unwrap();
    pair.exchange();
    for side in [FIRST, SECOND] {
        assert_eq!(pair.take_events(side), [MatchEvent::PeerLoaded { difference: None }]);
    }

    pair.start();
    assert_eq!(pair.take_events(SECOND), [MatchEvent::Started]);
    assert!(pair.take_events(FIRST).is_empty());

    pair.give_results();
    for side in [FIRST, SECOND] {
        assert_eq!(
            pair.take_events(side),
            [MatchEvent::PeerResult {
                result: result(),
                equal: true
            }]
        );
    }

    pair.choose(AfterChoice::Rematch, AfterChoice::Rematch);
    for side in [FIRST, SECOND] {
        assert_eq!(
            pair.take_events(side),
            [
                MatchEvent::PeerChoseAfter(AfterChoice::Rematch),
                MatchEvent::AfterDecided(AfterOutcome::Rematch)
            ]
        );
    }
    assert_eq!(pair.phases(), [MatchPhase::Agreeing; 2]);
    pair.agree(2);
    assert_eq!(pair.take_events(SECOND), [MatchEvent::Agreed(description(2))]);
    pair.load_both();
    pair.start();
    pair.give_results();
    pair.take_events(FIRST);
    pair.take_events(SECOND);

    pair.choose(AfterChoice::Rematch, AfterChoice::ChangeCharacters);
    assert_eq!(
        pair.take_events(FIRST),
        [
            MatchEvent::PeerChoseAfter(AfterChoice::ChangeCharacters),
            MatchEvent::AfterDecided(AfterOutcome::ChangeCharacters)
        ]
    );
    assert_eq!(pair.phases(), [MatchPhase::Picking; 2]);
    assert_eq!(pair.flows[SECOND].chosen_pick(MatchSeat::First), None);
    assert_eq!(pair.flows[SECOND].rules(), Some(&the_rules()));
    pair.pick_both();
    pair.agree(3);
    pair.take_events(SECOND);

    pair.act(SECOND, |flow, desk| flow.leave(desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.ended(SECOND), Some(EndReason::Left));
    assert_eq!(pair.ended(FIRST), Some(EndReason::PeerLeft));
}

#[test]
fn a_quick_match_has_no_stage_select() {
    let mut pair = Pair::new(true);
    pair.reach(MatchPhase::Picking);
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.pick_stage(STAGE, desk)),
        Err(MatchActionError::NoStageInQuickMatch)
    );
    pair.pick_both();
    pair.agree(1);
    pair.load_both();

    let mut pair = Pair::new(true);
    pair.reach(MatchPhase::Picking);
    pair.inject(SECOND, &MatchMessage::StagePick { index: STAGE }.encode());
    assert_eq!(
        pair.ended(SECOND),
        Some(EndReason::ProtocolError(ProtocolError::Unexpected(
            MessageKind::StagePick
        )))
    );
}

#[test]
fn a_rematch_in_a_quick_match_may_draw_another_stage() {
    let mut pair = Pair::new(true);
    pair.reach(MatchPhase::Agreeing);
    let redrawn = MatchDescription {
        stage: STAGE + 1,
        ..description(9)
    };
    pair.act(FIRST, |flow, desk| flow.agree(redrawn.clone(), desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.take_events(SECOND), [MatchEvent::Agreed(redrawn)]);
}

#[test]
fn keys_that_differ_end_both_with_the_part_that_differs() {
    let cases = [
        (
            MatchKey {
                engine_version: "0.2.0".into(),
                ..the_key()
            },
            KeyPart::EngineVersion,
        ),
        (
            MatchKey {
                game_data_digest: GameDataDigest::from_bytes([8; 32]),
                ..the_key()
            },
            KeyPart::GameData,
        ),
        (
            MatchKey {
                protocol_version: WIRE_PROTOCOL_VERSION + 1,
                engine_version: "0.2.0".into(),
                ..the_key()
            },
            KeyPart::ProtocolVersion,
        ),
    ];
    for (other_key, part) in cases {
        let mut pair = Pair::with_keys(the_key(), other_key, false);
        pair.exchange();
        assert_eq!(pair.ended(FIRST), Some(EndReason::KeyDiffers(part)));
        assert_eq!(pair.ended(SECOND), Some(EndReason::KeyDiffers(part)));
        assert_eq!(
            pair.act(FIRST, |flow, desk| flow.send_rules(the_rules(), desk)),
            Err(MatchActionError::Ended)
        );
    }
}

#[test]
fn a_hello_of_another_version_still_names_the_part_of_the_key() {
    let mut pair = Pair::new(false);
    let mut hello = MatchMessage::Hello {
        key: MatchKey {
            protocol_version: WIRE_PROTOCOL_VERSION + 1,
            ..the_key()
        },
        kind: PeerKind::Bot,
        name: "from the future".into(),
    }
    .encode();
    hello.extend_from_slice(&[0xff; 7]);
    pair.inject(FIRST, &hello);
    assert_eq!(pair.ended(FIRST), Some(EndReason::KeyDiffers(KeyPart::ProtocolVersion)));
}

#[test]
fn a_long_name_is_cut_on_receipt() {
    let mut pair = Pair::new(false);
    let long_name = "n".repeat(MAXIMUM_NAME_LENGTH * 2);
    pair.inject(
        FIRST,
        &MatchMessage::Hello {
            key: the_key(),
            kind: PeerKind::Bot,
            name: long_name,
        }
        .encode(),
    );
    assert_eq!(
        pair.take_events(FIRST),
        [MatchEvent::PeerGreeted {
            kind: PeerKind::Bot,
            name: "n".repeat(MAXIMUM_NAME_LENGTH)
        }]
    );
}

#[test]
fn loads_that_differ_end_both_naming_the_component() {
    let mut stage_differs = digests();
    stage_differs.components[2].digest = [0xaa; 32];
    let mut first_character_differs = digests();
    first_character_differs.components[0].digest = [0xbb; 32];
    let state_differs = LoadedDigests {
        starting_state: 43,
        ..digests()
    };
    let cases = [
        (stage_differs, DifferingData::Component(LoadedComponent::Stage)),
        (
            first_character_differs,
            DifferingData::Component(LoadedComponent::FirstCharacter),
        ),
        (state_differs, DifferingData::StartingState),
    ];
    for (second_digests, difference) in cases {
        let mut pair = Pair::new(false);
        pair.reach(MatchPhase::Loading);
        pair.act(FIRST, |flow, desk| flow.loaded(digests(), desk)).unwrap();
        pair.act(SECOND, |flow, desk| flow.loaded(second_digests, desk))
            .unwrap();
        pair.exchange();
        for side in [FIRST, SECOND] {
            assert_eq!(
                pair.take_events(side),
                [
                    MatchEvent::PeerLoaded {
                        difference: Some(difference)
                    },
                    MatchEvent::Ended(EndReason::DataDiffers(difference))
                ]
            );
        }
    }
}

#[test]
fn loaded_digests_must_list_each_component_exactly_once() {
    let mut twice = digests();
    twice.components.push(twice.components[0]);
    let mut rules_missing = digests();
    rules_missing
        .components
        .retain(|entry| entry.component != LoadedComponent::Rules);
    let mut stage_instead_of_rules = digests();
    stage_instead_of_rules.components[4].component = LoadedComponent::Stage;
    for wrong in [twice, rules_missing, stage_instead_of_rules] {
        let mut pair = Pair::new(false);
        pair.reach(MatchPhase::Loading);
        assert_eq!(
            pair.act(FIRST, |flow, desk| flow.loaded(wrong.clone(), desk)),
            Err(MatchActionError::MalformedDigests)
        );
        pair.inject(FIRST, &MatchMessage::Loaded(wrong).encode());
        assert_eq!(
            pair.ended(FIRST),
            Some(EndReason::ProtocolError(ProtocolError::Malformed))
        );
    }
}

#[test]
fn seat_one_may_not_send_what_seat_zero_owns() {
    let owner_only = [
        MatchMessage::Rules(the_rules()),
        MatchMessage::StageCursor { index: 1 },
        MatchMessage::StagePick { index: 1 },
        MatchMessage::Agreed(description(1)),
        MatchMessage::Start,
    ];
    for message in owner_only {
        let mut pair = Pair::new(false);
        pair.reach(MatchPhase::Picking);
        let kind = message.kind();
        pair.inject(FIRST, &message.encode());
        assert_eq!(
            pair.ended(FIRST),
            Some(EndReason::ProtocolError(ProtocolError::NotTheOwner(kind)))
        );
        pair.exchange();
        assert_eq!(
            pair.ended(SECOND),
            Some(EndReason::PeerRefused(RefusalReason::ProtocolError))
        );
    }

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Rules);
    assert_eq!(
        pair.act(SECOND, |flow, desk| flow.send_rules(the_rules(), desk)),
        Err(MatchActionError::NotTheOwner)
    );
    assert_eq!(
        pair.act(SECOND, |flow, desk| flow.agree(description(1), desk)),
        Err(MatchActionError::NotTheOwner)
    );
}

#[test]
fn out_of_order_or_disagreeing_messages_end_the_flow() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    pair.inject(SECOND, &MatchMessage::Start.encode());
    assert_eq!(
        pair.ended(SECOND),
        Some(EndReason::ProtocolError(ProtocolError::Unexpected(MessageKind::Start)))
    );

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    pair.pick_both();
    let other_character = MatchDescription {
        picks: [character(3, 1), character(6, 1)],
        ..description(1)
    };
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.agree(other_character.clone(), desk)),
        Err(MatchActionError::DescriptionDisagrees)
    );
    pair.inject(SECOND, &MatchMessage::Agreed(other_character).encode());
    assert_eq!(
        pair.ended(SECOND),
        Some(EndReason::ProtocolError(ProtocolError::DescriptionDisagrees))
    );

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    pair.pick_both();
    let no_window = MatchDescription {
        prediction_window: 0,
        ..description(1)
    };
    pair.inject(SECOND, &MatchMessage::Agreed(no_window).encode());
    assert_eq!(
        pair.ended(SECOND),
        Some(EndReason::ProtocolError(ProtocolError::SettingsOutOfRange))
    );

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    let pick = character(1, 1);
    pair.inject(FIRST, &MatchMessage::Pick(pick).encode());
    pair.inject(FIRST, &MatchMessage::Pick(pick).encode());
    assert_eq!(
        pair.ended(FIRST),
        Some(EndReason::ProtocolError(ProtocolError::Unexpected(MessageKind::Pick)))
    );
}

#[test]
fn malformed_bytes_end_the_flow_without_panicking() {
    let cases: [(Vec<u8>, ProtocolError); 3] = [
        (Vec::new(), ProtocolError::Malformed),
        (vec![0xff; 16], ProtocolError::Malformed),
        (vec![0; MAXIMUM_MESSAGE_LENGTH + 1], ProtocolError::TooLarge),
    ];
    for (bytes, error) in cases {
        let mut pair = Pair::new(false);
        pair.inject(SECOND, &bytes);
        assert_eq!(pair.ended(SECOND), Some(EndReason::ProtocolError(error)));
        pair.exchange();
        assert_eq!(
            pair.ended(FIRST),
            Some(EndReason::PeerRefused(RefusalReason::ProtocolError))
        );
    }

    let messages = [
        MatchMessage::Hello {
            key: the_key(),
            kind: PeerKind::Person,
            name: "é name".into(),
        },
        MatchMessage::Agreed(description(1)),
        MatchMessage::Loaded(digests()),
        MatchMessage::Result(result()),
    ];
    for message in messages {
        let bytes = message.encode();
        assert_eq!(MatchMessage::decode(&bytes), Ok(message));
        for length in 0..bytes.len() {
            assert!(MatchMessage::decode(&bytes[..length]).is_err());
        }
    }

    /// Enough tries to reach every variant and most of their fields.
    const TRIES: usize = 2_000;
    const LONGEST: i32 = 64;
    let mut random = Random::new(5);
    for _ in 0..TRIES {
        let length = random.new_int(0, LONGEST) as usize;
        let bytes: Vec<u8> = (0..length).map(|_| random.new_int(0, 255) as u8).collect();
        for phase in [MatchPhase::Greeting, MatchPhase::Picking] {
            let mut pair = Pair::new(false);
            pair.reach(phase);
            pair.inject(SECOND, &bytes);
        }
    }
}

#[test]
fn each_phase_that_waits_for_the_peer_times_out() {
    let cases = [
        (MatchPhase::Greeting, FIRST, GREETING_TIMEOUT_MILLISECONDS),
        (MatchPhase::Rules, SECOND, RULES_TIMEOUT_MILLISECONDS),
        (MatchPhase::Picking, FIRST, PICKING_TIMEOUT_MILLISECONDS),
        (MatchPhase::Agreeing, SECOND, AGREEING_TIMEOUT_MILLISECONDS),
        (MatchPhase::Loading, SECOND, LOADING_TIMEOUT_MILLISECONDS),
        (MatchPhase::Ready, SECOND, READY_TIMEOUT_MILLISECONDS),
    ];
    for (phase, waiting, timeout) in cases {
        let mut pair = if phase == MatchPhase::Greeting {
            // A peer whose hello never comes.
            let mut pair = Pair::new(false);
            let [_, second] = &mut pair.desks;
            while second.next_request().is_some() {}
            pair
        } else {
            let mut pair = Pair::new(false);
            pair.reach(phase);
            pair
        };
        if phase == MatchPhase::Greeting {
            pair.exchange();
        }
        let began = pair.now();
        pair.poll(waiting, began);
        pair.poll(waiting, began + timeout - EXCHANGE_MILLISECONDS - 1);
        assert!(!pair.flows[waiting].is_ended(), "{phase:?} timed out early");
        pair.poll(waiting, began + timeout);
        assert_eq!(pair.ended(waiting), Some(EndReason::Timeout(phase)), "{phase:?}");
        pair.exchange();
        assert_eq!(
            pair.ended(1 - waiting),
            Some(EndReason::PeerRefused(RefusalReason::Timeout(phase))),
            "{phase:?}"
        );
    }
}

#[test]
fn the_result_and_after_phases_time_out_once_this_peer_has_spoken() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Fighting);
    pair.poll(FIRST, pair.now() + PICKING_TIMEOUT_MILLISECONDS);
    assert!(!pair.flows[FIRST].is_ended(), "the fight is the session's to watch");
    pair.act(FIRST, |flow, desk| flow.result(result(), desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.phases(), [MatchPhase::Result, MatchPhase::Fighting]);
    let began = pair.now();
    pair.poll(SECOND, began + RESULT_TIMEOUT_MILLISECONDS * 2);
    assert!(!pair.flows[SECOND].is_ended(), "the second's fight still runs");
    pair.poll(FIRST, began);
    pair.poll(FIRST, began + RESULT_TIMEOUT_MILLISECONDS);
    assert_eq!(pair.ended(FIRST), Some(EndReason::Timeout(MatchPhase::Result)));

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::After);
    let began = pair.now();
    /// Long enough on the result screen to have timed out had the clock run from its start.
    const SAT_ON_THE_RESULT_SCREEN: u64 = AFTER_TIMEOUT_MILLISECONDS * 5;
    let chosen = began + SAT_ON_THE_RESULT_SCREEN;
    for side in [FIRST, SECOND] {
        pair.poll(side, began);
        pair.poll(side, chosen);
        assert!(!pair.flows[side].is_ended(), "nobody chose yet");
    }
    pair.act(SECOND, |flow, desk| flow.after(AfterChoice::Rematch, desk))
        .unwrap();
    pair.poll(SECOND, chosen);
    pair.poll(SECOND, chosen + AFTER_TIMEOUT_MILLISECONDS - 1);
    assert!(!pair.flows[SECOND].is_ended(), "the wait began with the choice");
    pair.poll(SECOND, chosen + AFTER_TIMEOUT_MILLISECONDS);
    assert_eq!(pair.ended(SECOND), Some(EndReason::Timeout(MatchPhase::After)));
}

#[test]
fn a_peer_result_that_comes_during_the_fight_waits_for_this_one() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Fighting);
    pair.act(FIRST, |flow, desk| flow.result(result(), desk)).unwrap();
    pair.exchange();
    assert_eq!(pair.flows[SECOND].phase(), MatchPhase::Fighting);
    assert!(pair.take_events(SECOND).is_empty());
    pair.act(SECOND, |flow, desk| flow.result(result(), desk)).unwrap();
    assert_eq!(
        pair.take_events(SECOND),
        [MatchEvent::PeerResult {
            result: result(),
            equal: true
        }]
    );
    assert_eq!(pair.flows[SECOND].phase(), MatchPhase::After);
    assert_eq!(
        pair.act(SECOND, |flow, desk| flow.result(result(), desk)),
        Err(MatchActionError::WrongPhase(MatchPhase::After))
    );
    pair.exchange();
    assert_eq!(pair.phases(), [MatchPhase::After; 2]);
}

#[test]
fn a_description_must_carry_a_greater_match_sequence() {
    assert_eq!(description(7).session_settings().match_identifier, 7);

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    pair.pick_both();
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.agree(description(0), desk)),
        Err(MatchActionError::StaleMatchSequence)
    );

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Agreeing);
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.agree(description(1), desk)),
        Err(MatchActionError::StaleMatchSequence)
    );
    pair.inject(SECOND, &MatchMessage::Agreed(description(1)).encode());
    assert_eq!(
        pair.ended(SECOND),
        Some(EndReason::ProtocolError(ProtocolError::StaleMatchSequence))
    );
}

#[test]
fn out_of_sync_on_one_side_ends_both() {
    for phase in [MatchPhase::Fighting, MatchPhase::Result] {
        let mut pair = Pair::new(false);
        pair.reach(MatchPhase::Fighting);
        if phase == MatchPhase::Result {
            pair.act(SECOND, |flow, desk| flow.result(result(), desk)).unwrap();
        }
        pair.act(SECOND, |flow, desk| flow.out_of_sync(120, desk)).unwrap();
        pair.exchange();
        for side in [FIRST, SECOND] {
            assert_eq!(pair.ended(side), Some(EndReason::OutOfSync { tick: 120 }), "{phase:?}");
        }
    }

    // Equal results, then the last tick the game runs differs on one side only.
    for chosen in [None, Some(AfterChoice::Rematch)] {
        let mut pair = Pair::new(false);
        pair.reach(MatchPhase::After);
        if let Some(choice) = chosen {
            pair.act(FIRST, |flow, desk| flow.after(choice, desk)).unwrap();
            pair.exchange();
        }
        pair.act(SECOND, |flow, desk| flow.out_of_sync(121, desk)).unwrap();
        pair.exchange();
        for side in [FIRST, SECOND] {
            assert_eq!(pair.ended(side), Some(EndReason::OutOfSync { tick: 121 }), "{chosen:?}");
        }
    }

    for phase in [MatchPhase::Picking, MatchPhase::Agreeing] {
        let mut pair = Pair::new(false);
        pair.reach(phase);
        assert_eq!(
            pair.act(FIRST, |flow, desk| flow.out_of_sync(1, desk)),
            Err(MatchActionError::WrongPhase(phase))
        );
    }
}

#[test]
fn a_long_versus_screen_on_seat_zero_does_not_time_seat_one_out() {
    /// Longer than any short wait the network alone would explain.
    const LONG_VERSUS_SCREEN_MILLISECONDS: u64 = 30_000;
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Ready);
    let began = pair.now();
    pair.poll(SECOND, began);
    pair.poll(SECOND, began + LONG_VERSUS_SCREEN_MILLISECONDS);
    assert!(!pair.flows[SECOND].is_ended());
    pair.start();
}

#[test]
fn one_version_for_everything_two_peers_exchange() {
    assert_eq!(u16::from(WIRE_VERSION), WIRE_PROTOCOL_VERSION);
}

#[test]
fn the_picking_clock_restarts_whenever_the_peer_is_heard() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    let began = pair.now();
    pair.poll(FIRST, began);
    let half = PICKING_TIMEOUT_MILLISECONDS / 2;
    pair.flows[FIRST].receive(
        &MatchMessage::Cursor { cell: 1 }.encode(),
        began + half,
        &mut pair.desks[FIRST],
    );
    pair.poll(FIRST, began + PICKING_TIMEOUT_MILLISECONDS);
    assert!(!pair.flows[FIRST].is_ended());
    pair.poll(FIRST, began + half + PICKING_TIMEOUT_MILLISECONDS);
    assert_eq!(pair.ended(FIRST), Some(EndReason::Timeout(MatchPhase::Picking)));

    // The first, having the second's pick, waits on its own player, not on the peer.
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    pair.act(SECOND, |flow, desk| flow.pick(character(5, 1), desk)).unwrap();
    pair.exchange();
    let began = pair.now();
    pair.poll(FIRST, began);
    pair.poll(FIRST, began + PICKING_TIMEOUT_MILLISECONDS * 2);
    assert!(!pair.flows[FIRST].is_ended());
}

#[test]
fn results_that_differ_end_both() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Fighting);
    let other = MatchResult {
        winner: Winner::Draw,
        ..result()
    };
    pair.act(FIRST, |flow, desk| flow.result(result(), desk)).unwrap();
    pair.act(SECOND, |flow, desk| flow.result(other, desk)).unwrap();
    pair.exchange();
    assert_eq!(
        pair.take_events(FIRST),
        [
            MatchEvent::PeerResult {
                result: other,
                equal: false
            },
            MatchEvent::Ended(EndReason::ResultsDiffer)
        ]
    );
    assert_eq!(pair.ended(SECOND), Some(EndReason::ResultsDiffer));
}

#[test]
fn leaving_in_any_phase_ends_both() {
    let phases = [
        MatchPhase::Greeting,
        MatchPhase::Rules,
        MatchPhase::Picking,
        MatchPhase::Loading,
        MatchPhase::Ready,
        MatchPhase::Fighting,
        MatchPhase::After,
        MatchPhase::Agreeing,
    ];
    for phase in phases {
        for leaving in [FIRST, SECOND] {
            let mut pair = Pair::new(false);
            pair.reach(phase);
            pair.act(leaving, |flow, desk| flow.leave(desk)).unwrap();
            pair.exchange();
            assert_eq!(pair.ended(leaving), Some(EndReason::Left), "{phase:?}");
            assert_eq!(pair.ended(1 - leaving), Some(EndReason::PeerLeft), "{phase:?}");
            assert_eq!(
                pair.act(leaving, |flow, desk| flow.leave(desk)),
                Err(MatchActionError::Ended)
            );
        }
    }

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::After);
    pair.choose(AfterChoice::Rematch, AfterChoice::Leave);
    assert_eq!(
        pair.take_events(FIRST),
        [
            MatchEvent::PeerChoseAfter(AfterChoice::Leave),
            MatchEvent::AfterDecided(AfterOutcome::Left),
            MatchEvent::Ended(EndReason::PeerLeft)
        ]
    );
    assert_eq!(
        pair.take_events(SECOND),
        [
            MatchEvent::AfterDecided(AfterOutcome::Left),
            MatchEvent::Ended(EndReason::Left)
        ]
    );

    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Fighting);
    pair.flows[SECOND].peer_left();
    assert_eq!(pair.ended(SECOND), Some(EndReason::PeerLeft));
}

#[test]
fn a_full_desk_refuses_an_action_and_changes_nothing() {
    let mut pair = Pair::new(false);
    pair.reach(MatchPhase::Picking);
    while pair.act(FIRST, |flow, desk| flow.move_cursor(1, desk)).is_ok() {}
    assert_eq!(
        pair.act(FIRST, |flow, desk| flow.pick(character(3, 1), desk)),
        Err(MatchActionError::DeskFull)
    );
    assert_eq!(pair.flows[FIRST].chosen_pick(MatchSeat::First), None);
}

#[test]
fn a_last_word_the_desk_had_no_room_for_is_left_later() {
    let farewells: [(MatchPhase, FlowAction, EndReason); 2] = [
        (
            MatchPhase::Fighting,
            |flow, desk| flow.out_of_sync(120, desk).unwrap(),
            EndReason::OutOfSync { tick: 120 },
        ),
        (
            MatchPhase::Picking,
            |flow, desk| flow.leave(desk).unwrap(),
            EndReason::PeerLeft,
        ),
    ];
    for (phase, farewell, heard) in farewells {
        let mut pair = Pair::new(false);
        pair.reach(phase);
        while pair.desks[FIRST].request(TransportRequest::Leave).is_ok() {}
        pair.act(FIRST, farewell);
        assert!(pair.flows[FIRST].is_ended());
        assert!(pair.flows[FIRST].has_unsent_farewell(), "{phase:?}");
        let now = pair.now();
        pair.poll(FIRST, now);
        assert!(pair.flows[FIRST].has_unsent_farewell(), "the desk is still full");

        // The host carries what waited (here, nothing that reaches the peer).
        while pair.desks[FIRST].next_request().is_some() {}
        pair.poll(FIRST, now);
        assert!(!pair.flows[FIRST].has_unsent_farewell());
        pair.exchange();
        assert_eq!(pair.ended(SECOND), Some(heard), "{phase:?}");
    }
}

#[test]
fn a_replay_record_takes_confirmed_ticks_in_order_and_reads_back() {
    let mut record = ReplayRecord::new(the_key(), description(4));
    /// A seat holds A on one tick in this many.
    const PRESSED_EVERY: usize = 3;
    let input = |tick: u32| ConfirmedInput {
        tick,
        buttons: std::array::from_fn(|seat| {
            if (tick as usize + seat).is_multiple_of(PRESSED_EVERY) {
                ButtonSet::EMPTY.with(PlayerButton::A)
            } else {
                ButtonSet::EMPTY
            }
        }),
    };
    record.append_all((0..10).map(input)).unwrap();
    record.append_all((5..20).map(input)).unwrap();
    assert_eq!(record.tick_count(), 20);
    assert_eq!(
        record.append(input(22)),
        Err(ReplayError::Gap {
            expected: 20,
            given: 22
        })
    );
    assert_eq!(record.buttons(7), Some(input(7).buttons));
    assert_eq!(record.buttons(20), None);

    let bytes = record.encode();
    assert_eq!(ReplayRecord::decode(&bytes), Ok(record.clone()));
    for length in 0..bytes.len() {
        assert_eq!(ReplayRecord::decode(&bytes[..length]), Err(MalformedReplay));
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(ReplayRecord::decode(&longer), Err(MalformedReplay));
    assert_eq!(INPUT_SEATS, record.buttons(0).unwrap().len());
}
