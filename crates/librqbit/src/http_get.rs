//! BoltTorrent (issue #46): one HTTP(S) GET whose body is read as it comes, for files that are
//! not torrents. It goes the session's way like a .torrent link does: through its proxy, and in a
//! session bound to a network adapter through that adapter only, names included.

use std::time::Duration;

use anyhow::{Context, bail};
use bytes::Bytes;
use http::HeaderMap;

use crate::session::Session;

/// An answer: what the server said, and its body a piece at a time.
pub struct HttpAnswer {
    pub status: u16,
    /// Where the redirects led.
    pub url: url::Url,
    pub headers: HeaderMap,
    body: Body,
}

enum Body {
    Client(reqwest::Response),
    Bound(crate::bound_net::BoundBody),
}

impl HttpAnswer {
    fn of(response: reqwest::Response) -> Self {
        Self {
            status: response.status().as_u16(),
            url: response.url().clone(),
            headers: response.headers().clone(),
            body: Body::Client(response),
        }
    }

    /// The next bytes; None at the end. A body that ends before the length the server gave is an
    /// error.
    pub async fn chunk(&mut self) -> anyhow::Result<Option<Bytes>> {
        match &mut self.body {
            // The address stays out of the message: it can hold a personal key.
            Body::Client(r) => Ok(r.chunk().await.map_err(|e| e.without_url())?),
            Body::Bound(b) => b.chunk().await,
        }
    }
}

/// Asks a program of this computer directly: no proxy stands between two of them. Redirects are
/// followed only while they stay on this computer (`stays`).
pub async fn get_local(
    url: url::Url,
    headers: HeaderMap,
    stays: fn(&url::Url) -> bool,
) -> anyhow::Result<HttpAnswer> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() > 5 {
            attempt.error("too many redirects")
        } else if stays(attempt.url()) {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .context("Could not set up the HTTP client")?;
    let response = client.get(url).headers(headers).send().await;
    Ok(HttpAnswer::of(response.map_err(|e| e.without_url())?))
}

impl Session {
    /// GET with these headers, following up to `max_redirects` redirects. Whatever the server
    /// answers is an answer, a 404 too; an error is that it could not be asked.
    pub async fn http_get(
        &self,
        url: url::Url,
        headers: HeaderMap,
        max_redirects: usize,
    ) -> anyhow::Result<HttpAnswer> {
        if !matches!(url.scheme(), "http" | "https") {
            bail!("unsupported URL scheme {:?}", url.scheme());
        }
        if let Some(net) = self.bound_net() {
            let (status, url, headers, body) = net.get_streamed(url, headers, max_redirects).await?;
            return Ok(HttpAnswer { status, url, headers, body: Body::Bound(body) });
        }
        // The session's client follows ten at most, which is its own limit.
        let _ = max_redirects;
        let response = self.http_client().get(url).headers(headers).send().await;
        Ok(HttpAnswer::of(response.map_err(|e| e.without_url())?))
    }
}
