//! The saved servers of the remote client: `remotes.json` in the data folder. A password or an
//! API key is kept only encrypted for this user (`dpapi`: Windows DPAPI, the keychain's key on
//! a Mac), and only for the address, the user name and the way of signing in it was typed for:
//! change one of them, and it has to be typed again. The certificate the person agreed to goes
//! with the address in the same way.

use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{Secret, normalize_url, types::*};

const FILE: &str = "remotes.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    servers: Vec<Profile>,
    /// The one that was open last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Profile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    auth: RemoteAuth,
    /// `dpapi::protect` of the password or key; empty: none kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    secret_sealed: String,
    /// SHA-256 of the certificate the person agreed to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    certificate: Option<String>,
}

impl Profile {
    /// The same door: what was typed for one opens the other.
    fn same_door(&self, url: &url::Url, username: &str, auth: RemoteAuth) -> bool {
        self.auth == auth
            && (auth == RemoteAuth::Key || self.username == username)
            && self.same_server(url)
    }

    fn same_server(&self, url: &url::Url) -> bool {
        normalize_url(&self.url).ok().as_ref() == Some(url)
    }

    fn shown(&self) -> RemoteServer {
        RemoteServer {
            id: self.id.clone(),
            name: if self.name.is_empty() {
                host_name(&self.url)
            } else {
                self.name.clone()
            },
            url: self.url.clone(),
            username: self.username.clone(),
            auth: self.auth,
            has_secret: !self.secret_sealed.is_empty(),
            pinned: self.certificate.clone(),
        }
    }
}

/// A saved server in a copy of the settings (`backup`, issue #37): all but its password.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarriedServer {
    pub name: String,
    pub url: String,
    pub username: String,
    pub auth: RemoteAuth,
    /// SHA-256 of the certificate the person agreed to there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate: Option<String>,
}

/// The password or API key of a server of a copy, and the door it opens. Only in the copy's
/// part for passwords.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CarriedSecret {
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub auth: RemoteAuth,
    pub secret: String,
}

impl std::fmt::Debug for CarriedSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CarriedSecret({})", self.url)
    }
}

/// What bringing a copy's servers in does or did.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RemotesCarried {
    /// The names of those that are not here yet.
    pub new: Vec<String>,
    /// Those whose address cannot be used: left out.
    pub bad: usize,
}

/// "nas.local" of "http://nas.local:8080/".
fn host_name(url: &str) -> String {
    normalize_url(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_owned())
}

/// Puts the servers of a copy into `saved` (`Profiles::carry_in`). True: a password could not be
/// encrypted, and is not kept.
#[cfg(not(target_family = "wasm"))]
fn merge(saved: &mut Saved, list: &[CarriedServer], secrets: &[CarriedSecret]) -> (RemotesCarried, bool) {
    let (mut out, mut unkept) = (RemotesCarried::default(), false);
    for one in list {
        let form = check(RemoteEdit {
            name: one.name.clone(),
            url: one.url.clone(),
            username: one.username.clone(),
            auth: one.auth,
            ..RemoteEdit::default()
        });
        let Ok(Checked { edit, url }) = form else {
            out.bad += 1;
            continue;
        };
        let typed = secrets.iter().find(|s| {
            (&s.url, &s.username, s.auth) == (&one.url, &one.username, one.auth) && !s.secret.is_empty()
        });
        let sealed = typed.and_then(|s| {
            crate::dpapi::protect(&s.secret)
                .inspect_err(|e| {
                    tracing::warn!("Could not encrypt a remote server's password: {e:#}");
                    unkept = true;
                })
                .ok()
        });
        if let Some(here) =
            saved.servers.iter_mut().find(|p| p.same_door(&url, &edit.username, edit.auth))
        {
            // Its certificate too: another one is agreed to by the person, not by a file.
            if here.name.is_empty() {
                here.name = edit.name;
            }
            if let Some(sealed) = sealed {
                here.secret_sealed = sealed;
            }
            continue;
        }
        let hex = |c: &String| c.len() == 64 && c.bytes().all(|b| b.is_ascii_hexdigit());
        let next = Profile {
            id: crate::files::new_id(&edit.url),
            name: edit.name,
            url: edit.url,
            username: edit.username,
            auth: edit.auth,
            secret_sealed: sealed.unwrap_or_default(),
            certificate: one
                .certificate
                .clone()
                .filter(|c| url.scheme() == "https" && hex(c))
                .map(|c| c.to_ascii_lowercase()),
        };
        out.new.push(next.shown().name);
        saved.servers.push(next);
    }
    (out, unkept)
}

