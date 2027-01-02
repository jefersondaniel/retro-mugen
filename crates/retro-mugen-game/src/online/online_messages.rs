//! What the message screen says for each way online play or a match ends.

use netplay::{DifferingData, EndReason, KeyPart, LoadedComponent, RefusalReason, TransportFailure};
use netplay_protocol::Refusal;

use super::online_texts::*;

/// What the service's refusal says, with this game's engine version beside the room's when they
/// differ.
pub fn refusal_lines(refusal: &Refusal, own_engine_version: &str) -> Vec<String> {
    match refusal {
        Refusal::RoomNotFound => vec![ROOM_NOT_FOUND.to_string()],
        Refusal::RoomFull => vec![ROOM_FULL.to_string()],
        Refusal::ProtocolDiffers { room } => vec![PROTOCOL_DIFFERS.to_string(), format!("{ROOM_PROTOCOL} {room}")],
        Refusal::EngineVersionDiffers { room } => vec![
            ENGINE_VERSION_DIFFERS.to_string(),
            format!("{ROOM_ENGINE_VERSION} {room}"),
            format!("{OWN_ENGINE_VERSION} {own_engine_version}"),
        ],
        Refusal::GameDataDiffers => vec![GAME_DATA_DIFFERS.to_string()],
        Refusal::Busy => vec![SERVICE_BUSY.to_string()],
        Refusal::BadRequest => vec![BAD_REQUEST.to_string()],
    }
}

/// What a failure of the transport says.
pub fn failure_lines(failure: TransportFailure) -> Vec<String> {
    let line = match failure {
        TransportFailure::ServiceUnreachable => SERVICE_UNREACHABLE,
        TransportFailure::WrongClock => return vec![SERVICE_UNREACHABLE.to_string(), CHECK_CLOCK.to_string()],
        TransportFailure::ServiceClosed => SERVICE_CLOSED,
        TransportFailure::CannotReachPeer => CANNOT_REACH_PEER,
        TransportFailure::NoPeer => NO_PEER,
    };
    vec![line.to_string()]
}

/// What the end of the match flow says, naming what differs when that is why.
pub fn end_lines(reason: EndReason) -> Vec<String> {
    match reason {
        EndReason::KeyDiffers(part) | EndReason::PeerRefused(RefusalReason::KeyDiffers(part)) => {
            vec![key_part_line(part).to_string()]
        }
        EndReason::DataDiffers(data) | EndReason::PeerRefused(RefusalReason::DataDiffers(data)) => {
            vec![LOADED_DATA_DIFFERS.to_string(), differing_data_line(data).to_string()]
        }
        EndReason::ResultsDiffer | EndReason::PeerRefused(RefusalReason::ResultsDiffer) => {
            vec![RESULTS_DIFFER.to_string()]
        }
        EndReason::OutOfSync { tick } | EndReason::PeerRefused(RefusalReason::OutOfSync { tick }) => {
            out_of_sync_lines(tick)
        }
        EndReason::Left | EndReason::PeerLeft => vec![OPPONENT_LEFT.to_string()],
        EndReason::Timeout(_) | EndReason::PeerRefused(RefusalReason::Timeout(_)) => vec![TIMED_OUT.to_string()],
        EndReason::ProtocolError(_) | EndReason::PeerRefused(RefusalReason::ProtocolError) => {
            vec![PROTOCOL_ERROR.to_string()]
        }
    }
}

/// What an out-of-sync match says.
pub fn out_of_sync_lines(tick: u32) -> Vec<String> {
    vec![OUT_OF_SYNC.to_string(), format!("{OUT_OF_SYNC_TICK} {tick}.")]
}

fn key_part_line(part: KeyPart) -> &'static str {
    match part {
        KeyPart::ProtocolVersion => PROTOCOL_DIFFERS,
        KeyPart::EngineVersion => ENGINE_VERSION_DIFFERS,
        KeyPart::GameData => GAME_DATA_DIFFERS,
    }
}

fn differing_data_line(data: DifferingData) -> &'static str {
    match data {
        DifferingData::Component(LoadedComponent::FirstCharacter) => FIRST_CHARACTER_DIFFERS,
        DifferingData::Component(LoadedComponent::SecondCharacter) => SECOND_CHARACTER_DIFFERS,
        DifferingData::Component(LoadedComponent::Stage) => STAGE_DIFFERS,
        DifferingData::Component(LoadedComponent::FightScreen) => FIGHT_SCREEN_DIFFERS,
        DifferingData::Component(LoadedComponent::Rules) => RULES_DIFFER,
        DifferingData::StartingState => STARTING_STATE_DIFFERS,
    }
}
