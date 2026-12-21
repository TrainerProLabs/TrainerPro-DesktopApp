//! The mini HUD: a small transparent always-on-top window that shows the
//! ride's five live fields while another app has the screen. It loads the
//! same frontend bundle with `?view=hud`, so it consumes the same Tauri
//! events as the Player and sends the same player commands.
//!
//! The HUD is a mode of the app, not a second app: opening it hides the
//! main window, closing it brings the main window back, and the two windows
//! close together.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use tauri::RunEvent;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

use crate::app_error::AppError;

#[cfg(target_os = "macos")]
pub(crate) mod macos;

type R<T> = Result<T, AppError>;

/// Window label of the HUD; the capability file grants it the same
/// permissions as the main window.
pub const HUD_WINDOW_LABEL: &str = "hud";
const MAIN_WINDOW_LABEL: &str = "main";
/// Frontend route the HUD window loads; `main.tsx` switches on it.
const HUD_ROUTE: &str = "index.html?view=hud";
/// Logical size of the HUD: 400 wide, the cells over the target strip.
const HUD_WIDTH_PX: f64 = 400.0;
/// The cells, sized to their content (`.hud-cell` in `styles.css`).
const HUD_CELLS_HEIGHT_PX: f64 = 76.0;
/// The target line under the cells (`.hud-strip` in `styles.css`).
const HUD_TARGET_STRIP_HEIGHT_PX: f64 = 24.0;
/// The HUD without a caption: the cells plus the target strip.
const HUD_HEIGHT_PX: f64 = HUD_CELLS_HEIGHT_PX + HUD_TARGET_STRIP_HEIGHT_PX;
/// Extra height below the strip while the control bar shows: the gap and
/// the pill (`.hud-bar` in `styles.css`).
const HUD_CONTROL_BAR_HEIGHT_PX: f64 = 38.0;
/// Extra height below the strip while a workout text cue is captioned: the
/// gap and the two-line caption box (`.hud-caption` in `styles.css`).
const HUD_CAPTION_HEIGHT_PX: f64 = 54.0;
/// Gap from the screen's top-right corner on first open.
const HUD_SCREEN_MARGIN_PX: f64 = 24.0;
/// The nag shake: how far the HUD swings sideways at first, dying away over
/// its duration. Smaller than the screen margin, so a parked HUD stays on
/// screen.
const HUD_SHAKE_SWING_PX: f64 = 10.0;
const HUD_SHAKE_DURATION: Duration = Duration::from_millis(480);
const HUD_SHAKE_SWINGS: f64 = 4.0;
const HUD_SHAKE_FRAME: Duration = Duration::from_millis(16);

/// One shake at a time: a second would take a mid-swing position for the
/// place to return to.
static HUD_SHAKING: AtomicBool = AtomicBool::new(false);

fn window_error(e: tauri::Error) -> AppError {
    AppError::new("window", e.to_string())
}

/// Show the HUD, creating it on first use, and hide the main window. The
/// HUD takes over controller pause/resume while the main window is hidden.
#[tauri::command]
pub async fn open_mini_hud<Rt: Runtime>(app: AppHandle<Rt>) -> R<()> {
    show_hud(app, None, true)
}

fn show_hud<Rt: Runtime>(app: AppHandle<Rt>, parked: Option<(f64, f64)>, focus: bool) -> R<()> {
    match app.get_webview_window(HUD_WINDOW_LABEL) {
        Some(hud) => {
            hud.show().map_err(window_error)?;
            hud.set_focus().map_err(window_error)?;
        }
        None => {
            // Assign the HUD to full-screen Spaces before AppKit orders it in.
            let mut builder = WebviewWindowBuilder::new(
                &app,
                HUD_WINDOW_LABEL,
                WebviewUrl::App(HUD_ROUTE.into()),
            )
            .title("TrainerPro HUD")
            .inner_size(HUD_WIDTH_PX, HUD_HEIGHT_PX)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .visible(!cfg!(target_os = "macos"))
            .focused(focus)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true);
            if let Some((x, y)) = parked.or_else(|| top_right_position(&app)) {
                builder = builder.position(x, y);
            }
            let hud = builder.build().map_err(window_error)?;
            #[cfg(target_os = "macos")]
            hud.with_webview(move |webview| macos::show_overlay(webview, focus))
                .map_err(window_error)?;
            // Closed by any other route (Cmd+W, the OS): the main window
            // must come back or the app would seem to have vanished.
            let handle = app.clone();
            hud.on_window_event(move |event| {
                if let WindowEvent::Destroyed = event {
                    #[cfg(target_os = "macos")]
                    macos::close_overlay();
                    show_main_window(&handle);
                }
            });
        }
    }
    if let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        main.hide().map_err(window_error)?;
    }
    Ok(())
}

