//! Handlebar switching is a round trip to the Player. The HUD is recreated
//! on return, just as it is when the rider uses Mini.

use std::cell::Cell;

use block2::RcBlock;
use objc2::{available, rc::Retained, runtime::ProtocolObject, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSBackingStoreType, NSColor, NSPanel, NSRunningApplication, NSStatusWindowLevel, NSWindow,
    NSWindowCollectionBehavior as Behavior, NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification,
};
use objc2_foundation::{NSObjectProtocol, NSOperationQueue};
use tauri::{webview::PlatformWebview, AppHandle, Emitter, Manager, Runtime, State};

use super::{show_hud, window_error, HUD_WINDOW_LABEL, MAIN_WINDOW_LABEL, R};
use crate::app_state::AppState;

struct HudReturn {
    session_id: String,
    position: (f64, f64),
    // Retain the running instance. Never launch an app or reuse a process ID.
    application: Option<Retained<NSRunningApplication>>,
}

// A nonactivating panel can follow another app into a full-screen Space.
// Keep the Tauri HUD as its child so dragging, resizing, and cadence nudges
// still operate on the original window.
struct Overlay {
    panel: Retained<NSPanel>,
    space_observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

// AppKit owns both ends of a switch on the main thread. Only the return
// destination lives past the destruction of the HUD.
thread_local! {
    static OVERLAY: Cell<Option<Overlay>> = const { Cell::new(None) };
    static RETURN_TO: Cell<Option<HudReturn>> = const { Cell::new(None) };
}

pub(super) fn close_overlay() {
    if let Some(overlay) = OVERLAY.take() {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: this token came from the workspace notification center.
        unsafe { center.removeObserver(overlay.space_observer.as_ref()) };
        overlay.panel.orderOut(None);
    }
}

pub(super) fn show_overlay(webview: PlatformWebview, focus: bool) {
    // SAFETY: with_webview runs on the main thread and lends the NSWindow
    // containing this webview for the duration of the callback.
    let window = unsafe { webview.ns_window().cast::<NSWindow>().as_ref() }
        .expect("the HUD webview is attached to its window");
    let mut behavior =
        Behavior::FullScreenAuxiliary | Behavior::CanJoinAllSpaces | Behavior::Stationary;
    if available!(macos = 13.0) {
        behavior.insert(Behavior::CanJoinAllApplications);
    }
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(window.mtm()),
        window.frame(),
        NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setHidesOnDeactivate(false);
    panel.setFloatingPanel(true);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setOpaque(false);
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(behavior);
    window.setCollectionBehavior(Behavior::Transient);
    panel.orderFrontRegardless();
    // SAFETY: the new panel and HUD are separate top-level windows.
    unsafe { panel.addChildWindow_ordered(window, NSWindowOrderingMode::Above) };
    // AppKit moves the panel between Spaces but can leave its child behind.
    let parent = panel.clone();
    let follow = RcBlock::new(move |_| {
        let Some(hud) = parent
            .childWindows()
            .and_then(|children| children.firstObject())
        else {
            return;
        };
        if hud.isVisible() && !hud.isOnActiveSpace() {
            parent.removeChildWindow(&hud);
            // SAFETY: reattach the same child after removing its parent.
            unsafe { parent.addChildWindow_ordered(&hud, NSWindowOrderingMode::Above) };
        }
    });
    // SAFETY: use the AppKit notification and dispatch on the main queue.
    let space_observer = unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceActiveSpaceDidChangeNotification),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &follow,
            )
    };
    OVERLAY.set(Some(Overlay {
        panel,
        space_observer,
    }));
    // Keep M and Escape working when TrainerPro already has the keyboard.
    if focus || NSApplication::sharedApplication(window.mtm()).isActive() {
        window.makeKeyAndOrderFront(None);
    } else {
        window.orderFrontRegardless();
    }
}

#[tauri::command]
pub async fn switch_player_view<Rt: Runtime>(
    app: AppHandle<Rt>,
    state: State<'_, AppState>,
    workout_session_id: String,
) -> R<()> {
    let Some(player) = state
        .player
        .lock()
        .await
        .as_ref()
        .map(|h| h.state_rx.clone())
    else {
        return Ok(());
    };
    let handle = app.clone();
    app.run_on_main_thread(move || {
        // Check at dispatch time so a late press can't replace the summary.
        {
            let state = player.borrow();
            if state.workout_session_id != workout_session_id
                || !matches!(state.phase.as_str(), "riding" | "paused")
            {
                return;
            }
        }
        if let Err(error) = switch(&handle, workout_session_id) {
            let _ = handle.emit(
                "toast",
                serde_json::json!({ "level": "error", "message": error.message }),
            );
        }
    })
    .map_err(window_error)
}

fn switch<Rt: Runtime>(app: &AppHandle<Rt>, session_id: String) -> R<()> {
    let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return Ok(());
    };
    let main_visible = main.is_visible().map_err(window_error)?;
    if let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) {
        // Ignore a hidden HUD and the overlap while a window is closing.
        if main_visible || !hud.is_visible().map_err(window_error)? {
            return Ok(());
        }
        let position = hud
            .outer_position()
            .map_err(window_error)?
            .to_logical::<f64>(hud.scale_factor().map_err(window_error)?);
        // Avoid targeting a transient system panel or our own HUD.
        let application = NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .filter(|app| {
                app.activationPolicy() == NSApplicationActivationPolicy::Regular
                    && *app != NSRunningApplication::currentApplication()
            });
        // The existing HUD destruction handler restores and focuses the Player.
        hud.close().map_err(window_error)?;
        RETURN_TO.set(Some(HudReturn {
            session_id,
            position: (position.x, position.y),
            application,
        }));
    } else if main_visible {
        let target = RETURN_TO.take().filter(|t| t.session_id == session_id);
        show_hud(app.clone(), target.as_ref().map(|t| t.position), false)?;
        if let Some(other) = target
            .and_then(|t| t.application)
            .filter(|a| !a.isTerminated())
        {
            if available!(macos = 14.0) {
                let mtm = MainThreadMarker::new().expect("switch runs on the main thread");
                NSApplication::sharedApplication(mtm).yieldActivationToApplication(&other);
            }
            // If macOS declines, hiding the Player already revealed the window below it.
            other.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
    Ok(())
}
