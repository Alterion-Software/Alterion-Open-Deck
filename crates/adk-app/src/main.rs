//! Alterion Open Deck: a presentation editor that reads and writes
//! PowerPoint's files, with a ribbon that follows PowerPoint's layout.
//!
//! The interface is gpui, on the shell every Alterion application shares.
//! The slides are drawn by `adk-render`, one SVG renderer for the editor,
//! the thumbnails, the slide show, PNG and PDF. This file declares the
//! modules and opens the window.
//!
//! ```text
//!   Workspace (root view)
//!   +- ribbon::TitleBar, ribbon::Ribbon
//!   +- thumbs::Thumbs        the slide strip, and the slide sorter
//!   +- canvas::Canvas        the slide being edited
//!   +- notes                 the speaker notes under it
//!   +- status bar
//!   +- overlays: backstage, context menu, dialogs, welcome, slide show
//! ```

// No console window behind a release build on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod backstage;
mod browser;
mod canvas;
mod contextmenu;
mod dialogs;
mod dictionary;
mod identity;
mod keymap;
mod pictures;
mod recovery;
mod ribbon;
mod settings;
mod slideshow;
mod state;
mod thumbs;
mod updates;
mod views;
#[cfg(target_family = "wasm")]
mod web;
mod workspace;

use alterion_shell::{applog, chrome, cloud, controls, icons, spooler, theme};
#[cfg(not(target_family = "wasm"))]
use alterion_shell::{fonts, handoff};

use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, point, px, size,
};

/// The browser build is started by the page, which calls the exported
/// `start` with its options once the module has loaded; see `web.rs`.
#[cfg(target_family = "wasm")]
fn main() {}

