//! What the window asks of the page around it in a browser (`web/page.js`).

use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::{Arc, OnceLock}};

use bolttorrent_api::remote::{Line, Remote};
use futures::{channel::oneshot, future::BoxFuture};
use js_sys::{Array, Promise, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::api::Call;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = bolt)]
    fn send(path: &str, body: Uint8Array) -> Promise;
    #[wasm_bindgen(js_namespace = bolt)]
    fn watched() -> Promise;
    #[wasm_bindgen(js_namespace = bolt, js_name = pickFiles)]
    fn pick_files(multiple: bool, accept: &str) -> Promise;
    #[wasm_bindgen(js_namespace = bolt, js_name = pickOnServer)]
    fn pick_on_server(folder: bool, name: Option<String>) -> Promise;
    #[wasm_bindgen(js_namespace = bolt, js_name = handOver)]
    fn js_hand_over(name: &str, bytes: Uint8Array);
    #[wasm_bindgen(js_namespace = bolt)]
    fn pasted() -> Promise;
    #[wasm_bindgen(js_namespace = bolt)]
    fn clipboard() -> Promise;
    #[wasm_bindgen(js_namespace = bolt)]
    fn dropped() -> Promise;
    #[wasm_bindgen(js_namespace = bolt)]
    pub fn ready();
    #[wasm_bindgen(js_namespace = bolt)]
    pub fn failed(text: &str);
    type Bolt;
    #[wasm_bindgen(js_name = bolt, thread_local_v2)]
    static BOLT: Bolt;
    #[wasm_bindgen(method, setter)]
    fn set_lang(this: &Bolt, lang: &str);
}

/// The server's end; not there in the demo.
pub static REMOTE: OnceLock<Arc<Remote>> = OnceLock::new();

thread_local! {
    /// The files the user chose, by the path they got on the server.
    static CHOSEN: RefCell<HashMap<PathBuf, Vec<u8>>> = RefCell::default();
}
/// A file longer than this is not kept here: only small text files are read by the window.
const KEPT: usize = 8 << 20;

/// The language of the page's own box.
pub fn speak(lang: &str) {
    BOLT.with(|b| b.set_lang(lang));
}

/// The end of a promise, for a future that may be asked from anywhere.
fn end_of<T: Send + 'static>(
    promise: Promise,
    read: impl FnOnce(JsValue) -> T + 'static,
) -> oneshot::Receiver<anyhow::Result<T>> {
    let (tx, rx) = oneshot::channel();
    spawn_local(async move {
        let end = JsFuture::from(promise).await;
        let _ = tx.send(end.map(read).map_err(|e| anyhow::Error::msg(words(&e))));
    });
    rx
}

fn words(e: &JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| e.as_string())
        .unwrap_or_else(|| format!("{e:?}"))
}

/// The server, through the page's `fetch`.
pub struct Wire;

impl Line for Wire {
    fn send(&self, path: &str, body: Vec<u8>) -> Call<Vec<u8>> {
        let end = end_of(send(path, Uint8Array::from(&body[..])), |v| Uint8Array::new(&v).to_vec());
        Box::pin(async move { end.await? })
    }

    fn watched(&self) -> BoxFuture<'static, ()> {
        let end = end_of(watched(), drop);
        Box::pin(async move {
            let _ = end.await;
        })
    }

    fn sleep(&self, millis: u32) -> BoxFuture<'static, ()> {
        Box::pin(futures_timer::Delay::new(std::time::Duration::from_millis(millis.into())))
    }

    fn hand_over(&self, name: &str, bytes: Vec<u8>) {
        hand_over(name, &bytes);
    }
}

pub fn hand_over(name: &str, bytes: &[u8]) {
    js_hand_over(name, Uint8Array::from(bytes));
}

/// A folder or a file on the server.
pub async fn on_server(folder: bool, name: Option<String>) -> anyhow::Result<Option<PathBuf>> {
    let end = end_of(pick_on_server(folder, name), |v| v.as_string().map(PathBuf::from));
    end.await?
}

/// Files of the user's own computer: sent to the server, whose paths come back. `accept` is what
/// the browser's picker shows, as in HTML; empty for all files.
pub async fn from_user(multiple: bool, accept: &str) -> anyhow::Result<Option<Vec<PathBuf>>> {
    let files = JsFuture::from(pick_files(multiple, accept))
        .await
        .map_err(|e| anyhow::Error::msg(words(&e)))?;
    let paths = upload(&Array::from(&files), 0).await?;
    Ok((!paths.is_empty()).then_some(paths))
}

/// `list`: a name and its bytes by turns, from `at` on.
async fn upload(list: &Array, at: u32) -> anyhow::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for i in (at..list.length()).step_by(2) {
        let name = list.get(i).as_string().unwrap_or_default();
        let bytes = Uint8Array::new(&list.get(i + 1)).to_vec();
        let path = match REMOTE.get() {
            Some(remote) => PathBuf::from(remote.upload(&name, bytes.clone()).await?),
            None => PathBuf::from(name),
        };
        if bytes.len() <= KEPT {
            CHOSEN.with_borrow_mut(|c| c.insert(path.clone(), bytes));
        }
        paths.push(path);
    }
    Ok(paths)
}

/// The text of a file the user chose.
pub fn chosen_text(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind};
    let bytes = CHOSEN
        .with_borrow_mut(|c| c.remove(path))
        .ok_or_else(|| Error::from(ErrorKind::NotFound))?;
    String::from_utf8(bytes).map_err(|e| Error::new(ErrorKind::InvalidData, e))
}

/// The next text pasted into the page, by keys or from the browser's menu.
pub async fn pasted_text() -> Option<String> {
    JsFuture::from(pasted()).await.ok()?.as_string()
}

/// What is on the clipboard, when the browser lets the page look.
pub async fn clipboard_text() -> Option<String> {
    JsFuture::from(clipboard()).await.ok()?.as_string()
}

/// The next things let go over the page: links as they are, files by their paths on the server.
pub async fn next_drop() -> anyhow::Result<Vec<String>> {
    let list = JsFuture::from(dropped())
        .await
        .map_err(|e| anyhow::Error::msg(words(&e)))?;
    let list = Array::from(&list);
    let mut items: Vec<String> = list
        .get(0)
        .as_string()
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let paths = upload(&list, 1).await?;
    items.extend(paths.iter().map(|p| p.display().to_string()));
    Ok(items)
}
