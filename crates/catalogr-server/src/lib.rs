//! The server side of sync. It holds a library like any computer does, takes in what they send, and
//! hands out what they haven't seen. Every computer has everything, so losing it loses nothing.
mod accounts;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as Part, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use catalogr_core::{Library, Logged, Pack, hash};
use catalogr_sync::{ANSWER_AT_ONCE, Code, Device, Hashes, PairRequest, PairResponse, SyncRequest, SyncResponse};

pub use accounts::{Accounts, CODE_MINUTES};

const LARGEST_SYNC: usize = 16 << 20;
const LARGEST_FILE: usize = 32 << 20;

pub struct Server {
    library: Mutex<Library>,
    accounts: Mutex<Accounts>,
}

/// Where the library is inside the server's folder.
pub fn library_folder(data: &Path) -> PathBuf {
    data.join("library")
}

impl Server {
    pub fn open(data: &Path) -> Result<Arc<Self>> {
        let accounts = Accounts::open(data)?;
        let library = Library::open(&library_folder(data)).context("can't open the server's library")?;
        Ok(Arc::new(Self { library: Mutex::new(library), accounts: Mutex::new(accounts) }))
    }
}

/// Something a request got wrong, or something that broke here.
struct Refused(StatusCode, String);

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

impl From<anyhow::Error> for Refused {
    fn from(error: anyhow::Error) -> Self {
        // The details are for whoever runs the server.
        eprintln!("catalogr-server: {error:#}");
        Refused(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong on the server".into())
    }
}

type Answer<T> = Result<T, Refused>;

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic leaves nothing half done, since writes are transactions.
    lock.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// The computer that is asking.
fn asking(server: &Server, headers: &HeaderMap) -> Answer<String> {
    let token = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    let device = match token {
        Some(token) => held(&server.accounts).device(token)?,
        None => None,
    };
    device.ok_or_else(|| Refused(StatusCode::UNAUTHORIZED, "not paired".into()))
}

pub fn router(server: Arc<Server>) -> Router {
    Router::new()
        .route("/health", get(|| async { concat!("catalogr-server ", env!("CARGO_PKG_VERSION")) }))
        .route("/pair", post(pair))
        .route("/sync", post(sync).layer(DefaultBodyLimit::max(LARGEST_SYNC)))
        .route("/missing", post(missing))
        .route("/blob/{hash}", get(fetch).put(store).layer(DefaultBodyLimit::max(LARGEST_FILE)))
        .route("/devices", get(devices))
        .route("/devices/{id}", delete(remove))
        .route("/codes", post(code))
        .with_state(server)
}

/// A picture pack for anybody to download, which is a separate thing from sync: no pairing, nothing
/// but reading, and only the pack's own files. `folder` holds a copy of a library's `models` folder.
pub fn pictures_router(folder: PathBuf) -> Router {
    let index = folder.join("models").join("models.json");
    Router::new()
        .route("/health", get(|| async { concat!("catalogr-server ", env!("CARGO_PKG_VERSION"), " pictures") }))
        .route("/models.json", get(move || file(Some(index.clone()), "application/json")))
        .route("/{hash}", get(move |Part(name): Part<String>| file(Pack::picture_path(&folder, &name), "image/png")))
}

async fn file(path: Option<PathBuf>, kind: &'static str) -> Response {
    let bytes = match path {
        Some(path) => tokio::fs::read(path).await.ok(),
        None => None,
    };
    match bytes {
        Some(bytes) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        None => (StatusCode::NOT_FOUND, "there is no such file").into_response(),
    }
}

async fn pair(State(server): State<Arc<Server>>, Json(request): Json<PairRequest>) -> Answer<Json<PairResponse>> {
    let token = held(&server.accounts).pair(&request.code, &request.name)?;
    let token = token.ok_or_else(|| Refused(StatusCode::FORBIDDEN, "that code isn't right, or it has run out".into()))?;
    Ok(Json(PairResponse { token }))
}

/// Whether a change is one a computer could have made. Fields and tables from newer versions are fine.
fn sensible(logged: &Logged) -> bool {
    let name = |text: &str, longest| !text.is_empty() && text.len() <= longest;
    let change = &logged.change;
    name(&change.table, 40)
        && name(&change.row, 400)
        && name(&change.field, 60)
        && change.value.to_string().len() <= 64 << 10
        && logged.time.len() == 16
        && logged.time.bytes().all(|b| b.is_ascii_hexdigit())
        && name(&logged.device, 64)
}

fn key(c: &Logged) -> (&str, &str, &str, &str, &str) {
    (&c.change.table, &c.change.row, &c.change.field, &c.time, &c.device)
}

async fn sync(State(server): State<Arc<Server>>, headers: HeaderMap, Json(request): Json<SyncRequest>) -> Answer<Json<SyncResponse>> {
    asking(&server, &headers)?;
    if !request.changes.iter().all(sensible) {
        return Err(Refused(StatusCode::BAD_REQUEST, "a change in there isn't one".into()));
    }
    let mut library = held(&server.library);
    if request.since > 0 && library.mark(request.since)? != request.mark {
        return Ok(Json(SyncResponse { restart: true, ..Default::default() }));
    }
    library.merge(&request.changes)?;
    let (mut changes, position) = library.changes_after(request.since, ANSWER_AT_ONCE)?;
    let more = position < library.last_change()?;
    // No need to send a computer back what it has just said.
    let sent: HashSet<_> = request.changes.iter().map(key).collect();
    changes.retain(|change| !sent.contains(&key(change)));
    let mark = library.mark(position)?;
    Ok(Json(SyncResponse { changes, position, mark, more, restart: false }))
}

async fn missing(State(server): State<Arc<Server>>, headers: HeaderMap, Json(asked): Json<Hashes>) -> Answer<Json<Hashes>> {
    asking(&server, &headers)?;
    let library = held(&server.library);
    let hashes = asked.hashes.into_iter().filter(|hash| library.picture_path(hash).is_some_and(|path| !path.exists())).collect();
    Ok(Json(Hashes { hashes }))
}

async fn store(State(server): State<Arc<Server>>, headers: HeaderMap, Part(name): Part<String>, bytes: Bytes) -> Answer<StatusCode> {
    asking(&server, &headers)?;
    if hash(&bytes) != name {
        return Err(Refused(StatusCode::BAD_REQUEST, "the file doesn't match its name".into()));
    }
    held(&server.library).add_picture(&bytes)?;
    Ok(StatusCode::CREATED)
}

async fn fetch(State(server): State<Arc<Server>>, headers: HeaderMap, Part(name): Part<String>) -> Answer<Vec<u8>> {
    asking(&server, &headers)?;
    let path = held(&server.library).picture_path(&name);
    let bytes = path.and_then(|path| std::fs::read(path).ok());
    bytes.ok_or_else(|| Refused(StatusCode::NOT_FOUND, "there is no such file".into()))
}

async fn devices(State(server): State<Arc<Server>>, headers: HeaderMap) -> Answer<Json<Vec<Device>>> {
    let this = asking(&server, &headers)?;
    Ok(Json(held(&server.accounts).devices(&this)?))
}

async fn remove(State(server): State<Arc<Server>>, headers: HeaderMap, Part(id): Part<String>) -> Answer<StatusCode> {
    let this = asking(&server, &headers)?;
    let id = if id == "this" { this } else { id };
    let found = held(&server.accounts).remove(&id)?;
    Ok(if found { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND })
}

async fn code(State(server): State<Arc<Server>>, headers: HeaderMap) -> Answer<Json<Code>> {
    asking(&server, &headers)?;
    Ok(Json(Code { code: held(&server.accounts).new_code()?, minutes: CODE_MINUTES }))
}
