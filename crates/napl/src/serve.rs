//! `napl serve`: the workspace read over local HTTP.
//!
//! Everything `napl q` can tell you, this serves byte-identically, plus a live
//! event stream and an OpenAPI description of itself generated at compile time
//! from the same route and handler declarations that answer the requests. The
//! server binds the loopback interface and nothing else, and no route writes to
//! the store or the working tree: it is a reader, which is what makes an
//! unauthenticated local port sane.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::Stream;
use utoipa::OpenApi;

use crate::canon::canonical_bytes;
use crate::cli::{
    flag, resolve_workspace, usage, usage_json, value, CliResult, CommandSpec, FlagSpec,
    WORKSPACE_FLAG,
};
use crate::disk;
use crate::docs::build_envelope;
use crate::document::build_document_view;
use crate::error::{error, error_payload, CompilerError, OutcomeCode, Result};
use crate::source::SOURCE_EXTENSION;
use crate::store_view::ObjectSource;

/// The only interface the server binds. Network exposure is a deliberate act
/// somebody else performs in front of this process, never a default this one
/// takes, so the address is a constant rather than a flag.
pub const BIND_ADDRESS: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// The port the server binds when `--port` names none: the operating system
/// assigns one, because a fixed default invites collisions between workspaces
/// and the parent that spawned the server reads the port from the announcement
/// rather than guessing it.
pub const DEFAULT_PORT: u16 = 0;

/// The canonical document, the same bytes `napl q '.'` emits.
pub const DOC_ROUTE: &str = "/doc";

/// The docs envelope, the same bytes `napl q . --output=markdown` emits.
pub const MARKDOWN_ROUTE: &str = "/docs/markdown";

/// The change stream.
pub const EVENTS_ROUTE: &str = "/events";

/// The server's own OpenAPI description.
pub const OPENAPI_ROUTE: &str = "/openapi.json";

/// Every route the server answers, in the order the description lists them.
/// Four in v1, nothing else: an unknown path is a canonical JSON 404.
pub const ROUTES: [&str; 4] = [DOC_ROUTE, MARKDOWN_ROUTE, EVENTS_ROUTE, OPENAPI_ROUTE];

/// The query parameter that reads the working tree instead of the committed
/// records, spelled as the `--working-tree` switch is on the command line.
const WORKING_TREE_PARAM: &str = "workingTree";

/// The repeatable query parameter that narrows the docs envelope to the named
/// modules.
const MODULE_PARAM: &str = "module";

/// How often the watcher re-reads the store head and the workspace's prompt
/// bytes. A burst of writes inside one interval coalesces into one observation,
/// which is exactly the guarantee the stream makes: an event says "re-read what
/// you care about", never what changed inside it.
const POLL_INTERVAL: Duration = Duration::from_millis(200);

/// How often an idle stream sends its comment heartbeat, so a proxy between the
/// server and its consumer does not reap a connection that is merely quiet.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

/// How many events a subscriber may fall behind before the channel drops the
/// oldest. A dropped event costs a consumer nothing it can observe, because
/// every event means the same thing: read again.
const EVENT_BACKLOG: usize = 256;

const SERVE_FLAGS: &[FlagSpec] = &[
    value(
        "--port",
        "the port to bind on the loopback interface, or 0 to let the operating system assign one",
    ),
    WORKSPACE_FLAG,
];

/// The command table the `serve` module contributes to the derived registry.
pub fn commands() -> &'static [CommandSpec] {
    &[CommandSpec {
        name: "serve",
        example: "napl serve --port 0",
        summary: "serve the workspace over local HTTP, with a spec generated from the server",
        usage: "napl serve [--port <n>] [--workspace <path>]",
        flags: SERVE_FLAGS,
        passthrough: false,
        run: run_serve,
    }]
}

fn run_serve(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let port = match flag(args, "--port")? {
        Some(given) => given.parse::<u16>().map_err(|_| {
            usage(&format!(
                "--port takes a port number from 0 through 65535, not {given:?}"
            ))
        })?,
        None => DEFAULT_PORT,
    };
    serve(cwd, &workspace, port)
}

