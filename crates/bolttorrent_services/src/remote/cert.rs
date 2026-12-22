//! The HTTPS check of the remote client. A certificate the system trusts passes, as in a
//! browser. Any other one passes only when it is exactly the one the person agreed to: its
//! SHA-256 is kept with the server's address, and another certificate, even from the same
//! server, asks again. There is no way to switch the check off, and nothing is sent before it
//! has passed (the password least of all): the check is a part of the TLS handshake.
//!
//! What a refused certificate says about itself (whom it is for, who made it, until when) is
//! read here for the question the window asks. The reader takes bytes of a server nobody trusts
//! yet, so it never panics: what it cannot read is empty.

use std::sync::Arc;

use parking_lot::Mutex;
#[cfg(not(target_family = "wasm"))]
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::CryptoProvider,
};
#[cfg(not(target_family = "wasm"))]
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest as _, Sha256};

/// What is wrong with a certificate this computer does not trust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CertTrouble {
    /// Nobody this computer trusts vouches for it: made by the server itself, or by an
    /// authority of its own.
    Unknown,
    /// It is for another address.
    WrongName,
    Expired,
    NotYetValid,
    /// Its maker took it back. Never to be agreed to.
    Revoked,
    /// The check said something else.
    Other(String),
}

/// A certificate the check did not pass, for the person to look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCert {
    /// SHA-256, 64 small hex digits.
    pub fingerprint: String,
    pub trouble: CertTrouble,
    /// Whom it is for and who made it; empty when it does not say.
    pub subject: String,
    pub issuer: String,
    /// The addresses it is for.
    pub names: Vec<String>,
    /// Unix seconds; 0 when it does not say.
    pub from: i64,
    pub until: i64,
    /// The person agreed to another certificate of this server before.
    pub changed: bool,
}

impl RemoteCert {
    /// Whether the person may agree to it: not to one its maker took back.
    pub fn may_accept(&self) -> bool {
        self.trouble != CertTrouble::Revoked
    }

    /// "4F:0C:…", as other programs show it.
    pub fn fingerprint_shown(&self) -> String {
        let up = self.fingerprint.to_ascii_uppercase();
        let pairs: Vec<&str> = up
            .as_bytes()
            .chunks(2)
            .filter_map(|c| std::str::from_utf8(c).ok())
            .collect();
        pairs.join(":")
    }
}

/// The certificate the last handshake refused.
pub type Seen = Arc<Mutex<Option<RemoteCert>>>;

/// The system's check, and beside it the one certificate the person agreed to.
#[cfg(not(target_family = "wasm"))]
#[derive(Debug)]
struct Check {
    system: Arc<dyn ServerCertVerifier>,
    pinned: Option<String>,
    seen: Seen,
}

pub fn fingerprint(der: &[u8]) -> String {
    hex::encode(Sha256::digest(der))
}

#[cfg(not(target_family = "wasm"))]
fn trouble_of(e: &rustls::Error) -> CertTrouble {
    let rustls::Error::InvalidCertificate(c) = e else {
        return CertTrouble::Other(e.to_string());
    };
    match c {
        CertificateError::UnknownIssuer => CertTrouble::Unknown,
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => CertTrouble::Expired,
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            CertTrouble::NotYetValid
        }
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            CertTrouble::WrongName
        }
        CertificateError::Revoked => CertTrouble::Revoked,
        other => trouble_of_number(&format!("{other} {other:?}"))
            .unwrap_or_else(|| CertTrouble::Other(other.to_string())),
    }
}

/// Most of what the system says the verifier only passes on, with the system's number.
fn trouble_of_number(said: &str) -> Option<CertTrouble> {
    [
        // Windows: the server does not send the certificate's maker (CERT_E_CHAINING).
        ("-2146762486", CertTrouble::Unknown),
        // A Mac, for a certificate the server made itself (errSecNotTrusted).
        ("-67843", CertTrouble::Unknown),
        // errSecCertificateExpired, errSecCertificateNotValidYet.
        ("-67818", CertTrouble::Expired),
        ("-67819", CertTrouble::NotYetValid),
    ]
    .into_iter()
    .find_map(|(number, trouble)| said.contains(number).then_some(trouble))
}

#[cfg(not(target_family = "wasm"))]
impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let print = fingerprint(end_entity);
        if self.pinned.as_deref() == Some(print.as_str()) {
            return Ok(ServerCertVerified::assertion());
        }
        self.system
            .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
            .inspect_err(|e| {
                let said = read(end_entity);
                *self.seen.lock() = Some(RemoteCert {
                    fingerprint: print,
                    trouble: trouble_of(e),
                    subject: said.subject,
                    issuer: said.issuer,
                    names: said.names,
                    from: said.from,
                    until: said.until,
                    changed: self.pinned.is_some(),
                });
            })
    }

    // The server must hold the certificate's key, an agreed one too.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.system.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.system.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.system.supported_verify_schemes()
    }
}

