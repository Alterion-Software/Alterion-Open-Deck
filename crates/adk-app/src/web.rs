//! The browser build's start, and the page's way in.
//!
//! The desktop's `main` claims the handoff socket and waits for the
//! launcher's splash. A page has neither: it is one tab, opened by whoever
//! loaded it, with a canvas for its one window. So this starts the same
//! application on gpui's browser platform and opens the same main window,
//! and the rest of the program does not know the difference. Files live on
//! the page's own disk (`alterion_fs`, kept in IndexedDB); what leaves it
//! leaves as a download, or as bytes handed to the embedding page.
//!
//! ```text
//!   page (web/adk-host.js)            this module
//!   ----------------------            -----------
//!   start({ backend, downloads }) ->  mount the disk, open the window
//!   onReady(fn)                   <-  the window is up
//!   openDeck(name, bytes)         ->  onto the disk, then Open
//!   deckBytes(format)             ->  the open deck as .pptx or .odp
//!   deckStatus()                  ->  { name, path, dirty, slides, slide }
//!   save() / downloadDeck(format) ->  Save, or a copy as a download
//!   onSave(fn)                    <-  { name, path, bytes } per file written
//!   onChange(fn)                  <-  { dirty, slide, slides } when they move
//!   onError(fn)                   <-  the panic's message
//! ```

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adk_core::DeckKind;
use alterion_shell::{applog, fonts, icons, theme};
use gpui::App;
use gpui_platform_web::{WebBackendPreference, WebPlatform};
use wasm_bindgen::prelude::*;

use crate::state::{AppState, Edit, PendingAction};

/// What the page can ask for when it starts the application.
struct Options {
    backend: WebBackendPreference,
    /// Hand every file written over as a download. A page that embeds the
    /// application and keeps the files itself turns this off and listens
    /// for `save` instead.
    downloads: bool,
}

impl Options {
    fn read(value: &JsValue) -> Options {
        let mut options = Options { backend: WebBackendPreference::default(), downloads: true };
        let get = |key: &str| js_sys::Reflect::get(value, &JsValue::from_str(key)).ok();
        if let Some(backend) = get("backend").and_then(|v| v.as_string()) {
            options.backend = match backend.as_str() {
                "webgl" | "webgl2" => WebBackendPreference::WebGl,
                "webgpu" => WebBackendPreference::WebGpu,
                _ => WebBackendPreference::Auto,
            };
        }
        if let Some(downloads) = get("downloads").and_then(|v| v.as_bool()) {
            options.downloads = downloads;
        }
        options
    }
}

/// Start the application in this page. Called once, by the host script.
#[wasm_bindgen(js_name = start)]
pub fn start(options: JsValue) {
    gpui_platform::web_init();
    std::panic::set_hook(Box::new(crashed));
    // The page has no system fonts for slides to be drawn in: the shell's
    // own face is handed to the renderer, before it first measures text.
    adk_render::fonts::add_font(alterion_shell::fonts::UI.to_vec());
    listen_for_drops();
    alterion_shell::identity::init(&crate::identity::IDENTITY);
    applog::start();
    let options = Options::read(&options);
    DOWNLOADS.with(|d| d.set(options.downloads));
    // The page's disk is read back first, so settings, recent files and
    // recovery snapshots are there before anything asks for them.
    wasm_bindgen_futures::spawn_local(async move {
        alterion_fs::mount().await;
        // Open and Save As start in Documents; on a first visit it is not
        // there yet, and the browser would start in the bare home folder.
        let _ = alterion_fs::create_dir_all(documents());
        run(options);
    });
}

fn run(options: Options) {
    // Single threaded: worker threads in a browser need SharedArrayBuffer,
    // which needs the page served with COOP and COEP headers, and a nightly
    // compiler for the atomics. Nothing here needs them.
    let platform = Rc::new(WebPlatform::new_with_backend(false, options.backend));
    gpui::Application::with_platform(platform).with_assets(icons::Assets).run(|cx: &mut App| {
        fonts::register(cx);
        cx.set_global(theme::Theme::new(theme::Palette::Dark));
        crate::open_main_window(cx);
        cx.activate(true);
    });
}

