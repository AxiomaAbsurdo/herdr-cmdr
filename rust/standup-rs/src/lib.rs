//! JS bindings for `units/standup/`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

use napi_derive::napi;

pub mod js;
pub mod port;
pub mod wire;

#[allow(unused_imports)]
use serde_json::Value;
pub mod utf16;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

#[allow(dead_code)]
fn run<T>(f: impl FnOnce() -> Result<T, String>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result.map_err(napi::Error::from_reason),
        Err(payload) => Err(napi::Error::from_reason(format!(
            "Rust panic: {}",
            panic_message(&*payload)
        ))),
    }
}

/// `windowFor`.
#[napi(js_name = "windowFor")]
pub fn window_for(now: String, cutover: Option<f64>) -> napi::Result<String> {
    run(move || {
        let now = crate::js::from_json(&now)?;
        let out = port::window_for(now, cutover)?;
        crate::js::to_json(&out)
    })
}

/// `standupSlot`.
#[napi(js_name = "standupSlot")]
pub fn standup_slot(
    now: String,
    hours: String,
    weekdays_only: Option<bool>,
) -> napi::Result<String> {
    run(move || {
        let now = crate::js::from_json(&now)?;
        let hours = crate::js::from_json(&hours)?;
        let out = port::standup_slot(now, hours, weekdays_only)?;
        crate::js::to_json(&out)
    })
}

/// `toBullets`.
#[napi(js_name = "toBullets")]
pub fn to_bullets(text: String) -> napi::Result<String> {
    run(move || {
        let text = crate::js::from_json(&text)?;
        let out = port::to_bullets(text)?;
        crate::js::to_json(&out)
    })
}

/// `toText`.
#[napi(js_name = "toText")]
pub fn to_text(bullets: String) -> napi::Result<String> {
    run(move || {
        let bullets = crate::js::from_json(&bullets)?;
        let out = port::to_text(bullets)?;
        crate::js::to_json(&out)
    })
}

/// `remember`.
#[napi(js_name = "remember")]
pub fn remember(state: String) -> napi::Result<String> {
    run(move || {
        let state = crate::js::from_json(&state)?;
        let out = port::remember(state)?;
        crate::js::to_json(&out)
    })
}

/// `applyEdit`.
#[napi(js_name = "applyEdit")]
pub fn apply_edit(state: String, a: String) -> napi::Result<String> {
    run(move || {
        let state = crate::js::from_json(&state)?;
        let a = crate::js::from_json(&a)?;
        let out = port::apply_edit(state, a)?;
        crate::js::to_json(&out)
    })
}

/// `applyAsk`.
#[napi(js_name = "applyAsk")]
pub fn apply_ask(state: String, id: String, out: String) -> napi::Result<String> {
    run(move || {
        let state = crate::js::from_json(&state)?;
        let id = crate::js::from_json(&id)?;
        let out = crate::js::from_json(&out)?;
        let out = port::apply_ask(state, id, out)?;
        crate::js::to_json(&out)
    })
}

// ---- the binary wire ------------------------------------------------------------------------

type WireBuffers = (
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint32Array,
);

thread_local! {
    static WIRE: std::cell::RefCell<Option<WireBuffers>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers the argument, result and argument-length buffers `index.cjs` uses.
#[napi(js_name = "rustAnythingWireInit")]
pub fn rust_anything_wire_init(
    input: napi::bindgen_prelude::Uint8Array,
    output: napi::bindgen_prelude::Uint8Array,
    len: napi::bindgen_prelude::Uint32Array,
) {
    WIRE.with(|w| *w.borrow_mut() = Some((input, output, len)));
}

/// Copies a result that did not fit into the (now larger) result buffer.
#[napi(js_name = "rustAnythingWireFlush")]
pub fn rust_anything_wire_flush() -> f64 {
    let bytes = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let Some((_, output, _)) = w.as_mut() else {
            return -1.0;
        };
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n as f64
    })
}

/// Reads the argument bytes (`wLen[0]` of them), runs `f`, and writes its result; a negative
/// return is the size of a result that did not fit, kept for `rustAnythingWireFlush`.
fn wire_io(
    f: impl FnOnce(&mut wire::Reader, &mut wire::Writer) -> Result<(), String>,
) -> napi::Result<f64> {
    WIRE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some((input, output, len)) = guard.as_mut() else {
            return Err(napi::Error::from_reason(
                "rust-anything: the wire buffers are not registered",
            ));
        };
        let len = (len.first().copied().unwrap_or(0) as usize).min(input.len());
        let mut w = wire::Writer(SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut())));
        w.0.clear();
        let result = run(|| f(&mut wire::Reader::new(&input[..len]), &mut w));
        let keep = |w: wire::Writer| SCRATCH.with(|s| *s.borrow_mut() = w.0);
        match result {
            // A result of another shape than the TS type: JS runs the call through JSON.
            Err(e) if e.reason.starts_with(wire::MISMATCH) => {
                keep(w);
                return Ok(f64::NAN);
            }
            Err(e) => {
                keep(w);
                let mut m = wire::Writer::default();
                m.string16(&e.reason);
                // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
                let out = unsafe { output.as_mut() };
                if m.0.len() > out.len() {
                    return Err(e);
                }
                out[..m.0.len()].copy_from_slice(&m.0);
                return Ok(f64::INFINITY);
            }
            Ok(()) => {}
        }
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = w.0.len();
        if n > out.len() {
            PENDING.with(|p| *p.borrow_mut() = w.0);
            return Ok(-(n as f64));
        }
        out[..n].copy_from_slice(&w.0);
        keep(w);
        Ok(n as f64)
    })
}

