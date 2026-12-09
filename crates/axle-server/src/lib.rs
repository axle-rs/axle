mod config;
mod storage;

use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axle_cache::{DEFAULT_TEAM, READ_ONLY, valid_team};
use axle_hash::Hash;
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use http_body_util::LengthLimitError;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

pub use config::{Access, Config, Place, Token};
use storage::InBucket;
pub use storage::{Evicted, Folder, Storage};

const EVICT_EVERY: Duration = Duration::from_hours(1);
const WRITES_AT_ONCE: usize = 8;
const READS_AT_ONCE: usize = 16;
const UPLOAD_TIME: Duration = Duration::from_mins(10);
const ACCEPT_AGAIN_AFTER: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
struct Server {
    storage: Arc<dyn Storage>,
    tokens: Arc<[Token]>,
    open: bool,
    largest: usize,
    writing: Arc<Semaphore>,
    reading: Arc<Semaphore>,
}

#[derive(Debug, Deserialize)]
struct Team {
    team: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clean {
    team: Option<String>,
    older_than: Option<u64>,
}

fn problem(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn failed(error: &io::Error) -> Response {
    eprintln!("storage error: {error}");
    problem(
        StatusCode::INTERNAL_SERVER_ERROR,
        "the server couldn't use its storage",
    )
}

impl Server {
    fn access(&self, headers: &HeaderMap, query: Team) -> Result<(Access, String), Response> {
        let given = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, secret)| secret.trim());
        let known = given.and_then(|secret| self.tokens.iter().find(|token| token.matches(secret)));
        let team = || team(query);
        match known {
            Some(token) => {
                let team = team()?;
                if token.may_use(&team) {
                    Ok((token.access, team))
                } else {
                    Err(problem(
                        StatusCode::FORBIDDEN,
                        &format!("the token may not use the team {team}"),
                    ))
                }
            }
            None if self.open => Ok((Access::ReadWrite, team()?)),
            None if given.is_some() => {
                Err(problem(StatusCode::UNAUTHORIZED, "the token isn't known"))
            }
            None => Err(problem(
                StatusCode::UNAUTHORIZED,
                "a bearer token is needed",
            )),
        }
    }

    fn entry(
        &self,
        headers: &HeaderMap,
        query: Team,
        hash: &str,
        writes: bool,
    ) -> Result<(String, Hash), Response> {
        let (access, team) = self.access(headers, query)?;
        if writes && access != Access::ReadWrite {
            return Err(problem(StatusCode::FORBIDDEN, READ_ONLY));
        }
        let hash = Hash::parse(hash).ok_or_else(|| {
            problem(
                StatusCode::BAD_REQUEST,
                "the hash must be 64 lowercase hexadecimal characters",
            )
        })?;
        Ok((team, hash))
    }
}

fn team(query: Team) -> Result<String, Response> {
    let team = query.team.unwrap_or_else(|| DEFAULT_TEAM.to_owned());
    if valid_team(&team) {
        Ok(team)
    } else {
        Err(problem(
            StatusCode::BAD_REQUEST,
            "the team may only have lowercase letters, digits, '-', '_' and '.', up to 64 characters, not starting or ending with '.', and not a Windows device name such as con or nul",
        ))
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, Response> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| failed(&io::Error::other(error)))?
        .map_err(|error| failed(&error))
}

async fn health() -> Response {
    Json(json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION") })).into_response()
}

async fn status(
    State(server): State<Server>,
    headers: HeaderMap,
    Query(query): Query<Team>,
) -> Response {
    match server.access(&headers, query) {
        Ok((access, _)) => Json(json!({ "access": access.name() })).into_response(),
        Err(response) => response,
    }
}

async fn read(
    State(server): State<Server>,
    Path(hash): Path<String>,
    headers: HeaderMap,
    Query(query): Query<Team>,
) -> Response {
    let (team, hash) = match server.entry(&headers, query, &hash, false) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let Ok(_permit) = server.reading.acquire().await else {
        return shutting_down();
    };
    let storage = Arc::clone(&server.storage);
    match blocking(move || storage.get(&team, &hash)).await {
        Ok(Some(bytes)) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Body::from(bytes),
        )
            .into_response(),
        Ok(None) => problem(StatusCode::NOT_FOUND, "no such entry"),
        Err(response) => response,
    }
}

async fn exists(
    State(server): State<Server>,
    Path(hash): Path<String>,
    headers: HeaderMap,
    Query(query): Query<Team>,
) -> Response {
    let (team, hash) = match server.entry(&headers, query, &hash, false) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let storage = Arc::clone(&server.storage);
    match blocking(move || storage.exists(&team, &hash)).await {
        Ok(true) => StatusCode::OK.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(response) => response,
    }
}

async fn write(
    State(server): State<Server>,
    Path(hash): Path<String>,
    headers: HeaderMap,
    Query(query): Query<Team>,
    body: Body,
) -> Response {
    let (team, hash) = match server.entry(&headers, query, &hash, true) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok());
    if declared.is_some_and(|length| length > server.largest) {
        return too_large();
    }
    let Ok(_permit) = server.writing.acquire().await else {
        return shutting_down();
    };
    let bytes =
        match tokio::time::timeout(UPLOAD_TIME, axum::body::to_bytes(body, server.largest)).await {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(error))
                if std::error::Error::source(&error)
                    .is_some_and(<dyn std::error::Error>::is::<LengthLimitError>) =>
            {
                return too_large();
            }
            Ok(Err(_)) => {
                return problem(StatusCode::BAD_REQUEST, "the upload didn't finish");
            }
            Err(_) => {
                return problem(StatusCode::REQUEST_TIMEOUT, "the upload took too long");
            }
        };
    let storage = Arc::clone(&server.storage);
    match blocking(move || storage.put(&team, &hash, &bytes)).await {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(response) => response,
    }
}