/// Bind, announce, and serve until a signal ends it.
///
/// The listener is bound before anything else is built, so a port already in use
/// is refused as a usage error with nothing started and nothing announced.
fn serve(cwd: &Path, workspace: &Path, port: u16) -> Result<CliResult> {
    let listener = std::net::TcpListener::bind((BIND_ADDRESS, port)).map_err(|e| {
        usage(&format!(
            "cannot bind port {port} on {BIND_ADDRESS}: {e}"
        ))
    })?;
    let bound = listener
        .local_addr()
        .map_err(|e| error(OutcomeCode::IoError, format!("the bound port is unreadable: {e}")))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| error(OutcomeCode::IoError, format!("the listener is unusable: {e}")))?;

    let (events, _) = broadcast::channel::<Value>(EVENT_BACKLOG);
    watch_workspace(workspace.to_path_buf(), events.clone());
    let stopping = Arc::new(watch::channel(false).0);
    let state = ServeState {
        workspace: Arc::new(workspace.to_path_buf()),
        events,
        stopping: stopping.clone(),
    };

    announce(bound, &absolute(cwd, workspace));

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| error(OutcomeCode::IoError, format!("no runtime: {e}")))?;
    runtime.block_on(async move {
        let adopted = tokio::net::TcpListener::from_std(listener)
            .map_err(|e| error(OutcomeCode::IoError, format!("the listener is unusable: {e}")))?;
        axum::serve(adopted, router(state))
            .with_graceful_shutdown(async move {
                until_signalled().await;
                let _ = stopping.send(true);
            })
            .await
            .map_err(|e| error(OutcomeCode::IoError, format!("the server stopped: {e}")))
    })?;

    Ok(CliResult {
        stdout: Vec::new(),
        exit_code: 0,
    })
}

/// The one line the server prints on success: canonical JSON naming the port it
/// bound and the workspace it is attached to.
///
/// The workspace is absolute here and only here, the one deliberate exception to
/// the no-absolute-paths law, because the announcement's reader is the process
/// that spawned this one and a relative path would be relative to a working
/// directory the parent has no reason to share.
fn announce(port: u16, workspace: &Path) {
    use std::io::Write as _;
    let line = canonical_bytes(&json!({
        "port": port,
        "workspace": workspace.to_string_lossy(),
    }));
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock.write_all(&line);
    let _ = lock.flush();
}

/// The workspace path as the announcement spells it, anchored to the directory
/// the process was started in rather than to any ambient state.
fn absolute(cwd: &Path, workspace: &Path) -> PathBuf {
    if workspace.is_absolute() {
        return workspace.to_path_buf();
    }
    cwd.join(workspace)
}

/// Resolve when the process is asked to stop. Both signals mean the same thing
/// here: finish the responses in flight and exit cleanly.
async fn until_signalled() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = interrupt => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = interrupt.await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = interrupt.await;
    }
}

/// What every handler reads: the workspace it serves, the channel the watcher
/// publishes to, and the flag that goes true when the process is stopping.
///
/// A stream is an in-flight response that never ends on its own, so without a
/// stopping flag a graceful shutdown would wait forever on an idle consumer and
/// a signalled server would hang instead of exiting.
#[derive(Clone)]
struct ServeState {
    workspace: Arc<PathBuf>,
    events: broadcast::Sender<Value>,
    stopping: Arc<watch::Sender<bool>>,
}

fn router(state: ServeState) -> Router {
    Router::new()
        .route(DOC_ROUTE, get(get_doc))
        .route(MARKDOWN_ROUTE, get(get_docs_markdown))
        .route(EVENTS_ROUTE, get(get_events))
        .route(OPENAPI_ROUTE, get(get_openapi))
        .fallback(unknown_route)
        .with_state(state)
}

/// The server's own description, generated from the handler declarations below.
///
/// Nothing here is written twice: the paths, the parameters, and the statuses
/// each route can answer with are the attributes on the functions that answer
/// them, so the spec cannot disagree with the server it describes.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "napl serve",
        version = env!("CARGO_PKG_VERSION"),
        description = "the local HTTP reading of one napl workspace"
    ),
    paths(get_doc, get_docs_markdown, get_events, get_openapi)
)]
struct ApiDoc;