static S_WINDOW_FOR_0: wire::Schema = wire::Schema::Dyn;
static S_WINDOW_FOR_OUT: wire::Schema = wire::Schema::Dyn;

/// `windowFor` over the binary wire.
#[napi(js_name = "windowForWire")]
pub fn window_for_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let now: Value = wire::read_value(r, &S_WINDOW_FOR_0)?;
        let cutover: Option<f64> = r.opt_js(|r| r.f64())?;
        let out = &port::window_for(now, cutover)?;
        wire::write_value(w, out, &S_WINDOW_FOR_OUT)?;
        Ok(())
    })
}

static S_STANDUP_SLOT_0: wire::Schema = wire::Schema::Dyn;
static S_STANDUP_SLOT_1: wire::Schema = wire::Schema::Dyn;
static S_STANDUP_SLOT_OUT: wire::Schema = wire::Schema::Dyn;

/// `standupSlot` over the binary wire.
#[napi(js_name = "standupSlotWire")]
pub fn standup_slot_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let now: Value = wire::read_value(r, &S_STANDUP_SLOT_0)?;
        let hours: Value = wire::read_value(r, &S_STANDUP_SLOT_1)?;
        let weekdays_only: Option<bool> = r.opt_js(|r| r.bool())?;
        let out = &port::standup_slot(now, hours, weekdays_only)?;
        wire::write_value(w, out, &S_STANDUP_SLOT_OUT)?;
        Ok(())
    })
}

static S_TO_BULLETS_0: wire::Schema = wire::Schema::Dyn;
static S_TO_BULLETS_OUT: wire::Schema = wire::Schema::Dyn;

/// `toBullets` over the binary wire.
#[napi(js_name = "toBulletsWire")]
pub fn to_bullets_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let text: Value = wire::read_value(r, &S_TO_BULLETS_0)?;
        let out = &port::to_bullets(text)?;
        wire::write_value(w, out, &S_TO_BULLETS_OUT)?;
        Ok(())
    })
}

static S_TO_TEXT_0: wire::Schema = wire::Schema::Dyn;
static S_TO_TEXT_OUT: wire::Schema = wire::Schema::Dyn;

/// `toText` over the binary wire.
#[napi(js_name = "toTextWire")]
pub fn to_text_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let bullets: Value = wire::read_value(r, &S_TO_TEXT_0)?;
        let out = &port::to_text(bullets)?;
        wire::write_value(w, out, &S_TO_TEXT_OUT)?;
        Ok(())
    })
}

static S_REMEMBER_0: wire::Schema = wire::Schema::Dyn;
static S_REMEMBER_OUT: wire::Schema = wire::Schema::Dyn;

/// `remember` over the binary wire.
#[napi(js_name = "rememberWire")]
pub fn remember_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let state: Value = wire::read_value(r, &S_REMEMBER_0)?;
        let out = &port::remember(state)?;
        wire::write_value(w, out, &S_REMEMBER_OUT)?;
        Ok(())
    })
}

static S_APPLY_EDIT_0: wire::Schema = wire::Schema::Dyn;
static S_APPLY_EDIT_1: wire::Schema = wire::Schema::Dyn;
static S_APPLY_EDIT_OUT: wire::Schema = wire::Schema::Dyn;

/// `applyEdit` over the binary wire.
#[napi(js_name = "applyEditWire")]
pub fn apply_edit_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let state: Value = wire::read_value(r, &S_APPLY_EDIT_0)?;
        let a: Value = wire::read_value(r, &S_APPLY_EDIT_1)?;
        let out = &port::apply_edit(state, a)?;
        wire::write_value(w, out, &S_APPLY_EDIT_OUT)?;
        Ok(())
    })
}

static S_APPLY_ASK_0: wire::Schema = wire::Schema::Dyn;
static S_APPLY_ASK_1: wire::Schema = wire::Schema::Dyn;
static S_APPLY_ASK_2: wire::Schema = wire::Schema::Dyn;
static S_APPLY_ASK_OUT: wire::Schema = wire::Schema::Dyn;

/// `applyAsk` over the binary wire.
#[napi(js_name = "applyAskWire")]
pub fn apply_ask_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let state: Value = wire::read_value(r, &S_APPLY_ASK_0)?;
        let id: Value = wire::read_value(r, &S_APPLY_ASK_1)?;
        let out: Value = wire::read_value(r, &S_APPLY_ASK_2)?;
        let out = &port::apply_ask(state, id, out)?;
        wire::write_value(w, out, &S_APPLY_ASK_OUT)?;
        Ok(())
    })
}