/// TLS for one server: the system's check, or exactly the certificate `pinned` (its SHA-256).
/// `seen` gets the certificate a handshake refused.
#[cfg(not(target_family = "wasm"))]
pub fn config(pinned: Option<String>, seen: Seen) -> Result<ClientConfig, rustls::Error> {
    let provider: Arc<CryptoProvider> = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let system = Arc::new(rustls_platform_verifier::Verifier::new(provider.clone())?);
    with_check(provider, Check { system, pinned, seen })
}

#[cfg(not(target_family = "wasm"))]
fn with_check(provider: Arc<CryptoProvider>, check: Check) -> Result<ClientConfig, rustls::Error> {
    Ok(ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        // Not a way round the check: `Check` is the system's one with the agreed certificate.
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(check))
        .with_no_client_auth())
}

// ---- what a certificate says (X.509, DER) ---------------------------------------------------

#[derive(Default, Debug, PartialEq, Eq)]
struct Said {
    subject: String,
    issuer: String,
    names: Vec<String>,
    from: i64,
    until: i64,
}

/// One element: its tag, its content and what follows it.
fn element(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = b.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let (digits, rest) = rest.split_at(n);
        (
            digits.iter().fold(0usize, |l, d| (l << 8) | usize::from(*d)),
            rest,
        )
    };
    (len <= rest.len()).then(|| {
        let (content, after) = rest.split_at(len);
        (tag, content, after)
    })
}

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const OID: u8 = 0x06;
/// commonName, organizationName, subjectAltName.
const CN: &[u8] = &[0x55, 0x04, 0x03];
const ORG: &[u8] = &[0x55, 0x04, 0x0a];
const ALT_NAME: &[u8] = &[0x55, 0x1d, 0x11];

/// The elements inside `b`, up to a sane number.
fn elements(mut b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    while let Some((tag, content, rest)) = element(b) {
        out.push((tag, content));
        b = rest;
        if out.len() >= 256 {
            break;
        }
    }
    out
}

/// The text of a string element, without what would break a line of the question.
fn text(tag: u8, b: &[u8]) -> String {
    let s = if tag == 0x1e {
        // BMPString: UTF-16, big end first
        let units: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(b).into_owned()
    };
    plain(&s)
}

/// No control characters and no marks that turn the direction of the text: the server wrote it,
/// and it stands in a question about trust.
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
        .take(120)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// "nas.local", or "nas.local (Home)": the common name and the organisation.
fn name(b: &[u8]) -> String {
    let (mut cn, mut org) = (String::new(), String::new());
    for (tag, set) in elements(b) {
        if tag != SET {
            continue;
        }
        for (tag, pair) in elements(set) {
            if tag != SEQUENCE {
                continue;
            }
            if let [(OID, id), (t, value), ..] = elements(pair)[..] {
                if id == CN && cn.is_empty() {
                    cn = text(t, value);
                } else if id == ORG && org.is_empty() {
                    org = text(t, value);
                }
            }
        }
    }
    match (cn.is_empty(), org.is_empty() || org == cn) {
        (false, true) => cn,
        (false, false) => format!("{cn} ({org})"),
        (true, _) => org,
    }
}

/// UTCTime ("261221093000Z") or GeneralizedTime ("20261221093000Z"); 0 for anything else.
fn time(tag: u8, b: &[u8]) -> i64 {
    let read = || {
        let s = std::str::from_utf8(b).ok()?.strip_suffix('Z')?.to_owned();
        let s = match tag {
            0x17 => {
                let y: u32 = s.get(..2)?.parse().ok()?;
                format!("{}{s}", if y < 50 { "20" } else { "19" })
            }
            0x18 => s,
            _ => return None,
        };
        chrono::NaiveDateTime::parse_from_str(&s, "%Y%m%d%H%M%S")
            .ok()
            .map(|t| t.and_utc().timestamp())
    };
    read().unwrap_or(0)
}

fn alt_names(b: &[u8]) -> Vec<String> {
    let Some((SEQUENCE, list, _)) = element(b) else {
        return Vec::new();
    };
    elements(list)
        .into_iter()
        .filter_map(|(tag, v)| match tag {
            // dNSName
            0x82 => Some(text(tag, v)),
            // iPAddress
            0x87 => match v.len() {
                4 => <[u8; 4]>::try_from(v)
                    .ok()
                    .map(|a| std::net::Ipv4Addr::from(a).to_string()),
                16 => <[u8; 16]>::try_from(v)
                    .ok()
                    .map(|a| std::net::Ipv6Addr::from(a).to_string()),
                _ => None,
            },
            _ => None,
        })
        .filter(|n| !n.is_empty())
        .take(32)
        .collect()
}

