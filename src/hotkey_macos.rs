//! Carbon registers global keyboard shortcuts on AppKit's main thread.
//! A registration owns both the callback target and its hotkey references.

use super::*;
use core::ffi::c_void;

// --- Carbon FFI -----------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct EventTypeSpec {
    class_: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
        num_types: u32,
        types: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn RemoveEventHandler(handler_ref: *mut c_void) -> i32;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyID,
        target: *mut c_void,
        options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey_ref: *mut c_void) -> i32;
    fn ReceiveNextEvent(
        num_types: u32,
        list: *const EventTypeSpec,
        timeout: f64,
        pull: u8, // Boolean
        out_event: *mut *mut c_void,
    ) -> i32;
    fn SendEventToEventTarget(event: *mut c_void, target: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        type_: u32,
        out_type: *mut u32,
        size: u32,
        out_size: *mut u32,
        out_data: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    // EventRef is a CFType; `ReleaseEvent` may be a macro, CFRelease is not.
    fn CFRelease(cf: *const c_void);
}

// --- Carbon constants (FourCCs are stable ABI values) --------------------

/// 'rsth' — tags our EventHotKeyIDs (and every event we register).
const SIGNATURE: u32 = 0x7273_7468;
/// 'keyb' (kEventClassKeyboard).
const KEY_CLASS: u32 = 0x6b65_7962;
/// kEventHotKeyPressed within the keyboard class.
const HOT_PRESSED: u32 = 5;
/// '----' (kEventParamDirectObject).
const PARAM_DIRECT: u32 = 0x2d2d_2d2d;
/// 'hkid' (typeEventHotKeyID).
const TYPE_HKID: u32 = 0x686b_6964;
/// eventNotHandledErr — tell the dispatcher another handler may try.
const NOT_HANDLED: i32 = -9874;

pub(super) struct Registration {
    // Carbon holds a pointer to this sender, even if Hotkeys moves.
    _sender: Box<Sender<HotEvent>>,
    handler: *mut c_void,
    refs: Vec<*mut c_void>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            for &key in &self.refs {
                UnregisterEventHotKey(key);
            }
            RemoveEventHandler(self.handler);
        }
    }
}

impl Hotkeys {
    /// Called once AppKit has launched, before the first blocking event wait.
    pub fn install(&mut self) {
        unsafe {
            let target = GetApplicationEventTarget();
            if target.is_null() {
                eprintln!("warning: no application event target; global hotkeys disabled");
                return;
            }
            let mut sender = Box::new(self.tx.clone());
            let mut handler = core::ptr::null_mut();
            let kind = EventTypeSpec { class_: KEY_CLASS, kind: HOT_PRESSED };
            let status = InstallEventHandler(
                target, hotkey_handler, 1, &kind, (&raw mut *sender).cast(), &mut handler,
            );
            if status != 0 {
                eprintln!("warning: could not install hotkey handler: OSStatus {status}");
                return;
            }
            let mut refs = Vec::new();
            for (slot, spec) in self.specs.iter().enumerate() {
                if spec.is_empty() {
                    continue;
                }
                let Some((mods, vk)) = parse_hotkey(spec) else {
                    eprintln!("warning: invalid hotkey {spec:?}");
                    continue;
                };
                // Invert the same physical-key map used for editor input.
                let Some(code) = (0..128).find(|&k| crate::wind::vk_of_kvk(k) == vk) else {
                    eprintln!("warning: hotkey {spec:?} has no macOS equivalent");
                    continue;
                };
                let id = EventHotKeyID { signature: SIGNATURE, id: slot as u32 + 1 };
                let mut key = core::ptr::null_mut();
                let status = RegisterEventHotKey(u32::from(code), carbon_mods(mods), id, target, 0, &mut key);
                if status == 0 {
                    refs.push(key);
                } else {
                    eprintln!("warning: could not register hotkey {spec:?}: OSStatus {status}");
                }
            }
            self.registration = Some(Registration { _sender: sender, handler, refs });
        }
    }
}

/// Drain Carbon's queue without blocking; wind's pump calls this every pass
/// *before* the Cocoa drain so hotkey events are never swallowed there.
pub(crate) fn pump() {
    unsafe {
        let filter = EventTypeSpec {
            class_: KEY_CLASS,
            kind: HOT_PRESSED,
        };
        let mut ev: *mut c_void = core::ptr::null_mut();
        // 0.0 = kEventDurationNoWait: wind's loop owns the blocking wait.
        // The filter keeps NSEvents queued for `nextEventMatchingMask`.
        while ReceiveNextEvent(1, &filter, 0.0, 1, &mut ev) == 0 {
            if ev.is_null() {
                break;
            }
            SendEventToEventTarget(ev, GetEventDispatcherTarget());
            CFRelease(ev); // ReceiveNextEvent returns +1
            ev = core::ptr::null_mut();
        }
    }
}

// --- dispatch -------------------------------------------------------------

/// Carbon handler installed on the application event target: read which of
/// our hotkeys fired (`hkid` parameter) and forward the mapped event.
unsafe extern "C" fn hotkey_handler(
    _next: *mut c_void,
    event: *mut c_void,
    user_data: *mut c_void,
) -> i32 {
    unsafe {
        let tx = &*user_data.cast::<Sender<HotEvent>>();
        let mut id = EventHotKeyID::default();
        let status = GetEventParameter(
            event,
            PARAM_DIRECT,
            TYPE_HKID,
            core::ptr::null_mut(), // outActualType: not interested
            core::mem::size_of::<EventHotKeyID>() as u32,
            core::ptr::null_mut(), // outActualSize: buffer size is exact
            (&raw mut id).cast::<c_void>(),
        );
        if status != 0 || id.signature != SIGNATURE || !(1..=SLOTS as u32).contains(&id.id) {
            return NOT_HANDLED;
        }
        let _ = tx.send(HotEvent::Pressed(id.id as usize - 1));
        0
    }
}

// --- key mapping ----------------------------------------------------------

/// Win32 modifier flags from `parse_hotkey` (MOD_WIN=8, MOD_SHIFT=4,
/// MOD_ALT=1, MOD_CONTROL=2) → Carbon `EventHotKeyModifiers`
/// (cmdKey=256, shiftKey=512, optionKey=2048, controlKey=4096).
fn carbon_mods(mods: u32) -> u32 {
    let mut out = 0;
    if mods & 0x0008 != 0 {
        out |= 1 << 8; // Meta/Cmd — the mac "Win" key
    }
    if mods & 0x0004 != 0 {
        out |= 1 << 9; // Shift
    }
    if mods & 0x0001 != 0 {
        out |= 1 << 11; // Alt → Option
    }
    if mods & 0x0002 != 0 {
        out |= 1 << 12; // Control
    }
    out
}
