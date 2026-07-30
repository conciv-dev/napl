use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::SystemTime;

use bytes::Bytes;
use hyper::body::{Body, Frame, Incoming};
use hyper::header::{HeaderMap, HeaderName, CONTENT_TYPE, HOST};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::args::flag_value;
use crate::capture::{body_mode, feed, finish, new_capture, BodyMode, UsageCapture};
use crate::logline::{append_line, new_log_sink, rfc3339_utc, usage_line, LogSink};
use crate::state::place_whole;
use crate::upstream::{new_client, upstream_uri, UpstreamClient, DEFAULT_UPSTREAM};

pub const SESSION_HEADER: &str = "x-napl-session";
const REQUEST_ID_HEADER: &str = "request-id";
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

pub struct ProxyContext {
    pub client: UpstreamClient,
    pub sink: Arc<LogSink>,
    pub upstream: String,
}

struct PendingRecord {
    endpoint: String,
    request_id: Option<String>,
    session: Option<String>,
    sink: Arc<LogSink>,
    status: u16,
}

enum BodySource {
    Fixed(Option<Bytes>),
    Upstream(Pin<Box<Incoming>>),
}

pub struct CapturedBody {
    capture: UsageCapture,
    record: Option<PendingRecord>,
    source: BodySource,
}

impl Body for CapturedBody {
    type Data = Bytes;
    type Error = hyper::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match &mut this.source {
            BodySource::Fixed(bytes) => match bytes.take() {
                Some(chunk) => Poll::Ready(Some(Ok(Frame::data(chunk)))),
                None => {
                    settle(this);
                    Poll::Ready(None)
                }
            },
            BodySource::Upstream(incoming) => match incoming.as_mut().poll_frame(cx) {
                Poll::Ready(Some(Ok(frame))) => {
                    if let Some(chunk) = frame.data_ref() {
                        feed(&mut this.capture, chunk);
                    }
                    Poll::Ready(Some(Ok(frame)))
                }
                Poll::Ready(Some(Err(err))) => {
                    settle(this);
                    Poll::Ready(Some(Err(err)))
                }
                Poll::Ready(None) => {
                    settle(this);
                    Poll::Ready(None)
                }
                Poll::Pending => Poll::Pending,
            },
        }
    }
}

impl Drop for CapturedBody {
    fn drop(&mut self) {
        settle(self);
    }
}

fn settle(body: &mut CapturedBody) {
    let Some(record) = body.record.take() else {
        return;
    };
    let (model, usage) = finish(&mut body.capture);
    let line = usage_line(
        &rfc3339_utc(SystemTime::now()),
        record.session.as_deref(),
        model.as_deref(),
        record.request_id.as_deref(),
        &record.endpoint,
        record.status,
        usage,
    );
    append_line(&record.sink, &line);
}

pub fn serve(args: &[String]) -> i32 {
    let port: u16 = match flag_value(args, "--port") {
        Some(value) => match value.parse() {
            Ok(port) => port,
            Err(_) => {
                eprintln!("napl-usage-proxy serve: --port must be a port number");
                return 2;
            }
        },
        None => 0,
    };
    let Some(log) = flag_value(args, "--log").map(PathBuf::from) else {
        eprintln!("napl-usage-proxy serve: --log is required");
        return 2;
    };
    let upstream = flag_value(args, "--upstream").unwrap_or_else(|| DEFAULT_UPSTREAM.to_string());
    let announce = flag_value(args, "--announce").map(PathBuf::from);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("napl-usage-proxy serve: could not start the runtime: {err}");
            return 1;
        }
    };
    runtime.block_on(run(port, &log, &upstream, announce.as_deref()))
}

async fn run(
    port: u16,
    log: &std::path::Path,
    upstream: &str,
    announce: Option<&std::path::Path>,
) -> i32 {
    if let Err(err) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        eprintln!(
            "napl-usage-proxy serve: cannot write the usage log at {}: {err}",
            log.display()
        );
        return 1;
    }
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("napl-usage-proxy serve: cannot bind {address}: {err}");
            return 1;
        }
    };
    let bound = match listener.local_addr() {
        Ok(bound) => bound,
        Err(err) => {
            eprintln!("napl-usage-proxy serve: cannot read the bound port: {err}");
            return 1;
        }
    };
    if let Some(path) = announce {
        let note = format!(
            "{{\"pid\":{},\"port\":{}}}\n",
            std::process::id(),
            bound.port()
        );
        if let Err(err) = place_whole(path, note.as_bytes()) {
            eprintln!("napl-usage-proxy serve: cannot announce the bound port: {err}");
            return 1;
        }
    }
    let context = Arc::new(ProxyContext {
        client: new_client(),
        sink: Arc::new(new_log_sink(log)),
        upstream: upstream.to_string(),
    });
    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let connection = Arc::clone(&context);
        tokio::task::spawn(async move {
            let service = service_fn(move |request| forward(request, Arc::clone(&connection)));
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

async fn forward(
    mut request: Request<Incoming>,
    context: Arc<ProxyContext>,
) -> Result<Response<CapturedBody>, Infallible> {
    let session = request
        .headers_mut()
        .remove(SESSION_HEADER)
        .and_then(|value| value.to_str().ok().map(|text| text.to_string()));
    let endpoint = request.uri().path().to_string();
    let Some(target) = upstream_uri(&context.upstream, request.uri()) else {
        return Ok(refusal(&context, session, &endpoint));
    };
    let (mut parts, body) = request.into_parts();
    parts.uri = target;
    parts.headers.remove(HOST);
    strip_hop_by_hop(&mut parts.headers);
    let outbound = Request::from_parts(parts, body);
    let Ok(response) = context.client.request(outbound).await else {
        return Ok(refusal(&context, session, &endpoint));
    };
    let (mut parts, body) = response.into_parts();
    let status = parts.status.as_u16();
    let request_id = parts
        .headers
        .get(REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok().map(|text| text.to_string()));
    let mode = body_mode(
        parts
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
    );
    strip_hop_by_hop(&mut parts.headers);
    let captured = CapturedBody {
        capture: new_capture(mode),
        record: Some(PendingRecord {
            endpoint: endpoint.clone(),
            request_id,
            session,
            sink: Arc::clone(&context.sink),
            status,
        }),
        source: BodySource::Upstream(Box::pin(body)),
    };
    Ok(Response::from_parts(parts, captured))
}

fn refusal(
    context: &Arc<ProxyContext>,
    session: Option<String>,
    endpoint: &str,
) -> Response<CapturedBody> {
    let status = StatusCode::BAD_GATEWAY;
    let body = CapturedBody {
        capture: new_capture(BodyMode::Json),
        record: Some(PendingRecord {
            endpoint: endpoint.to_string(),
            request_id: None,
            session,
            sink: Arc::clone(&context.sink),
            status: status.as_u16(),
        }),
        source: BodySource::Fixed(Some(Bytes::from_static(
            b"{\"error\":\"the usage proxy could not reach the upstream\"}",
        ))),
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    response
}

fn strip_hop_by_hop(headers: &mut HeaderMap) {
    for name in HOP_BY_HOP {
        if let Ok(header) = HeaderName::try_from(name) {
            headers.remove(header);
        }
    }
}
