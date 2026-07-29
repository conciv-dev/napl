use hyper::body::Incoming;
use hyper::Uri;
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;

pub const DEFAULT_UPSTREAM: &str = "https://api.anthropic.com";

pub type UpstreamClient = Client<HttpsConnector<HttpConnector>, Incoming>;

pub fn new_client() -> UpstreamClient {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let connector = hyper_rustls::HttpsConnectorBuilder::new()
        .with_webpki_roots()
        .https_or_http()
        .enable_http1()
        .build();
    Client::builder(TokioExecutor::new()).build(connector)
}

pub fn upstream_uri(upstream: &str, request: &Uri) -> Option<Uri> {
    let base: Uri = upstream.parse().ok()?;
    let scheme = base.scheme()?.clone();
    let authority = base.authority()?.clone();
    let path_and_query = request.path_and_query()?.clone();
    Uri::builder()
        .scheme(scheme)
        .authority(authority)
        .path_and_query(path_and_query)
        .build()
        .ok()
}
