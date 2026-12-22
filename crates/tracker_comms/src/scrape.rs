//! BoltTorrent (issue #37): scraping, that is asking a tracker how many seeds and peers it knows
//! for several torrents at once, without joining their swarms (BEP 48 over HTTP, BEP 15 over
//! UDP). A torrent that waits for a seeding place does not announce, so this is the only way to
//! learn whether anybody wants it now.
//!
//! The requests go the way the announces go: the same [`TrackerNet`], the same UDP socket.

use std::{collections::HashMap, net::SocketAddr};

use anyhow::{Context, bail};
use buffers::ByteBuf;
use librqbit_core::hash_id::Id20;
use serde_derive::Deserialize;
use url::Url;

use crate::{
    net::TrackerNet,
    tracker_comms::{UdpTrackerResolveResult, udp_tracker_to_socket_addrs},
    tracker_comms_http::TrackerError,
    tracker_comms_udp::UdpTrackerClient,
};

/// The most torrents one request asks about. A UDP packet holds about 74 of them; an HTTP
/// request for 50 is under 4 KiB, below the usual 8 KiB limit on its first line.
pub const MAX_SCRAPE: usize = 50;

/// What a tracker says of one torrent, both numbers from one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scraped {
    pub seeders: u32,
    pub leechers: u32,
}

/// Where the tracker is scraped, if it can be: the same address over UDP, and over HTTP the
/// announce address with `announce` at the start of its last part replaced (BEP 48; a tracker
/// whose address has none there has no scrape).
pub fn scrape_url(announce: &Url) -> Option<Url> {
    match announce.scheme() {
        "udp" => Some(announce.clone()),
        "http" | "https" => {
            let (folder, last) = announce.path().rsplit_once('/')?;
            let path = format!("{folder}/scrape{}", last.strip_prefix("announce")?);
            let mut url = announce.clone();
            url.set_path(&path);
            Some(url)
        }
        _ => None,
    }
}

/// Asks the tracker at `announce` (its announce address) about up to [`MAX_SCRAPE`] torrents.
/// The answer holds the torrents the tracker told of: one it does not know may be missing.
pub async fn scrape(
    announce: &Url,
    hashes: &[Id20],
    net: &dyn TrackerNet,
    udp: &UdpTrackerClient,
) -> anyhow::Result<HashMap<Id20, Scraped>> {
    let url = scrape_url(announce).context("the tracker has no scrape address")?;
    let hashes = &hashes[..hashes.len().min(MAX_SCRAPE)];
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    if url.scheme() != "udp" {
        return scrape_http(url, hashes, net).await;
    }
    let host = url.host().context("missing host")?;
    let port = url.port().context("missing port")?;
    let (addr, other): (SocketAddr, Option<SocketAddr>) =
        match udp_tracker_to_socket_addrs(host, port, net).await? {
            UdpTrackerResolveResult::One(addr) => (addr, None),
            UdpTrackerResolveResult::Two(v4, v6) => (v4.into(), Some(v6.into())),
        };
    // One family is enough: the two answers are of the same tracker.
    let addr = [Some(addr), other]
        .into_iter()
        .flatten()
        .find(|a| udp.can_send_to(a))
        .context("no address of the tracker can be reached from here")?;
    let numbers = udp.scrape(addr, hashes).await?;
    anyhow::ensure!(!numbers.is_empty(), "the tracker told of no torrent");
    Ok(hashes.iter().copied().zip(numbers).collect())
}

async fn scrape_http(
    mut url: Url,
    hashes: &[Id20],
    net: &dyn TrackerNet,
) -> anyhow::Result<HashMap<Id20, Scraped>> {
    // A key in the address (`?passkey=…`) stays, before the torrents.
    let mut query = url.query().unwrap_or_default().to_owned();
    for hash in hashes {
        if !query.is_empty() {
            query.push('&');
        }
        query.push_str("info_hash=");
        query.push_str(&urlencoding::encode_binary(&hash.0));
    }
    url.set_query(Some(&query));
    let response = net.http_get(url).await?;
    if !(200..300).contains(&response.status) {
        bail!("tracker responded with HTTP {}", response.status);
    }
    parse_http(&response.body)
}