/// The description as bytes, canonical and therefore byte-stable for a given
/// binary whatever order the generator happened to build it in.
pub fn openapi_bytes() -> Vec<u8> {
    canonical_bytes(&openapi_document())
}

/// The description as a JSON value.
pub fn openapi_document() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap_or(Value::Null)
}

#[utoipa::path(
    get,
    path = "/doc",
    params(
        ("workingTree" = Option<bool>, Query, description = "read the working tree's prompts instead of the committed records")
    ),
    responses(
        (status = 200, description = "the canonical document, the bytes napl q '.' emits", body = Value),
        (status = 400, description = "a canonical usage error", body = Value),
        (status = 500, description = "a canonical runtime error", body = Value)
    )
)]
async fn get_doc(
    State(state): State<ServeState>,
    Query(params): Query<Vec<(String, String)>>,
) -> Response {
    read(move || {
        let working_tree = working_tree_param(&params, &[WORKING_TREE_PARAM])?;
        let document = build_document_view(&state.workspace, working_tree).map_err(refuse)?;
        Ok(canonical_bytes(&document))
    })
    .await
}

#[utoipa::path(
    get,
    path = "/docs/markdown",
    params(
        ("workingTree" = Option<bool>, Query, description = "read the working tree's prompts instead of the committed records"),
        ("module" = Option<String>, Query, description = "narrow the envelope to a named module, repeatable")
    ),
    responses(
        (status = 200, description = "the docs envelope, the bytes napl q . --output=markdown emits", body = Value),
        (status = 400, description = "a canonical usage error", body = Value),
        (status = 404, description = "a canonical error naming the module that does not exist", body = Value),
        (status = 500, description = "a canonical runtime error", body = Value)
    )
)]
async fn get_docs_markdown(
    State(state): State<ServeState>,
    Query(params): Query<Vec<(String, String)>>,
) -> Response {
    read(move || {
        let working_tree = working_tree_param(&params, &[WORKING_TREE_PARAM, MODULE_PARAM])?;
        let document = build_document_view(&state.workspace, working_tree).map_err(refuse)?;
        let selected = narrow(&document, &params)?;
        let envelope =
            build_envelope(&state.workspace, &document["head"], &selected).map_err(refuse)?;
        Ok(canonical_bytes(&envelope))
    })
    .await
}

#[utoipa::path(
    get,
    path = "/events",
    responses(
        (status = 200, description = "a server-sent-events stream of store and prompt changes", content_type = "text/event-stream")
    )
)]
async fn get_events(
    State(state): State<ServeState>,
) -> Sse<impl Stream<Item = std::result::Result<Event, Infallible>>> {
    let mut published = state.events.subscribe();
    let mut stopping = state.stopping.subscribe();
    let (sender, receiver) = mpsc::channel::<std::result::Result<Event, Infallible>>(EVENT_BACKLOG);
    tokio::spawn(async move {
        loop {
            let event = tokio::select! {
                _ = stopping.changed() => return,
                received = published.recv() => match received {
                    Ok(event) => event,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                },
            };
            if sender
                .send(Ok(Event::default().data(one_line(&event))))
                .await
                .is_err()
            {
                return;
            }
        }
    });
    Sse::new(ReceiverStream::new(receiver)).keep_alive(KeepAlive::new().interval(HEARTBEAT_INTERVAL))
}

#[utoipa::path(
    get,
    path = "/openapi.json",
    responses(
        (status = 200, description = "the server's own OpenAPI 3 description", body = Value)
    )
)]
async fn get_openapi() -> Response {
    serve_bytes(StatusCode::OK, openapi_bytes())
}

async fn unknown_route(uri: axum::http::Uri) -> Response {
    let path = uri.path().to_string();
    let refusal = Refusal {
        status: StatusCode::NOT_FOUND,
        body: canonical_bytes(&usage_json(
            None,
            &format!(
                "unknown route {path:?}: the server answers {}",
                ROUTES.join(", ")
            ),
            Some(&path),
            None,
        )),
    };
    refusal.into()
}

