//! A lobby socket that says one thing and closes: the reply to `rooms/new`, `rooms/<code>/join`,
//! and a queue request that is refused or seated at once.

use netplay_protocol::LobbyReply;
use worker::{Response, Result, WebSocketPair};

use crate::close_codes::NORMAL_CLOSURE;

/// Opens the socket, sends `reply` and closes it. The runtime keeps the frames until the client has
/// the socket.
pub fn reply_and_close(reply: &LobbyReply) -> Result<Response> {
    let pair = WebSocketPair::new()?;
    pair.server.accept()?;
    pair.server.send_with_str(serde_json::to_string(reply)?)?;
    pair.server.close(Some(NORMAL_CLOSURE), Some("done"))?;
    Response::from_websocket(pair.client)
}
