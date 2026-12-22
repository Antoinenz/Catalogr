//! What a computer and the server say to each other, as JSON over HTTP.
use catalogr_core::Logged;
use serde::{Deserialize, Serialize};

/// The most changes a computer sends at once.
pub const SEND_AT_ONCE: usize = 2000;
/// The most changes the server answers with at once.
pub const ANSWER_AT_ONCE: usize = 5000;

/// `POST /pair`: swaps a one-time code for a token.
#[derive(Serialize, Deserialize, Debug)]
pub struct PairRequest {
    pub code: String,
    /// What to call the computer in the list of them.
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct PairResponse {
    pub token: String,
}

/// `POST /sync`.
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct SyncRequest {
    /// The position in the server's log that this computer has seen up to.
    pub since: i64,
    /// What was at that position, so that a server that lost or replaced its log is noticed.
    pub mark: Option<String>,
    pub changes: Vec<Logged>,
}

#[derive(Serialize, Deserialize, Debug, Default)]
pub struct SyncResponse {
    pub changes: Vec<Logged>,
    pub position: i64,
    pub mark: Option<String>,
    /// There are more changes to fetch.
    pub more: bool,
    /// The server's log isn't the one this computer knows, so it starts from the beginning.
    pub restart: bool,
}

/// `POST /missing`: which of these files the server doesn't have. Asked and answered alike.
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct Hashes {
    pub hashes: Vec<String>,
}

/// `GET /devices`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Days, as `2026-12-22`.
    pub added: String,
    pub seen: String,
    /// The one asking.
    pub this: bool,
}

/// `POST /codes`: a code for pairing another computer.
#[derive(Serialize, Deserialize, Debug)]
pub struct Code {
    pub code: String,
    pub minutes: u32,
}