fn read(der: &[u8]) -> Said {
    let mut said = Said::default();
    let Some((SEQUENCE, cert, _)) = element(der) else {
        return said;
    };
    let Some((SEQUENCE, tbs, _)) = element(cert) else {
        return said;
    };
    let mut parts = elements(tbs);
    // The version, which the first ones did not write.
    if parts.first().is_some_and(|x| x.0 == 0xa0) {
        parts.remove(0);
    }
    // serial, algorithm, issuer, validity, subject, key, …
    if let Some((SEQUENCE, b)) = parts.get(2) {
        said.issuer = name(b);
    }
    if let Some((SEQUENCE, b)) = parts.get(3)
        && let [(t0, from), (t1, until), ..] = elements(b)[..]
    {
        said.from = time(t0, from);
        said.until = time(t1, until);
    }
    if let Some((SEQUENCE, b)) = parts.get(4) {
        said.subject = name(b);
    }
    let extensions = parts.iter().find(|x| x.0 == 0xa3).and_then(|x| element(x.1));
    if let Some((SEQUENCE, list, _)) = extensions {
        for (_, ext) in elements(list) {
            let ext = elements(ext);
            if let (Some((OID, id)), Some((_, value))) = (ext.first(), ext.last())
                && *id == ALT_NAME
            {
                said.names = alt_names(value);
            }
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_certificate_says_whom_it_is_for() {
        let key = rcgen::KeyPair::generate().unwrap();
        let mut p =
            rcgen::CertificateParams::new(vec!["nas.local".into(), "192.168.1.20".into(), "::1".into()])
                .unwrap();
        p.distinguished_name = rcgen::DistinguishedName::new();
        p.distinguished_name
            .push(rcgen::DnType::CommonName, "nas\u{202e}.local\n");
        p.distinguished_name
            .push(rcgen::DnType::OrganizationName, "Home");
        p.not_before = rcgen::date_time_ymd(2026, 1, 2);
        p.not_after = rcgen::date_time_ymd(2061, 3, 4);
        let cert = p.self_signed(&key).unwrap();
        let said = read(cert.der());
        assert_eq!(said.subject, "nas.local (Home)", "no marks that turn the text");
        assert_eq!(said.issuer, said.subject);
        assert_eq!(said.names, ["nas.local", "192.168.1.20", "::1"]);
        assert_eq!(said.from, 1_767_312_000);
        // past 2049 the time is written the long way
        assert_eq!(said.until, 2_877_120_000);
        let print = fingerprint(cert.der());
        assert_eq!(print.len(), 64);
        let c = RemoteCert {
            fingerprint: print.clone(),
            trouble: CertTrouble::Unknown,
            subject: said.subject,
            issuer: said.issuer,
            names: said.names,
            from: said.from,
            until: said.until,
            changed: false,
        };
        assert_eq!(c.fingerprint_shown().replace(':', "").to_lowercase(), print);
        assert_eq!(c.fingerprint_shown().len(), 95);
        assert!(c.may_accept());
        assert!(!RemoteCert { trouble: CertTrouble::Revoked, ..c }.may_accept());
    }

    #[test]
    fn damaged_certificates_are_read_without_a_panic() {
        let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let der = ck.cert.der().to_vec();
        for n in 0..der.len() {
            read(&der[..n]);
            let mut b = der.clone();
            b[n] ^= 0xff;
            read(&b);
            b[n] = 0x84;
            read(&b);
        }
        assert_eq!(read(b""), Said::default());
        assert_eq!(read(&[0x30, 0x84, 0xff, 0xff, 0xff, 0xff]), Said::default());
        assert_eq!(time(0x17, b"not a time"), 0);
        assert_eq!(time(0x17, "é1221093000Z".as_bytes()), 0);
    }

    #[test]
    fn the_checks_words_are_told_apart() {
        let of = |c| trouble_of(&rustls::Error::InvalidCertificate(c));
        assert_eq!(of(CertificateError::UnknownIssuer), CertTrouble::Unknown);
        assert_eq!(of(CertificateError::Expired), CertTrouble::Expired);
        assert_eq!(of(CertificateError::NotValidYet), CertTrouble::NotYetValid);
        assert_eq!(of(CertificateError::NotValidForName), CertTrouble::WrongName);
        assert_eq!(of(CertificateError::Revoked), CertTrouble::Revoked);
        assert!(matches!(of(CertificateError::BadEncoding), CertTrouble::Other(_)));
        // the system's own words, as the verifier passes them on
        let mac = "“nas.local” certificate is not trusted: -67843";
        assert_eq!(trouble_of_number(mac), Some(CertTrouble::Unknown));
        assert_eq!(trouble_of_number("“nas.local” certificate is expired: -67818"), Some(CertTrouble::Expired));
        assert_eq!(trouble_of_number("something else: -67800"), None);
    }
}