/// A form that can be used: its address cleaned, its texts trimmed.
pub(super) struct Checked {
    pub edit: RemoteEdit,
    pub url: url::Url,
}

pub(super) fn check(mut edit: RemoteEdit) -> Result<Checked> {
    let url = normalize_url(&edit.url)?;
    edit.url = url.to_string();
    edit.name = edit.name.trim().to_owned();
    edit.username = match edit.auth {
        RemoteAuth::Password => edit.username.trim().to_owned(),
        RemoteAuth::Key => String::new(),
    };
    // A key is pasted, often with a space or a line's end; a password may hold both.
    if edit.auth == RemoteAuth::Key {
        edit.secret = edit.secret.map(|s| s.trim().to_owned());
    }
    edit.secret = edit.secret.filter(|s| !s.is_empty());
    Ok(Checked { edit, url })
}

#[cfg(not(target_family = "wasm"))]
pub(super) struct Profiles {
    file: PathBuf,
    saved: Mutex<Saved>,
}

#[cfg(not(target_family = "wasm"))]
impl Profiles {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join(FILE);
        let mut saved: Saved = crate::files::load(&file);
        for p in &mut saved.servers {
            if p.id.is_empty() {
                p.id = crate::files::new_id(&p.url);
            }
        }
        Self {
            file,
            saved: Mutex::new(saved),
        }
    }

    /// Changes the list and writes it; a list that cannot be written stays as it was. No second
    /// copy is kept (`files::save` would keep one): it would hold what was just forgotten.
    fn change<T>(&self, f: impl FnOnce(&mut Saved) -> T) -> Result<T> {
        let mut saved = self.saved.lock();
        let mut next = saved.clone();
        let r = f(&mut next);
        if next != *saved {
            crate::files::writable(&self.file)
                .and_then(|()| bolttorrent_core::store::save_json(&self.file, &next))
                .map_err(|e| {
                    tracing::warn!("Could not save the remote servers: {e:#}");
                    RemoteFault::NotSaved(format!("{e:#}"))
                })?;
            *saved = next;
        }
        Ok(r)
    }

    pub fn all(&self) -> Vec<RemoteServer> {
        self.saved.lock().servers.iter().map(Profile::shown).collect()
    }

    pub fn last(&self) -> Option<String> {
        let s = self.saved.lock();
        s.last
            .clone()
            .filter(|id| s.servers.iter().any(|p| p.id == *id))
    }

    /// The password or key for a form: the typed one, or the kept one when it is for the same
    /// address and user.
    pub fn secret(&self, c: &Checked) -> Result<Option<Secret>> {
        if let Some(s) = &c.edit.secret {
            return Ok(Some(Secret::new(s.clone())));
        }
        let sealed = {
            let s = self.saved.lock();
            s.servers
                .iter()
                .find(|p| Some(&p.id) == c.edit.id.as_ref())
                .filter(|p| p.same_door(&c.url, &c.edit.username, c.edit.auth))
                .map(|p| p.secret_sealed.clone())
                .filter(|s| !s.is_empty())
        };
        sealed
            .map(|sealed| {
                crate::dpapi::unprotect(&sealed).map(Secret::new).map_err(|e| {
                    tracing::warn!("A remote server's saved password: {e:#}");
                    RemoteFault::SavedSecret
                })
            })
            .transpose()
    }

    /// The certificate agreed to for this address.
    pub fn certificate(&self, c: &Checked) -> Option<String> {
        let s = self.saved.lock();
        s.servers
            .iter()
            .find(|p| Some(&p.id) == c.edit.id.as_ref())
            .filter(|p| p.same_server(&c.url))
            .and_then(|p| p.certificate.clone())
    }

    /// Saves a form: a new server, or the changed one. `secret`: what the session signed in
    /// with, for a form that only says to keep it. `certificate`: the one just agreed to.
    /// The second answer says why the password was not kept as asked.
    pub fn save(
        &self,
        c: &Checked,
        secret: Option<&Secret>,
        certificate: Option<String>,
    ) -> Result<(RemoteServer, Option<RemoteFault>)> {
        let mut unkept = None;
        let sealed = if !c.edit.remember {
            Some(String::new())
        } else {
            // None: the one already kept, if it is for the same door
            secret.map(|s| {
                crate::dpapi::protect(s.text()).unwrap_or_else(|e| {
                    tracing::warn!("Could not encrypt a remote server's password: {e:#}");
                    unkept = Some(RemoteFault::SecretNotSaved);
                    String::new()
                })
            })
        };
        let server = self.change(|s| {
            let i = c
                .edit
                .id
                .as_ref()
                .and_then(|id| s.servers.iter().position(|p| p.id == *id));
            let old = i.map(|i| s.servers[i].clone()).unwrap_or_default();
            let next = Profile {
                id: if old.id.is_empty() {
                    crate::files::new_id(&c.edit.url)
                } else {
                    old.id.clone()
                },
                name: c.edit.name.clone(),
                url: c.edit.url.clone(),
                username: c.edit.username.clone(),
                auth: c.edit.auth,
                secret_sealed: sealed.unwrap_or_else(|| {
                    if old.same_door(&c.url, &c.edit.username, c.edit.auth) {
                        old.secret_sealed.clone()
                    } else {
                        String::new()
                    }
                }),
                certificate: certificate
                    .or_else(|| old.certificate.clone().filter(|_| old.same_server(&c.url)))
                    .filter(|_| c.url.scheme() == "https"),
            };
            let shown = next.shown();
            match i {
                Some(i) => s.servers[i] = next,
                None => s.servers.push(next),
            }
            shown
        })?;
        Ok((server, unkept))
    }

    pub fn carry_out(&self) -> Vec<CarriedServer> {
        let of = |p: &Profile| CarriedServer {
            name: p.name.clone(),
            url: p.url.clone(),
            username: p.username.clone(),
            auth: p.auth,
            certificate: p.certificate.clone(),
        };
        self.saved.lock().servers.iter().map(of).collect()
    }

    /// The passwords and keys kept here, as they were typed. One that cannot be read is left out.
    pub fn secrets_out(&self) -> Vec<CarriedSecret> {
        let servers = self.saved.lock().servers.clone();
        let of = |p: Profile| {
            let secret = crate::dpapi::unprotect(&p.secret_sealed)
                .inspect_err(|e| tracing::warn!("A remote server's saved password: {e:#}"))
                .ok()?;
            Some(CarriedSecret { url: p.url, username: p.username, auth: p.auth, secret })
        };
        servers.into_iter().filter(|p| !p.secret_sealed.is_empty()).filter_map(of).collect()
    }

    /// What `carry_in` would do, changing nothing.
    pub fn carry_look(&self, list: &[CarriedServer]) -> RemotesCarried {
        merge(&mut self.saved.lock().clone(), list, &[]).0
    }

    /// Adds the copy's servers that are not here. One is here when its address, its user name and
    /// its way of signing in are: that one keeps all it has, and gets the copy's name when it has
    /// none, and its password from `secrets`. Nothing here is removed, and none is opened.
    pub fn carry_in(&self, list: &[CarriedServer], secrets: &[CarriedSecret]) -> Result<RemotesCarried> {
        let (out, unkept) = self.change(|saved| merge(saved, list, secrets))?;
        if unkept { Err(RemoteFault::SecretNotSaved) } else { Ok(out) }
    }

    pub fn opened(&self, id: &str) -> Result<()> {
        self.change(|s| s.last = Some(id.to_owned()))
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        self.change(|s| {
            s.servers.retain(|p| p.id != id);
            if s.last.as_deref() == Some(id) {
                s.last = None;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(url: &str, secret: Option<&str>) -> RemoteEdit {
        RemoteEdit {
            url: url.into(),
            username: "admin".into(),
            secret: secret.map(Into::into),
            remember: true,
            ..Default::default()
        }
    }

    fn save(p: &Profiles, e: RemoteEdit) -> RemoteServer {
        let c = check(e).unwrap();
        let secret = p.secret(&c).unwrap();
        p.save(&c, secret.as_ref(), None).unwrap().0
    }

    #[test]
    fn servers_are_kept_edited_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let p = Profiles::load(dir.path());
        assert!(p.all().is_empty() && p.last().is_none());
        let a = save(&p, edit("nas.local:8080", None));
        assert_eq!((a.name.as_str(), a.url.as_str()), ("nas.local", "http://nas.local:8080/"));
        let b = save(
            &p,
            RemoteEdit {
                name: " Seedbox ".into(),
                ..edit("https://box.example/qbt", None)
            },
        );
        assert_eq!(b.name, "Seedbox");
        p.opened(&b.id).unwrap();
        // the same after a start
        let p = Profiles::load(dir.path());
        assert_eq!(p.all(), [a.clone(), b.clone()]);
        assert_eq!(p.last(), Some(b.id.clone()));
        // an edit keeps its place and id
        let a2 = save(
            &p,
            RemoteEdit {
                name: "Home".into(),
                ..(&a).into()
            },
        );
        assert_eq!((a2.id.as_str(), a2.name.as_str()), (a.id.as_str(), "Home"));
        assert_eq!(p.all()[0].name, "Home");
        p.forget(&b.id).unwrap();
        assert_eq!(p.all().len(), 1);
        assert_eq!(p.last(), None);
        assert_eq!(Profiles::load(dir.path()).all(), p.all());
        assert!(!dir.path().join("remotes.json.bak").exists());
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_secret_is_encrypted_and_only_for_its_door() {
        let dir = tempfile::tempdir().unwrap();
        let p = Profiles::load(dir.path());
        let a = save(&p, edit("https://box.example", Some("hunter2-secret")));
        assert!(a.has_secret);
        let file = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(!file.contains("hunter2") && file.contains("secret_sealed"), "{file}");
        let of = |e: RemoteEdit| {
            let c = check(e).unwrap();
            p.secret(&c).unwrap().map(|s| s.text().to_owned())
        };
        let same: RemoteEdit = (&a).into();
        assert_eq!(of(same.clone()).as_deref(), Some("hunter2-secret"));
        // another address, user or way of signing in gets nothing
        for other in [
            RemoteEdit { url: "https://evil.example".into(), ..same.clone() },
            RemoteEdit { url: "http://box.example".into(), ..same.clone() },
            RemoteEdit { username: "someone".into(), ..same.clone() },
            RemoteEdit { auth: RemoteAuth::Key, ..same.clone() },
            RemoteEdit { id: None, ..same.clone() },
        ] {
            assert_eq!(of(other), None);
        }
        // and saving the form so forgets it
        let moved = save(&p, RemoteEdit { url: "https://new.example".into(), ..same });
        assert!(!moved.has_secret);
        // «remember» off forgets it too
        let again = save(&p, RemoteEdit { secret: Some("x".into()), ..(&moved).into() });
        assert!(!again.has_secret, "remember came from the server, which kept none");
        let again = save(&p, RemoteEdit { secret: Some("x".into()), remember: true, ..(&moved).into() });
        assert!(again.has_secret);
        let off = save(&p, RemoteEdit { remember: false, ..(&again).into() });
        assert!(!off.has_secret);
        assert!(!std::fs::read_to_string(dir.path().join(FILE)).unwrap().contains("sealed"));
    }

    #[test]
    fn an_agreed_certificate_goes_with_its_address() {
        let dir = tempfile::tempdir().unwrap();
        let p = Profiles::load(dir.path());
        let c = check(edit("https://nas.local", None)).unwrap();
        let (a, _) = p.save(&c, None, Some("ab".into())).unwrap();
        assert_eq!(a.pinned.as_deref(), Some("ab"));
        // kept when only the name changes
        let named = save(&p, RemoteEdit { name: "NAS".into(), ..(&a).into() });
        assert_eq!(named.pinned.as_deref(), Some("ab"));
        let c = check((&named).into()).unwrap();
        assert_eq!(p.certificate(&c).as_deref(), Some("ab"));
        // gone with the address
        let c = check(RemoteEdit { url: "https://other.local".into(), ..(&named).into() }).unwrap();
        assert_eq!(p.certificate(&c), None);
        let moved = save(&p, RemoteEdit { url: "https://other.local".into(), ..(&named).into() });
        assert_eq!(moved.pinned, None);
    }

    #[test]
    fn a_damaged_list_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), [0u8; 64]).unwrap();
        let p = Profiles::load(dir.path());
        assert!(p.all().is_empty());
        save(&p, edit("nas.local", None));
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("remotes.json.bad-"));
        assert!(kept, "the damaged file is still there");
        // fields of a later version, and missing ones, do no harm
        std::fs::write(
            dir.path().join(FILE),
            r#"{"servers":[{"url":"http://a/","colour":"red"}],"more":1}"#,
        )
        .unwrap();
        let all = Profiles::load(dir.path()).all();
        assert_eq!(all.len(), 1);
        assert!(!all[0].id.is_empty());
    }

    fn carried(url: &str, username: &str) -> CarriedServer {
        CarriedServer { url: url.into(), username: username.into(), ..Default::default() }
    }

    /// Issue #37: the servers of another computer are added to the ones here, which stay as they
    /// are; nothing is opened.
    #[test]
    fn servers_of_a_copy_are_added_by_address() {
        let (there, here) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (there, mine) = (Profiles::load(there.path()), Profiles::load(here.path()));
        let pin = "ab".repeat(32);
        let c = check(RemoteEdit { name: "NAS".into(), ..edit("https://nas.local", None) }).unwrap();
        there.save(&c, None, Some(pin.clone())).unwrap();
        save(&there, edit("box.example:8080/qbt/", None));
        let c = check(RemoteEdit { name: "Mine".into(), ..edit("http://box.example:8080/qbt", None) });
        let own = mine.save(&c.unwrap(), None, None).unwrap().0;

        let list = there.carry_out();
        let told = RemotesCarried { new: vec!["NAS".into()], bad: 0 };
        assert_eq!(mine.carry_look(&list), told);
        assert_eq!(mine.all().len(), 1, "a look changes nothing");
        assert_eq!(mine.carry_in(&list, &[]).unwrap(), told);
        let all = mine.all();
        assert_eq!((all.len(), &all[0]), (2, &own));
        assert_eq!((all[1].name.as_str(), all[1].pinned.as_ref()), ("NAS", Some(&pin)));
        assert!(!all[1].has_secret && mine.last().is_none());
        assert_eq!(Profiles::load(here.path()).all(), all, "it is on the disk");
        assert_eq!(mine.carry_in(&list, &[]).unwrap(), RemotesCarried::default());

        // Another account there is another server; a bad address and a bad certificate are not
        // taken, and the certificate agreed to here stays.
        let bad = "zz".repeat(32);
        let mut other = carried("https://nas.local/", "guest");
        other.certificate = Some(bad.clone());
        let mut known = carried("https://nas.local", "admin");
        known.certificate = Some("cd".repeat(32));
        let list = [other, known, carried("ftp://x", ""), carried("http://a:b@c/", "")];
        let done = mine.carry_in(&list, &[]).unwrap();
        assert_eq!(done, RemotesCarried { new: vec!["nas.local".into()], bad: 2 });
        let all = mine.all();
        assert_eq!((all[1].pinned.as_ref(), all[2].pinned.as_ref()), (Some(&pin), None));
        assert_eq!((all[2].username.as_str(), all.len()), ("guest", 3));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn passwords_of_a_copy_open_only_their_own_doors() {
        let (there, here) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (there, mine) = (Profiles::load(there.path()), Profiles::load(here.path()));
        save(&there, edit("https://box.example", Some("hunter2-secret")));
        save(&there, edit("https://nas.local", None));
        save(&mine, edit("https://box.example", Some("old-secret")));
        let (list, secrets) = (there.carry_out(), there.secrets_out());
        assert!(!serde_json::to_string(&list).unwrap().contains("hunter2"));
        assert!(!format!("{secrets:?}").contains("hunter2"));
        assert_eq!(secrets.len(), 1);
        let of = |i: usize| {
            let c = check((&mine.all()[i]).into()).unwrap();
            mine.secret(&c).unwrap().map(|s| s.text().to_owned())
        };
        mine.carry_in(&list, &[]).unwrap();
        assert_eq!((of(0).as_deref(), of(1)), (Some("old-secret"), None));
        // For another user of the same address it is of no use.
        let mut wrong = secrets.clone();
        wrong[0].username = "guest".into();
        mine.carry_in(&list, &wrong).unwrap();
        assert_eq!(of(0).as_deref(), Some("old-secret"));
        mine.carry_in(&list, &secrets).unwrap();
        assert_eq!((of(0).as_deref(), of(1)), (Some("hunter2-secret"), None));
        assert!(!std::fs::read_to_string(here.path().join(FILE)).unwrap().contains("hunter2"));
    }
}