fn documents() -> PathBuf {
    PathBuf::from(alterion_fs::WEB_HOME).join("Documents")
}

// ------------------------------------------------- a panic, and a file dropped

#[wasm_bindgen(inline_js = r#"
export function show_crash(message) {
    if (document.getElementById("adk-crash")) return;
    const cover = document.createElement("div");
    cover.id = "adk-crash";
    cover.setAttribute("role", "alertdialog");
    cover.style.cssText = "position:fixed;inset:0;z-index:2147483647;display:flex;" +
        "align-items:center;justify-content:center;background:rgba(20,22,26,.82);" +
        "font:14px/1.5 system-ui,sans-serif;color:#1d1f23";
    const card = document.createElement("div");
    card.style.cssText = "background:#fff;border-radius:8px;padding:24px 28px;max-width:560px;" +
        "box-shadow:0 12px 40px rgba(0,0,0,.4)";
    const heading = document.createElement("h2");
    heading.textContent = "Something went wrong";
    heading.style.cssText = "margin:0 0 8px;font-size:18px";
    const text = document.createElement("p");
    text.textContent = "Alterion Open Deck stopped and cannot carry on in this tab. " +
        "Reload to start it again: presentations saved in the browser are kept, and one " +
        "with unsaved changes is offered back from its last recovery snapshot.";
    text.style.margin = "0 0 12px";
    const detail = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = "Details";
    const pre = document.createElement("pre");
    pre.textContent = message;
    pre.style.cssText = "white-space:pre-wrap;font-size:12px;max-height:200px;overflow:auto;" +
        "background:#f3f4f6;padding:8px;border-radius:4px";
    detail.append(summary, pre);
    const reload = document.createElement("button");
    reload.textContent = "Reload";
    reload.style.cssText = "margin-top:16px;padding:6px 18px;border:0;border-radius:4px;" +
        "background:#2e5f64;color:#fff;font:inherit;cursor:pointer";
    reload.onclick = () => location.reload();
    card.append(heading, text, detail, reload);
    cover.append(card);
    document.body.append(cover);
}

export function listen_for_drops(open) {
    const carriesFiles = (event) =>
        event.dataTransfer && Array.from(event.dataTransfer.types || []).includes("Files");
    window.addEventListener("dragover", (event) => {
        if (carriesFiles(event)) {
            event.preventDefault();
            event.dataTransfer.dropEffect = "copy";
        }
    });
    window.addEventListener("drop", async (event) => {
        const file = event.dataTransfer && event.dataTransfer.files && event.dataTransfer.files[0];
        if (!file) return;
        event.preventDefault();
        open(file.name, new Uint8Array(await file.arrayBuffer()));
    });
}
"#)]
extern "C" {
    fn show_crash(message: &str);
    #[wasm_bindgen(js_name = listen_for_drops)]
    fn listen_for_drops_js(open: &Closure<dyn FnMut(String, js_sys::Uint8Array)>);
}

/// A panic cannot be recovered from in the browser: the build aborts, and
/// whatever was borrowed stays borrowed. So the page is told plainly, the
/// payload goes to the console and to the host, and the way out is a reload.
fn crashed(info: &std::panic::PanicHookInfo<'_>) {
    let message = info.to_string();
    web_sys::console::error_1(&JsValue::from_str(&format!("Alterion Open Deck: {message}")));
    show_crash(&message);
    // try_borrow: the panic may have happened with the host borrowed.
    let on_error = HOST.with(|host| host.try_borrow().ok().and_then(|host| host.on_error.clone()));
    if let Some(on_error) = on_error {
        let _ = on_error.call1(&JsValue::NULL, &JsValue::from_str(&message));
    }
}

/// Panic on purpose, so a test can see the notice and the host's onError.
#[wasm_bindgen(js_name = __panicForTesting)]
pub fn panic_for_testing() {
    panic!("a panic asked for by __panicForTesting");
}