fn parse_http(body: &[u8]) -> anyhow::Result<HashMap<Id20, Scraped>> {
    #[derive(Deserialize)]
    struct Answer<'a> {
        #[serde(borrow)]
        files: HashMap<ByteBuf<'a>, File>,
    }
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        complete: Option<i64>,
        #[serde(default)]
        incomplete: Option<i64>,
    }
    if let Ok((error, _)) = bencode::from_bytes_with_rest::<TrackerError>(body) {
        bail!("tracker returned failure. Failure reason: {}", error.failure_reason);
    }
    let (answer, _) = bencode::from_bytes_with_rest::<Answer>(body).map_err(|e| e.into_kind())?;
    let number = |v: Option<i64>| Some(u32::try_from(v?.max(0)).unwrap_or(u32::MAX));
    Ok(answer
        .files
        .iter()
        .filter_map(|(hash, file)| {
            let numbers = Scraped {
                seeders: number(file.complete)?,
                leechers: number(file.incomplete)?,
            };
            Some((Id20::from_bytes(hash.0).ok()?, numbers))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::{net::IpAddr, sync::Arc};

    use futures::future::BoxFuture;
    use parking_lot::Mutex;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::net::HttpResponse;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    /// Answers every request with the same body and keeps the addresses asked.
    struct Net {
        body: Vec<u8>,
        status: u16,
        asked: Mutex<Vec<Url>>,
    }

    impl Net {
        fn new(status: u16, body: &[u8]) -> Self {
            Self { body: body.to_vec(), status, asked: Mutex::default() }
        }
    }

    impl TrackerNet for Net {
        fn http_get(&self, url: Url) -> BoxFuture<'static, anyhow::Result<HttpResponse>> {
            self.asked.lock().push(url);
            let answer = HttpResponse { status: self.status, body: self.body.clone() };
            Box::pin(async move { Ok(answer) })
        }
        fn resolve(&self, _: String) -> BoxFuture<'static, anyhow::Result<Vec<IpAddr>>> {
            Box::pin(async { Ok(vec!["127.0.0.1".parse()?]) })
        }
    }

    async fn client() -> UdpTrackerClient {
        UdpTrackerClient::new(CancellationToken::new(), None, true).await.unwrap()
    }

    #[test]
    fn the_scrape_address_is_made_of_the_announce_one() {
        for (announce, scrape) in [
            ("http://t.test/announce", Some("http://t.test/scrape")),
            ("http://t.test/key/announce.php?x=1", Some("http://t.test/key/scrape.php?x=1")),
            ("https://t.test:8080/a/announce/", None),
            ("http://t.test/a", None),
            ("http://t.test/", None),
            ("http://t.test/announce/me", None),
            ("udp://t.test:80/announce", Some("udp://t.test:80/announce")),
            ("wss://t.test/announce", None),
        ] {
            let got = scrape_url(&url(announce)).map(|u| u.to_string());
            assert_eq!(got.as_deref(), scrape, "{announce}");
        }
    }

    #[tokio::test]
    async fn an_http_tracker_is_asked_about_many_at_once() {
        let mut body = b"d5:filesd20:".to_vec();
        body.extend_from_slice(&[1; 20]);
        body.extend_from_slice(b"d8:completei5e10:downloadedi50e10:incompletei10e4:name1:xe20:");
        body.extend_from_slice(&[2; 20]);
        body.extend_from_slice(b"d8:completei-1e10:incompletei99999999999ee20:");
        // Without one of the numbers it says nothing of the torrent.
        body.extend_from_slice(&[4; 20]);
        body.extend_from_slice(b"d8:completei7eee5:flagsd20:min_request_intervali900eee");
        let net = Net::new(200, &body);
        let hashes = [1u8, 2, 3, 4].map(|b| Id20::new([b; 20]));
        let got = scrape(&url("http://t.test/announce?key=a%26b"), &hashes, &net, &client().await)
            .await
            .unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[&hashes[0]], Scraped { seeders: 5, leechers: 10 });
        assert_eq!(got[&hashes[1]], Scraped { seeders: 0, leechers: u32::MAX });
        let asked = net.asked.lock().clone();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].path(), "/scrape");
        let query = asked[0].query().unwrap();
        assert!(query.starts_with("key=a%26b&info_hash=%01%01"), "{query}");
        assert_eq!(query.matches("info_hash=").count(), 4);
    }

    #[tokio::test]
    async fn a_refusal_is_an_error() {
        let one = [Id20::new([1; 20])];
        let t = url("http://t.test/announce");
        for (status, body, says) in [
            (404, &b"no"[..], "404"),
            (200, &b"d14:failure reason9:no scrapee"[..], "no scrape"),
            (200, &b"<html>"[..], ""),
            (200, &b"d8:intervali1800ee"[..], ""),
        ] {
            let e = scrape(&t, &one, &Net::new(status, body), &client().await).await.unwrap_err();
            assert!(format!("{e:#}").contains(says), "{e:#}");
        }
        let none = scrape(&t, &[], &Net::new(500, b""), &client().await).await.unwrap();
        assert!(none.is_empty());
    }

    /// Over UDP the answer has the numbers in the order asked, no more than fit a packet; a
    /// tracker that forgot the connection gets a new one at the next try.
    #[tokio::test]
    async fn a_udp_tracker_answers_in_the_order_asked() {
        let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = sock.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let mut refused = false;
            loop {
                let (len, from) = sock.recv_from(&mut buf).await.unwrap();
                let (action, tid) = (buf[8..12].to_vec(), &buf[12..16]);
                let mut answer = [&action[..], tid].concat();
                if action == [0, 0, 0, 0] {
                    answer.extend_from_slice(&[9; 8]);
                } else if !std::mem::replace(&mut refused, true) {
                    answer[3] = 3;
                    answer.extend_from_slice(b"who are you\0");
                } else {
                    let hashes = &buf[16..len];
                    log.lock().push((buf[..8].to_vec(), hashes.len() / 20));
                    for hash in hashes.chunks(20) {
                        for v in [u32::from(hash[0]), 77, u32::from(hash[0]) * 2] {
                            answer.extend_from_slice(&v.to_be_bytes());
                        }
                    }
                }
                sock.send_to(&answer, from).await.unwrap();
            }
        });
        let hashes: Vec<Id20> = (0..60u8).map(|b| Id20::new([b; 20])).collect();
        let (t, net, udp) = (url(&format!("udp://t.test:{port}")), Net::new(500, b""), client().await);
        let e = scrape(&t, &hashes, &net, &udp).await.unwrap_err();
        assert!(format!("{e:#}").contains("who are you"), "{e:#}");
        let got = scrape(&t, &hashes, &net, &udp).await.unwrap();
        assert_eq!(got.len(), MAX_SCRAPE);
        assert_eq!(got[&hashes[7]], Scraped { seeders: 7, leechers: 14 });
        assert_eq!(*asked.lock(), [(vec![9; 8], MAX_SCRAPE)]);
        assert!(net.asked.lock().is_empty());
    }
}