/// A refused request: the status it answers with and the canonical error object
/// the command line would have printed on stderr for the same complaint.
struct Refusal {
    status: StatusCode,
    body: Vec<u8>,
}

impl From<Refusal> for Response {
    fn from(refusal: Refusal) -> Response {
        serve_bytes(refusal.status, refusal.body)
    }
}

/// A request the command line would call a usage error.
fn refuse_usage(detail: &str) -> Refusal {
    Refusal {
        status: StatusCode::BAD_REQUEST,
        body: canonical_bytes(&usage_json(None, detail, None, None)),
    }
}

/// A request naming something that does not exist.
fn refuse_missing(detail: &str, unknown: &str) -> Refusal {
    Refusal {
        status: StatusCode::NOT_FOUND,
        body: canonical_bytes(&usage_json(None, detail, Some(unknown), None)),
    }
}

/// A failure the compiler itself reported, served under the status its outcome
/// maps to: what the command line calls usage is 400 and everything else is a
/// runtime failure, 500.
fn refuse(err: CompilerError) -> Refusal {
    let status = match err.code {
        OutcomeCode::Usage => StatusCode::BAD_REQUEST,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    Refusal {
        status,
        body: canonical_bytes(&error_payload(&err, false, false)),
    }
}

/// Run one blocking read of the workspace off the request threads and serve
/// whatever it produced. A read that panics is a runtime failure like any other.
async fn read(
    body: impl FnOnce() -> std::result::Result<Vec<u8>, Refusal> + Send + 'static,
) -> Response {
    match tokio::task::spawn_blocking(body).await {
        Ok(Ok(bytes)) => serve_bytes(StatusCode::OK, bytes),
        Ok(Err(refusal)) => refusal.into(),
        Err(e) => refuse(error(
            OutcomeCode::IoError,
            format!("the read did not complete: {e}"),
        ))
        .into(),
    }
}

fn serve_bytes(status: StatusCode, body: Vec<u8>) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// The `workingTree` reading of a query, refusing any parameter the route does
/// not declare exactly as the command line refuses an undeclared flag.
fn working_tree_param(
    params: &[(String, String)],
    declared: &[&str],
) -> std::result::Result<bool, Refusal> {
    let mut working_tree = false;
    for (name, given) in params {
        if !declared.contains(&name.as_str()) {
            return Err(refuse_usage(&format!(
                "unknown query parameter {name:?}: this route reads {}",
                declared.join(", ")
            )));
        }
        if name != WORKING_TREE_PARAM {
            continue;
        }
        working_tree = match given.as_str() {
            "true" => true,
            "false" => false,
            other => {
                return Err(refuse_usage(&format!(
                    "{WORKING_TREE_PARAM} takes true or false, not {other:?}"
                )))
            }
        };
    }
    Ok(working_tree)
}

/// The modules the envelope renders: every module the document carries, or the
/// ones the repeated `module` parameter names, sorted by name exactly as an
/// expression selecting them would leave them. A name no module answers to is a
/// 404 naming it.
fn narrow(
    document: &Value,
    params: &[(String, String)],
) -> std::result::Result<Vec<Value>, Refusal> {
    let mut modules = document["modules"].as_array().cloned().unwrap_or_default();
    modules.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let wanted: Vec<&str> = params
        .iter()
        .filter(|(name, _)| name == MODULE_PARAM)
        .map(|(_, given)| given.as_str())
        .collect();
    if wanted.is_empty() {
        return Ok(modules);
    }
    let mut selected: Vec<Value> = Vec::new();
    for name in &wanted {
        let found = modules
            .iter()
            .find(|module| module["name"].as_str() == Some(name))
            .ok_or_else(|| {
                refuse_missing(
                    &format!("no module named {name:?} in this workspace"),
                    name,
                )
            })?;
        if !selected.iter().any(|held| held["name"] == found["name"]) {
            selected.push(found.clone());
        }
    }
    selected.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(selected)
}

/// One event as the stream spells it: canonical JSON on a single line, because
/// a newline inside an event's data field would end the event.
fn one_line(event: &Value) -> String {
    String::from_utf8_lossy(&canonical_bytes(event))
        .trim_end_matches('\n')
        .to_string()
}

/// Watch the store head and the workspace's prompt bytes, publishing one event
/// per observed change.
///
/// Observation is by content, never by timestamp, and on its own thread rather
/// than the request runtime, so a rewrite that leaves the bytes identical
/// publishes nothing and a slow filesystem never stalls a response.
fn watch_workspace(workspace: PathBuf, events: broadcast::Sender<Value>) {
    std::thread::spawn(move || {
        let mut head = current_head(&workspace);
        let mut prompts = prompt_digests(&workspace);
        loop {
            std::thread::sleep(POLL_INTERVAL);
            let seen_head = current_head(&workspace);
            if seen_head != head {
                head = seen_head;
                let _ = events.send(json!({
                    "head": head,
                    "kind": "store",
                }));
            }
            let seen_prompts = prompt_digests(&workspace);
            if seen_prompts != prompts {
                for path in changed_prompts(&prompts, &seen_prompts) {
                    let _ = events.send(json!({
                        "kind": "prompt",
                        "promptPath": path,
                    }));
                }
                prompts = seen_prompts;
            }
        }
    });
}

/// The store's current head, or `None` when the store has none or cannot be
/// read. An unreadable store is not a reason to stop watching a workspace that
/// may be mid-write.
fn current_head(workspace: &Path) -> Option<String> {
    disk::open(workspace).head().ok().flatten()
}

/// Every prompt file in the workspace by its workspace-relative path, with the
/// content digest that decides whether it changed.
fn prompt_digests(workspace: &Path) -> BTreeMap<String, String> {
    let mut digests: BTreeMap<String, String> = BTreeMap::new();
    collect_prompts(workspace, workspace, &mut digests);
    digests
}

fn collect_prompts(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if path.is_dir() {
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            collect_prompts(root, &path, out);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some(SOURCE_EXTENSION) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let key = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.insert(key, digest(&bytes));
    }
}

fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let mut out = String::new();
    for byte in hasher.finalize() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The prompt paths whose bytes differ between two observations, including the
/// ones that appeared and the ones that went away.
fn changed_prompts(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut changed: Vec<String> = Vec::new();
    for (path, digest) in after {
        if before.get(path) != Some(digest) {
            changed.push(path.clone());
        }
    }
    for path in before.keys() {
        if !after.contains_key(path) {
            changed.push(path.clone());
        }
    }
    changed.sort();
    changed.dedup();
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_description_names_exactly_the_routes_the_router_answers() {
        let document = openapi_document();
        let mut described: Vec<String> = document["paths"]
            .as_object()
            .expect("the description carries paths")
            .keys()
            .cloned()
            .collect();
        described.sort();
        let mut answered: Vec<String> = ROUTES.iter().map(|route| route.to_string()).collect();
        answered.sort();
        assert_eq!(
            described, answered,
            "the generated description and the router disagree about the routes"
        );
    }

    #[test]
    fn the_description_carries_the_toolchain_version() {
        assert_eq!(
            openapi_document()["info"]["version"],
            json!(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn the_description_is_byte_stable_within_one_binary() {
        assert_eq!(openapi_bytes(), openapi_bytes());
    }

    #[test]
    fn an_undeclared_query_parameter_is_refused_as_a_usage_error() {
        let params = vec![("module".to_string(), "leaf".to_string())];
        let refusal = working_tree_param(&params, &[WORKING_TREE_PARAM])
            .expect_err("the doc route reads no module parameter");
        assert_eq!(refusal.status, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn a_prompt_whose_bytes_did_not_change_is_not_a_change() {
        let before = BTreeMap::from([("a.napl".to_string(), "one".to_string())]);
        let after = BTreeMap::from([
            ("a.napl".to_string(), "one".to_string()),
            ("b.napl".to_string(), "two".to_string()),
        ]);
        assert_eq!(changed_prompts(&before, &after), vec!["b.napl".to_string()]);
        assert_eq!(changed_prompts(&after, &before), vec!["b.napl".to_string()]);
    }
}