/// A presentation dropped anywhere on the page is opened, as if it had been
/// uploaded and chosen in Open.
fn listen_for_drops() {
    let open = Closure::<dyn FnMut(String, js_sys::Uint8Array)>::new(|name: String, bytes: js_sys::Uint8Array| {
        if let Err(why) = open_deck(name.clone(), bytes.to_vec()) {
            applog::line(format_args!("drop: {name} could not be opened: {why:?}"));
        }
    });
    listen_for_drops_js(&open);
    // For the life of the page.
    open.forget();
}

// ---------------------------------------------------------------- the host API
//
// What a page embedding this build can do with it, from JavaScript. The
// wrapper in `web/adk-host.js` turns these into the documented API.

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host::default());
    static DOWNLOADS: Cell<bool> = const { Cell::new(true) };
}

/// The application, as the page reaches it.
#[derive(Default)]
struct Host {
    app: Option<gpui::AsyncApp>,
    state: Option<gpui::WeakEntity<AppState>>,
    on_save: Option<js_sys::Function>,
    on_ready: Option<js_sys::Function>,
    on_error: Option<js_sys::Function>,
    on_change: Option<js_sys::Function>,
    /// What the page was last told about: dirty, the slide, how many.
    told: Option<(bool, usize, usize)>,
}

/// Remember the presentation's state once the window has made it, and tell
/// the page the application is ready.
pub fn adopt(state: &gpui::Entity<AppState>, cx: &mut App) {
    let ready = HOST.with(|host| {
        let mut host = host.borrow_mut();
        host.app = Some(cx.to_async());
        host.state = Some(state.downgrade());
        host.on_ready.clone()
    });
    // Every change to the state notifies; the page hears about the ones that
    // moved what it is told: unsaved changes, the slide, the slide count.
    cx.observe(state, |state, cx| {
        let s = state.read(cx);
        let now = (s.dirty(), s.slide, s.pres.slides.len());
        let callback = HOST.with(|host| {
            let mut host = host.borrow_mut();
            if host.told == Some(now) {
                return None;
            }
            host.told = Some(now);
            host.on_change.clone()
        });
        if let Some(callback) = callback {
            // After this update, so a page that asks for more straight away
            // does not find the state mid-change.
            wasm_bindgen_futures::spawn_local(async move {
                let detail = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&detail, &"dirty".into(), &now.0.into());
                let _ = js_sys::Reflect::set(&detail, &"slide".into(), &(now.1 as u32).into());
                let _ = js_sys::Reflect::set(&detail, &"slides".into(), &(now.2 as u32).into());
                let _ = callback.call1(&JsValue::NULL, &detail);
            });
        }
    })
    .detach();
    if let Some(ready) = ready {
        // After this frame, so the window is there to be talked to.
        cx.defer(move |_| {
            let _ = ready.call0(&JsValue::NULL);
        });
    }
}

/// Run `f` on the presentation's state, if the application is up.
fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> Result<R, JsValue> {
    let (app, state) = HOST.with(|host| {
        let host = host.borrow();
        (host.app.clone(), host.state.clone())
    });
    let (Some(app), Some(state)) = (app, state) else {
        return Err(JsValue::from_str("the application has not started"));
    };
    let state = state.upgrade().ok_or_else(|| JsValue::from_str("the presentation has closed"))?;
    Ok(app.update(|cx| state.edit(cx, f)))
}