async fn clean(
    State(server): State<Server>,
    headers: HeaderMap,
    Query(query): Query<Clean>,
) -> Response {
    let team = match server.access(&headers, Team { team: query.team }) {
        Ok((Access::ReadWrite, team)) => team,
        Ok(_) => return problem(StatusCode::FORBIDDEN, READ_ONLY),
        Err(response) => return response,
    };
    let older_than = query.older_than.map(Duration::from_secs);
    let storage = Arc::clone(&server.storage);
    match blocking(move || storage.clean(&team, older_than)).await {
        Ok(removed) => Json(removed).into_response(),
        Err(response) => response,
    }
}

fn too_large() -> Response {
    problem(
        StatusCode::PAYLOAD_TOO_LARGE,
        "the entry is larger than the server takes",
    )
}

fn shutting_down() -> Response {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "the server is shutting down",
    )
}

async fn logged(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let started = Instant::now();
    let response = next.run(request).await;
    println!(
        "{method} {path} {} {}ms",
        response.status().as_u16(),
        started.elapsed().as_millis()
    );
    response
}

pub fn router(storage: Arc<dyn Storage>, config: &Config) -> Router {
    let server = Server {
        storage,
        tokens: config.tokens.clone().into(),
        open: config.open,
        largest: usize::try_from(config.max_entry).unwrap_or(usize::MAX),
        writing: Arc::new(Semaphore::new(WRITES_AT_ONCE)),
        reading: Arc::new(Semaphore::new(READS_AT_ONCE)),
    };
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/status", get(status))
        .route("/v1/cache", delete(clean))
        .route("/v1/cache/{hash}", get(read).head(exists).put(write))
        .layer(middleware::from_fn(logged))
        .with_state(server)
}

pub fn storage(config: &Config) -> Result<Arc<dyn Storage>, String> {
    match &config.storage {
        Place::Folder(folder) => Folder::new(folder)
            .map(|folder| Arc::new(folder) as Arc<dyn Storage>)
            .map_err(|error| format!("the folder {} can't be used: {error}", folder.display())),
        Place::Bucket(bucket) => Ok(Arc::new(InBucket::new(Arc::clone(bucket)))),
    }
}

pub async fn serve(
    listener: TcpListener,
    storage: Arc<dyn Storage>,
    config: Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let evicting = Arc::clone(&storage);
    let (max_age, max_size) = (config.max_age, config.max_size);
    let eviction = tokio::spawn(async move {
        let mut every = tokio::time::interval(EVICT_EVERY);
        loop {
            every.tick().await;
            let storage = Arc::clone(&evicting);
            match tokio::task::spawn_blocking(move || storage.evict(max_age, max_size)).await {
                Ok(Ok(evicted)) if evicted.entries > 0 => println!(
                    "removed {} entries, {} bytes",
                    evicted.entries, evicted.bytes
                ),
                Ok(Err(error)) => eprintln!("eviction failed: {error}"),
                _ => {}
            }
        }
    });
    accept(&listener, router(storage, &config), &config, shutdown).await;
    eviction.abort();
    Ok(())
}

async fn accept(
    listener: &TcpListener,
    router: Router,
    config: &Config,
    shutdown: impl Future<Output = ()>,
) {
    let mut connections = http1::Builder::new();
    connections
        .timer(TokioTimer::new())
        .header_read_timeout(config.header_timeout);
    let open = Arc::new(Semaphore::new(
        config.max_connections.min(Semaphore::MAX_PERMITS),
    ));
    let closing = GracefulShutdown::new();
    tokio::pin!(shutdown);
    loop {
        let accepted = tokio::select! {
            accepted = accepted(listener, &open) => accepted,
            () = &mut shutdown => break,
        };
        let Some((stream, slot)) = accepted else {
            tokio::time::sleep(ACCEPT_AGAIN_AFTER).await;
            continue;
        };
        let connection = closing.watch(connections.serve_connection(
            TokioIo::new(stream),
            TowerToHyperService::new(router.clone()),
        ));
        tokio::spawn(async move {
            let _ = connection.await;
            drop(slot);
        });
    }
    closing.shutdown().await;
}

async fn accepted(
    listener: &TcpListener,
    open: &Arc<Semaphore>,
) -> Option<(tokio::net::TcpStream, tokio::sync::OwnedSemaphorePermit)> {
    let slot = Arc::clone(open).acquire_owned().await.ok()?;
    let (stream, _) = listener.accept().await.ok()?;
    Some((stream, slot))
}

#[derive(Debug)]
pub struct Running {
    pub address: std::net::SocketAddr,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

impl Running {
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn spawn(config: Config) -> Result<Running, String> {
    let storage = storage(&config)?;
    let listener = std::net::TcpListener::bind(config.address)
        .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
        .map_err(|error| format!("{} can't be listened on: {error}", config.address))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("the server has no address: {error}"))?;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new()?;
        runtime.block_on(async move {
            let listener = TcpListener::from_std(listener)?;
            serve(listener, storage, config, async {
                let _ = stopped.await;
            })
            .await
        })
    });
    Ok(Running {
        address,
        stop: Some(stop),
        thread: Some(thread),
    })
}
