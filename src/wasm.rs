//! The engine as a WebAssembly module, used through wasm/cocsim.js. Text comes in as a buffer from `alloc`, which the
//! call takes over; answers and errors wait in `REPLY`. See docs/wasm.md.
use crate::api::{Options, Tables, panic_text};
use crate::session::{Action, FIELDS, Session};
use serde_json::{Value, json};
use std::cell::RefCell;

thread_local! {
    static REPLY: RefCell<String> = const { RefCell::new(String::new()) };
}

fn reply(text: String) {
    REPLY.set(text);
}

/// Leaves the answer or the error as the reply, and returns whether it is an answer.
fn answer(out: Result<String, String>) -> bool {
    let ok = out.is_ok();
    reply(out.unwrap_or_else(|why| why));
    ok
}

/// A new handle, or null with the error as the reply.
fn handle<T>(out: Result<T, String>) -> Option<Box<T>> {
    out.map(Box::new).map_err(reply).ok()
}

/// # Safety
/// `at` is from `alloc(len)`, filled and not yet given to a call.
unsafe fn text(at: *mut u8, len: usize) -> Result<String, String> {
    let bytes = unsafe { Vec::from_raw_parts(at, len, len) };
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// # Safety
/// As `text`.
unsafe fn parse(at: *mut u8, len: usize) -> Result<Value, String> {
    serde_json::from_str(&unsafe { text(at, len) }?).map_err(|e| e.to_string())
}

/// A panic ends the instance here, so its message has to be kept before that.
#[unsafe(no_mangle)]
extern "C" fn setup() {
    std::panic::set_hook(Box::new(|p| reply(panic_text(p.payload()))));
}

#[unsafe(no_mangle)]
extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0; len].into_boxed_slice()).as_mut_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn reply_clear() {
    reply(String::new());
}

#[unsafe(no_mangle)]
extern "C" fn reply_at() -> *const u8 {
    REPLY.with_borrow(|r| r.as_ptr())
}

#[unsafe(no_mangle)]
extern "C" fn reply_len() -> usize {
    REPLY.with_borrow(|r| r.len())
}

#[unsafe(no_mangle)]
extern "C" fn fields() {
    reply(json!(FIELDS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>()).to_string());
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tables_new(at: *mut u8, len: usize) -> Option<Box<Tables>> {
    handle(unsafe { parse(at, len) }.map(|t| Tables::new(&t)))
}

/// `end`: negative for none.
#[unsafe(no_mangle)]
unsafe extern "C" fn tables_run(tables: &Tables, at: *mut u8, len: usize, end: i32, trace: bool, digest: bool) -> bool {
    let options = Options { end: u32::try_from(end).ok(), trace, digest };
    answer(unsafe { parse(at, len) }.and_then(|input| tables.run(&input, options)).map(|v| v.to_string()))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn session_new(tables: &Tables, at: *mut u8, len: usize, digest: bool) -> Option<Box<Session>> {
    handle(unsafe { parse(at, len) }.and_then(|input| Session::new(tables, &input, digest)))
}

/// The reply is empty, or why the game refuses the action.
#[unsafe(no_mangle)]
unsafe extern "C" fn session_act(s: &mut Session, at: *mut u8, len: usize, data: u32, x: i32, y: i32, castle: bool) -> bool {
    let action = unsafe { text(at, len) }.and_then(|kind| Action::named(&kind, data, x, y, castle));
    answer(action.map(|a| s.act(a).err().unwrap_or_default().to_string()))
}

/// The sub-steps played, or -1.
#[unsafe(no_mangle)]
extern "C" fn session_step(s: &mut Session, n: u32) -> i32 {
    s.step(n).map_err(reply).map_or(-1, |n| n as i32)
}

#[unsafe(no_mangle)]
extern "C" fn session_observe(s: &Session, reveal_all: bool) {
    reply(s.observe(reveal_all).to_string());
}

#[unsafe(no_mangle)]
extern "C" fn session_shots(s: &Session) {
    reply(s.shots().to_string());
}

#[unsafe(no_mangle)]
extern "C" fn session_summary(s: &Session) {
    reply(s.summary().to_string());
}

#[unsafe(no_mangle)]
extern "C" fn session_fork(s: &Session) -> Box<Session> {
    Box::new(s.clone())
}

#[unsafe(no_mangle)]
extern "C" fn session_free(s: Box<Session>) {
    drop(s);
}