#[cfg(not(target_family = "wasm"))]
fn main() {
    alterion_shell::identity::init(&identity::IDENTITY);

    // The launcher asks for an update check before anything else, as a run of
    // its own with no window. It never reaches the handoff: an argument of
    // `--update` is not a presentation to pass to a copy already open.
    if std::env::args().nth(1).as_deref() == Some("--update") {
        std::process::exit(alterion_shell::updates::run_for_launcher());
    }

    // A presentation double clicked while this application is already open
    // belongs in the window that is already open. Two windows on one file,
    // each saving over the other, is how work gets lost.
    if handoff::claim(handed_argument().as_ref()) == handoff::Claim::HandedOver {
        return;
    }

    // After the handoff, never before it. The log is truncated when it opens,
    // and a launch that only passes its argument along and exits would
    // otherwise cut the log of the session that is still running, from
    // underneath a file handle that copy is still writing through.
    applog::start();
    applog::bridge();

    gpui_platform::application()
        .with_assets(icons::Assets)
        .run(|cx: &mut App| {
            fonts::register(cx);
            // A palette before the first render, so nothing reads a theme
            // that is not there; the workspace corrects it to the choice and
            // the desktop on its first frame.
            cx.set_global(theme::Theme::new(theme::Palette::Dark));

            // Started by the launcher, the window waits for its splash to be
            // gone: ready is said as soon as there is something to show, and
            // the window opens when the launcher answers. A launcher that never
            // answers is outwaited, so a crashed splash cannot hide the editor.
            match launcher_handshake() {
                Some(go) => {
                    cx.spawn(async move |cx| {
                        let since = web_time::Instant::now();
                        while !go.exists() && since.elapsed() < GO_TIMEOUT {
                            cx.background_executor().timer(std::time::Duration::from_millis(15)).await;
                        }
                        let _ = alterion_fs::remove_file(&go);
                        cx.update(open_main_window);
                    })
                    .detach();
                }
                None => open_main_window(cx),
            }
            // One window is the whole application, so the window going is
            // the application going. gpui keeps running with no windows
            // unless told otherwise, which would leave a process with no
            // interface holding the handoff socket. The window only goes once
            // the close guard in `chrome` has let it.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}

#[cfg(not(target_family = "wasm"))]
/// How long the editor waits for the launcher's splash to close before it
/// opens its window regardless.
const GO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[cfg(not(target_family = "wasm"))]
/// When this copy was started by the launcher: say it is ready, and return
/// the file whose appearance means the splash has gone.
fn launcher_handshake() -> Option<std::path::PathBuf> {
    let ready = std::env::var_os("ADK_READY_FILE")?;
    let go = std::env::var_os("ADK_GO_FILE")?;
    // A ready file that cannot be written leaves the launcher to its own
    // timeout, which is slower but not stuck.
    if let Err(why) = alterion_fs::write(&ready, b"ready") {
        applog::line(format_args!("ready file: {why}"));
    }
    Some(go.into())
}

/// The application's one window.
fn open_main_window(cx: &mut App) {
    // The same size and floor the old builds asked for. Asking for
    // neither leaves the window at whatever the compositor feels like
    // handing over, which differs from one launch to the next.
    let bounds = Bounds::centered(None, size(px(1560.0), px(980.0)), cx);
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1024.0), px(640.0))),
            // The title bar, window controls and dragging are all
            // drawn in-app; see `chrome`.
            titlebar: Some(TitlebarOptions {
                title: Some(identity::IDENTITY.name.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(9.0), px(8.0))),
            }),
            window_decorations: Some(WindowDecorations::Client),
            app_owns_titlebar_drag: true,
            app_id: Some("alterion-open-deck".into()),
            ..Default::default()
        },
        |window, cx| {
            let state = cx.new(|_| state::from_command_line());
            #[cfg(target_family = "wasm")]
            web::adopt(&state, cx);
            cx.new(|cx| workspace::Workspace::new(state, window, cx))
        },
    );
    // A window that could not be opened leaves nothing to show, so
    // the reason goes to the log and the process ends, rather than
    // living on invisibly holding the handoff socket that every
    // later launch would then hand its presentation to.
    cx.spawn(async move |cx| {
        if let Err(why) = opening.await {
            applog::line(format_args!("window: could not open: {why:#}"));
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

#[cfg(not(target_family = "wasm"))]
/// The presentation this launch was asked to open, if it was asked to open one.
///
/// A relative path is resolved here, in the process that was handed it, since
/// the copy already running has a working directory of its own.
fn handed_argument() -> Option<handoff::Handed> {
    std::env::args()
        .nth(1)
        .as_deref()
        .and_then(handoff::Handed::from_argument)
}

/// Name the application, as `main` does, for a test that reaches into the
/// shell.
#[cfg(test)]
fn named() {
    alterion_shell::identity::init(&identity::IDENTITY);
}

#[cfg(test)]
mod tests {
    /// The files that put this application's own words and pictures on the
    /// screen. The shell checks its own files; these are the rest.
    const SOURCES: [&str; 11] = [
        include_str!("contextmenu.rs"),
        include_str!("ribbon.rs"),
        include_str!("dialogs.rs"),
        include_str!("backstage.rs"),
        include_str!("canvas.rs"),
        include_str!("thumbs.rs"),
        include_str!("slideshow.rs"),
        include_str!("workspace.rs"),
        include_str!("state.rs"),
        include_str!("identity.rs"),
        include_str!("browser.rs"),
    ];

    #[test]
    fn every_icon_the_interface_asks_for_actually_exists() {
        // An unknown name falls back to a plain document, so a missing icon
        // compiles and ships as a wrong picture rather than an error.
        let wrong = alterion_shell::icons::missing(&SOURCES);
        assert!(wrong.is_empty(), "these fall back to a blank document: {wrong:?}");
    }

    #[test]
    fn nothing_new_quietly_starts_depending_on_the_machine() {
        let unlisted = alterion_shell::fonts::undrawn(&SOURCES);
        assert!(
            unlisted.is_empty(),
            "typed in the interface, absent from the bundled font, and not on DRAWN_BY_THE_SYSTEM: {}",
            unlisted.join(", ")
        );
    }
}