/// Close the HUD and bring the main window back.
#[tauri::command]
pub async fn close_mini_hud<Rt: Runtime>(app: AppHandle<Rt>) -> R<()> {
    if let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) {
        hud.close().map_err(window_error)?;
    }
    show_main_window(&app);
    Ok(())
}

/// Hide the HUD without bringing the main window back: the rider wants
/// TrainerPro out of the way entirely. The Dock icon restores the app.
#[tauri::command]
pub async fn hide_mini_hud<Rt: Runtime>(app: AppHandle<Rt>) -> R<()> {
    if let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) {
        hud.hide().map_err(window_error)?;
    }
    Ok(())
}

/// Size the window for what shows below the strip: the control bar on hover
/// or while pinned, then a workout text cue's caption. The window only ever
/// paints the strip and those, so it grows downward and the strip stays
/// where the rider parked it.
#[tauri::command]
pub async fn set_mini_hud_layout<Rt: Runtime>(
    app: AppHandle<Rt>,
    control_bar_visible: bool,
    caption_visible: bool,
) -> R<()> {
    if let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) {
        let mut height_px = HUD_HEIGHT_PX;
        if control_bar_visible {
            height_px += HUD_CONTROL_BAR_HEIGHT_PX;
        }
        if caption_visible {
            height_px += HUD_CAPTION_HEIGHT_PX;
        }
        hud.set_size(LogicalSize::new(HUD_WIDTH_PX, height_px))
            .map_err(window_error)?;
    }
    Ok(())
}

/// Shake the HUD window to nag the rider, leaving it exactly where it was and
/// focus where it is. The window is moved because it is the size of its
/// strip: content moved inside it would be clipped.
#[tauri::command]
pub async fn shake_mini_hud<Rt: Runtime>(app: AppHandle<Rt>) -> R<()> {
    let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) else {
        return Ok(());
    };
    if HUD_SHAKING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let shaken = async {
        shake(
            hud.scale_factor().map_err(window_error)?,
            || hud.outer_position().map_err(window_error),
            |position| hud.set_position(position).map_err(window_error),
        )
        .await
    }
    .await;
    HUD_SHAKING.store(false, Ordering::Release);
    shaken
}

/// Swing a window about its position and put it back. A window found anywhere
/// other than where the shake put it is being dragged: the rider's move wins
/// and the shake stops there.
async fn shake(
    scale_factor: f64,
    position: impl Fn() -> R<PhysicalPosition<i32>>,
    set_position: impl Fn(PhysicalPosition<i32>) -> R<()>,
) -> R<()> {
    // macOS keeps windows on whole logical pixels, so on a scaled display a
    // position can read back a little off from what was set.
    let same_place = |a: PhysicalPosition<i32>, b: PhysicalPosition<i32>| {
        f64::from(a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))) <= scale_factor
    };
    let parked = position()?;
    let started_at = Instant::now();
    // macOS applies a move after the call returns, so a busy main thread can
    // still report the position before the latest one.
    let mut previous = parked;
    let mut latest = parked;
    loop {
        let found = position()?;
        if !same_place(found, latest) && !same_place(found, previous) {
            return Ok(());
        }
        let progress = started_at.elapsed().div_duration_f64(HUD_SHAKE_DURATION);
        if progress >= 1.0 {
            return set_position(parked);
        }
        let offset_px = HUD_SHAKE_SWING_PX
            * scale_factor
            * (1.0 - progress)
            * (TAU * HUD_SHAKE_SWINGS * progress).sin();
        previous = latest;
        latest = PhysicalPosition::new(parked.x + offset_px.round() as i32, parked.y);
        set_position(latest)?;
        tokio::time::sleep(HUD_SHAKE_FRAME).await;
    }
}

/// Keep the two windows one app; wire this at startup. Closing the main
/// window takes the HUD with it, and the main window coming back by any
/// route (Dock thumbnail, Mission Control) dismisses the HUD.
pub fn couple_windows<Rt: Runtime>(app: &AppHandle<Rt>) {
    let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    let handle = app.clone();
    main.on_window_event(move |event| match event {
        WindowEvent::Destroyed | WindowEvent::Focused(true) => close_hud(&handle),
        _ => {}
    });
}