/// The MIME type of a file the application writes.
fn mime_of(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Some("potx") => "application/vnd.openxmlformats-officedocument.presentationml.template",
        Some("ppsx") => "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
        Some("odp") => "application/vnd.oasis.opendocument.presentation",
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Hand a file over: to the page's `save` listener, and as a download unless
/// the page asked for none.
fn hand_over(name: &str, path: &Path, bytes: &[u8]) {
    if let Some(callback) = HOST.with(|host| host.borrow().on_save.clone()) {
        let detail = js_sys::Object::new();
        let set = |key: &str, value: JsValue| js_sys::Reflect::set(&detail, &key.into(), &value);
        let _ = set("name", name.into());
        let _ = set("path", path.display().to_string().into());
        let _ = set("bytes", js_sys::Uint8Array::from(bytes).into());
        let _ = callback.call1(&JsValue::NULL, &detail);
    }
    if DOWNLOADS.with(Cell::get)
        && let Err(why) = alterion_shell::web::download(name, mime_of(path), bytes)
    {
        applog::line(format_args!("download: {name}: {why}"));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "download".into())
}

/// A file was written to the page's disk (a save, an export): hand it over.
pub fn saved(path: &Path) {
    match alterion_fs::read(path) {
        Ok(bytes) => hand_over(&file_name(path), path, &bytes),
        Err(why) => applog::line(format_args!("hand over: {}: {why}", path.display())),
    }
}

/// An export was written to the page's disk, the same as [`saved`].
pub fn delivered(path: &Path) {
    saved(path);
}

/// A folder of exported pictures: handed over as one archive, since a
/// download per slide is one the browser asks about every time.
pub fn delivered_folder(folder: &Path) {
    match zip_folder(folder) {
        Ok(bytes) => {
            let name = format!("{}.zip", file_name(folder));
            hand_over(&name, &folder.with_extension("zip"), &bytes);
        }
        Err(why) => applog::line(format_args!("archive: {}: {why}", folder.display())),
    }
}

fn zip_folder(folder: &Path) -> Result<Vec<u8>, String> {
    use std::io::Write as _;
    let mut entries: Vec<PathBuf> = alterion_fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| alterion_fs::is_file(path))
        .collect();
    entries.sort();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // PNG and JPEG are compressed already; only SVG gains from deflate.
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for path in entries {
        let bytes = alterion_fs::read(&path).map_err(|e| e.to_string())?;
        let svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        zip.start_file(file_name(&path), if svg { deflated } else { stored }).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// Called with no arguments once the main window is up.
#[wasm_bindgen(js_name = onReady)]
pub fn on_ready(callback: js_sys::Function) {
    HOST.with(|host| host.borrow_mut().on_ready = Some(callback));
}

/// Called with `{ name, path, bytes }` whenever a file is saved or exported.
#[wasm_bindgen(js_name = onSave)]
pub fn on_save(callback: js_sys::Function) {
    HOST.with(|host| host.borrow_mut().on_save = Some(callback));
}

/// Called with `{ dirty, slide, slides }` when the presentation gains or
/// loses unsaved changes, moves to another slide, or gains or loses one.
#[wasm_bindgen(js_name = onChange)]
pub fn on_change(callback: js_sys::Function) {
    HOST.with(|host| host.borrow_mut().on_change = Some(callback));
}

/// Called with the panic's message if the application stops. The page has
/// already been covered with a notice offering a reload.
#[wasm_bindgen(js_name = onError)]
pub fn on_error(callback: js_sys::Function) {
    HOST.with(|host| host.borrow_mut().on_error = Some(callback));
}

/// Whether files written are handed over as downloads as well as to the
/// `save` listeners. The page's `start` option, changeable later.
#[wasm_bindgen(js_name = setDownloads)]
pub fn set_downloads(on: bool) {
    DOWNLOADS.with(|d| d.set(on));
}

/// Open a presentation the page holds (`.pptx`, `.potx`, `.ppsx`, `.odp`,
/// `.ppt`), told apart by `name`. It is put in the page's Documents folder
/// first, so Save writes it back there. Unsaved changes to the open one are
/// asked about first, as Open does.
#[wasm_bindgen(js_name = openDeck)]
pub fn open_deck(name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
    let file = Path::new(&name)
        .file_name()
        .ok_or_else(|| JsValue::from_str("the presentation needs a file name"))?
        .to_owned();
    let path = documents().join(file);
    alterion_fs::write(&path, &bytes).map_err(|why| JsValue::from_str(&why.to_string()))?;
    with_state(move |s| s.guard(PendingAction::Open(path)))
}

/// For the smoke test (web/qa.py): type `text` into the current slide's
/// title placeholder, as clicking it and typing would, and finish typing.
#[wasm_bindgen(js_name = __typeForTesting)]
pub fn type_for_testing(text: String) -> Result<bool, JsValue> {
    with_state(move |s| {
        let Some(id) = s.current().and_then(|sl| adk_core::edit::outline_shapes(sl).0) else { return false };
        s.start_typing(id, None);
        s.type_text(&text);
        s.commit_typing();
        s.current().and_then(|sl| sl.title()).is_some_and(|t| t.contains(&text))
    })
}

/// For the smoke test (web/qa.py): give the deck a second slide with a
/// title and notes, and start the show in Presenter View, for a picture of it.
#[wasm_bindgen(js_name = __presenterForTesting)]
pub fn presenter_for_testing() -> Result<bool, JsValue> {
    with_state(move |s| {
        s.greetings.clear();
        let _ = s.pres.set_notes(0, "Welcome everyone. Introduce the agenda, then hand over to the demo.");
        s.new_slide(None);
        if let Some(id) = s.current().and_then(|sl| adk_core::edit::outline_shapes(sl).0) {
            s.start_typing(id, None);
            s.type_text("What comes next");
            s.commit_typing();
        }
        s.start_show_as(0, crate::state::ShowMode::Presenter);
        s.show.is_some()
    })
}

/// Start a new presentation in one of the built-in themes (0 to 3), through
/// the unsaved changes guard, as File > New does.
#[wasm_bindgen(js_name = newDeck)]
pub fn new_deck(theme: Option<u32>) -> Result<(), JsValue> {
    let theme = theme.unwrap_or(0) as usize;
    with_state(move |s| s.guard(PendingAction::New(theme)))
}

/// The open presentation as a file: `"pptx"` (the default) or `"odp"`.
#[wasm_bindgen(js_name = deckBytes)]
pub fn deck_bytes(format: Option<String>) -> Result<Vec<u8>, JsValue> {
    let odp = match format.as_deref().map(str::to_ascii_lowercase).as_deref() {
        None | Some("pptx") => false,
        Some("odp") => true,
        Some(other) => return Err(JsValue::from_str(&format!("no writer for .{other}: pptx or odp"))),
    };
    with_state(move |s| {
        s.commit_typing();
        if odp { adk_core::odp::write(&s.pres) } else { adk_core::pptx::write(&s.pres, DeckKind::Presentation).map_err(|e| e.to_string()) }
    })?
    .map_err(|why| JsValue::from_str(&why))
}

/// The open presentation's file name (null until it is saved or opened from
/// a file), its path on the page's disk, whether it has unsaved changes, how
/// many slides it has, and which one is showing (from 0).
#[wasm_bindgen(js_name = deckStatus)]
pub fn deck_status() -> Result<JsValue, JsValue> {
    let (name, path, dirty, slides, slide) = with_state(|s| {
        let name = s.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let path = s.path.as_ref().map(|p| p.display().to_string());
        (name, path, s.dirty(), s.pres.slides.len(), s.slide)
    })?;
    let status = js_sys::Object::new();
    let set = |key: &str, value: JsValue| js_sys::Reflect::set(&status, &key.into(), &value);
    let _ = set("name", name.map(JsValue::from).unwrap_or(JsValue::NULL));
    let _ = set("path", path.map(JsValue::from).unwrap_or(JsValue::NULL));
    let _ = set("dirty", dirty.into());
    let _ = set("slides", (slides as u32).into());
    let _ = set("slide", (slide as u32).into());
    Ok(status.into())
}

/// Save the open presentation where it was opened from, as the Save button
/// does; the page hears of it through `save`. Returns false when it has
/// never been saved, which is when Save would ask where: use `downloadDeck`
/// or `deckBytes` for a presentation with no file yet.
#[wasm_bindgen(js_name = save)]
pub fn save() -> Result<bool, JsValue> {
    with_state(|s| s.save())
}

/// Download a copy of the open presentation as `"pptx"` (the default) or
/// `"odp"`, named after it. Nothing on the page's disk changes and the
/// presentation stays as it was, unsaved changes and all.
#[wasm_bindgen(js_name = downloadDeck)]
pub fn download_deck(format: Option<String>) -> Result<(), JsValue> {
    let extension = format.clone().unwrap_or_else(|| "pptx".into()).to_ascii_lowercase();
    let bytes = deck_bytes(format)?;
    let name = with_state(|s| s.name())?;
    let name = format!("{name}.{extension}");
    alterion_shell::web::download(&name, mime_of(Path::new(&name)), &bytes).map_err(|why| JsValue::from_str(&why))
}
