//! Finder sends this delegate message when an already-running bundle is
//! launched again. Winit owns the application delegate, so add the optional
//! AppKit method to that delegate's class instead of replacing it.
use crate::tray::{Command, Proxy};
use objc2::{
    ffi,
    runtime::{AnyObject, Bool, Sel},
    sel,
};
use objc2_app_kit::NSApplication;
use objc2_foundation::MainThreadMarker;
use std::{ffi::CStr, sync::OnceLock};

static PROXY: OnceLock<Proxy> = OnceLock::new();

// Objective-C BOOL is a signed char on Intel Macs and a bool on Apple silicon.
#[cfg(target_arch = "x86_64")]
const REOPEN_TYPES: &CStr = c"c@:@c";
#[cfg(not(target_arch = "x86_64"))]
const REOPEN_TYPES: &CStr = c"B@:@B";

/// Forward an AppKit reopen request through winit's normal user-event queue.
///
/// This must be called after `EventLoop::build`, when winit has installed its
/// `WinitApplicationDelegate`, and before `run_app` starts receiving events.
pub fn install(proxy: Proxy) {
    if PROXY.set(proxy).is_err() {
        return;
    }

    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("Could not install the macOS reopen handler off the main thread");
        return;
    };
    let application = NSApplication::sharedApplication(mtm);
    // SAFETY: AppKit owns the delegate for the lifetime of the event loop.
    let Some(delegate) = (unsafe { application.delegate() }) else {
        eprintln!("Could not install the macOS reopen handler without an app delegate");
        return;
    };
    // SAFETY: The delegate is a live Objective-C object retained above.
    let class = unsafe { ffi::object_getClass(std::ptr::from_ref(&*delegate).cast()).cast_mut() };
    // `class_addMethod` stores a dynamically typed Objective-C implementation.
    // The selector's encoding above documents and matches this exact callback.
    let imp =
        unsafe { std::mem::transmute::<ReopenHandler, unsafe extern "C" fn()>(handle_reopen) };
    let added = unsafe {
        ffi::class_addMethod(
            class,
            sel!(applicationShouldHandleReopen:hasVisibleWindows:).as_ptr(),
            Some(imp),
            REOPEN_TYPES.as_ptr(),
        )
    };
    if !Bool::from_raw(added).as_bool() {
        eprintln!("Could not install the macOS reopen handler");
    }
}

// AppKit invokes this only for a reopen request. Returning false suppresses
// its default window-restoration behavior because the new pet is the response.
type ReopenHandler =
    unsafe extern "C" fn(_: *mut AnyObject, _: Sel, _: *mut AnyObject, _: Bool) -> Bool;

unsafe extern "C" fn handle_reopen(_: *mut AnyObject, _: Sel, _: *mut AnyObject, _: Bool) -> Bool {
    if let Some(proxy) = PROXY.get() {
        let _ = proxy.send_event(Command::Add);
    }
    Bool::NO
}