/// Clicking the Dock icon means "show me TrainerPro": the full window, with
/// the HUD dismissed, whether the HUD was showing or hidden. `Reopen` exists
/// only on macOS.
#[cfg(target_os = "macos")]
pub fn on_run_event<Rt: Runtime>(app: &AppHandle<Rt>, event: &RunEvent) {
    if let RunEvent::Reopen { .. } = event {
        if app.get_webview_window(HUD_WINDOW_LABEL).is_some() {
            close_hud(app);
            show_main_window(app);
        }
    }
}

fn close_hud<Rt: Runtime>(app: &AppHandle<Rt>) {
    if let Some(hud) = app.get_webview_window(HUD_WINDOW_LABEL) {
        let _ = hud.close();
    }
}

fn show_main_window<Rt: Runtime>(app: &AppHandle<Rt>) {
    if let Some(main) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// Logical position that parks the HUD in the primary screen's top-right
/// corner; `None` leaves the placement to the window manager.
fn top_right_position<Rt: Runtime>(app: &AppHandle<Rt>) -> Option<(f64, f64)> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let size = monitor.size().to_logical::<f64>(scale);
    let origin = monitor.position().to_logical::<f64>(scale);
    Some((
        origin.x + size.width - HUD_WIDTH_PX - HUD_SCREEN_MARGIN_PX,
        origin.y + HUD_SCREEN_MARGIN_PX,
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const PARKED: PhysicalPosition<i32> = PhysicalPosition { x: 1_000, y: 48 };
    const SCALE_FACTOR: f64 = 2.0;
    const SWING_PX: f64 = HUD_SHAKE_SWING_PX * SCALE_FACTOR;

    /// Every position a shake put the window in, oldest first.
    async fn shaken(found: impl Fn(&[PhysicalPosition<i32>]) -> PhysicalPosition<i32>) -> Vec<i32> {
        let positions = RefCell::new(vec![PARKED]);
        shake(
            SCALE_FACTOR,
            || Ok(found(&positions.borrow())),
            |position| {
                positions.borrow_mut().push(position);
                Ok(())
            },
        )
        .await
        .unwrap();
        let positions = positions.into_inner();
        assert!(positions.iter().all(|position| position.y == PARKED.y));
        positions
            .iter()
            .map(|position| position.x - PARKED.x)
            .collect()
    }

    #[tokio::test]
    async fn a_shake_swings_both_ways_and_returns_exactly() {
        let offsets = shaken(|positions| *positions.last().unwrap()).await;
        let (left, right) = (offsets.iter().min().unwrap(), offsets.iter().max().unwrap());
        assert!(*left < 0 && *right > 0, "{offsets:?}");
        assert!(offsets
            .iter()
            .all(|offset| f64::from(offset.abs()) <= SWING_PX));
        assert_eq!(offsets.last(), Some(&0));
    }

    #[tokio::test]
    async fn a_position_one_move_behind_is_not_a_drag() {
        let offsets = shaken(|positions| positions[positions.len().saturating_sub(2)]).await;
        assert!(offsets.iter().any(|offset| *offset != 0), "{offsets:?}");
        assert_eq!(offsets.last(), Some(&0));
    }

    #[tokio::test]
    async fn a_position_snapped_to_whole_logical_pixels_is_not_a_drag() {
        let offsets = shaken(|positions| {
            let set = *positions.last().unwrap();
            PhysicalPosition::new(set.x - set.x % SCALE_FACTOR as i32, set.y)
        })
        .await;
        assert!(offsets.iter().any(|offset| offset % 2 != 0), "{offsets:?}");
        assert_eq!(offsets.last(), Some(&0));
    }

    #[tokio::test]
    async fn dragging_the_window_stops_the_shake_where_the_rider_put_it() {
        const MOVES_BEFORE_DRAG: usize = 5;
        let dragged = PhysicalPosition::new(PARKED.x - 300, PARKED.y + 200);
        let offsets = shaken(|positions| {
            if positions.len() > MOVES_BEFORE_DRAG {
                dragged
            } else {
                *positions.last().unwrap()
            }
        })
        .await;
        assert_eq!(offsets.len(), MOVES_BEFORE_DRAG + 1, "{offsets:?}");
    }
}
