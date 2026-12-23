// The page's side of the browser build of Alterion Open Deck.
//
//   import { boot } from "./adk-host.js";
//   const adk = await boot({
//     backend: "best",              // "best" (default) | "webgl" | "webgpu" | "auto"
//     deckUrl: "/decks/pitch.pptx", // optional: a presentation to open once ready
//     downloads: true,              // hand files written over as downloads (default)
//     onSave: ({ name, path, bytes }) => { ... },  // every file saved or exported
//     onError: (message) => { ... },  // the application stopped (a panic)
//     bridge: { origin: "https://host.example" },  // optional: see below
//   });
//   adk.openDeck("pitch.pptx", bytes); // .pptx .potx .ppsx .odp .ppt
//   adk.newDeck(0);                    // a new presentation in built-in theme 0 to 3
//   const bytes = adk.deckBytes();     // the open presentation, as .pptx
//   adk.deckBytes("odp");              // or as .odp
//   adk.deckStatus();                  // { name, path, dirty, slides, slide }
//   adk.save();                        // Save, as the button does; false if never saved
//   adk.downloadDeck("pptx");          // a copy as a download ("pptx" or "odp")
//   adk.setDownloads(false);           // stop handing files over as downloads
//
// Events, each with any number of listeners:
//   adk.on("save", ({ name, path, bytes }) => ...)   // a save or an export
//   adk.on("change", ({ dirty, slide, slides }) => ...)
//   adk.on("error", (message) => ...)  // a panic; the page shows a reload notice
// onSave, onChange and onError are the same as on(...).
//
// Files live on the page's own disk (IndexedDB), under /home/web. Save and
// every export are handed to the "save" listeners and, unless downloads is
// false, downloaded too. A folder of exported pictures arrives as one .zip.
// A file dropped on the page is opened as if it had been uploaded in Open.
// If the application panics it covers the page with a notice offering a
// reload, logs the message to the console and raises "error".
//
// The application draws into one canvas it adds to <body>, filling the page.
// To embed it in part of a larger page, load the page that boots it in an
// iframe; one application per page.
//
// The postMessage bridge, for a host on another origin that embeds it in an
// iframe. Boot with bridge: { origin } (index.html does this for
// ?origin=https://host.example). Only messages from that exact origin are
// read, and replies and events are posted to it alone.
//   host -> app  { adk: 1, id, method, args: [...] }
//   app -> host  { adk: 1, id, result }  or  { adk: 1, id, error }
//   app -> host  { adk: 1, event, detail }   ready, save, change, error
// method is any API function above except on/onX. deckBytes and the save
// event carry Uint8Array.
import init, * as wasm from "./adk.js";

const EVENTS = ["save", "change", "error"];

export async function boot(options = {}) {
  const started = performance.now();
  await init(options.wasmUrl);

  const listeners = Object.fromEntries(EVENTS.map((name) => [name, []]));
  const emit = (name, detail) => {
    for (const listener of listeners[name]) {
      try {
        listener(detail);
      } catch (error) {
        console.error(`[adk-host] a ${name} listener threw`, error);
      }
    }
  };
  const on = (name, listener) => {
    if (!listeners[name]) throw new Error(`no such event: ${name}`);
    listeners[name].push(listener);
    return () => {
      listeners[name] = listeners[name].filter((l) => l !== listener);
    };
  };
  wasm.onSave((detail) => emit("save", detail));
  wasm.onChange((detail) => emit("change", detail));
  wasm.onError((message) => emit("error", message));
  if (options.onSave) on("save", options.onSave);
  if (options.onError) on("error", options.onError);

  const ready = new Promise((resolve) => wasm.onReady(resolve));
  const backend = await chooseBackend(options.backend || "best");
  wasm.start({ backend, downloads: options.downloads !== false });
  await ready;
  console.log(`[adk-host] ready in ${Math.round(performance.now() - started)} ms on ${backend}`);

  const api = {
    openDeck: (name, bytes) =>
      wasm.openDeck(name, bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes)),
    newDeck: (theme) => wasm.newDeck(theme ?? undefined),
    deckBytes: (format) => wasm.deckBytes(format ?? undefined),
    deckStatus: () => wasm.deckStatus(),
    save: () => wasm.save(),
    downloadDeck: (format) => wasm.downloadDeck(format ?? undefined),
    setDownloads: (on) => wasm.setDownloads(Boolean(on)),
    on,
    onSave: (listener) => on("save", listener),
    onChange: (listener) => on("change", listener),
    onError: (listener) => on("error", listener),
    // Tests only: panic, to see the notice and the error event.
    __panicForTesting: () => wasm.__panicForTesting(),
    // Tests only: type into the current slide's title.
    __typeForTesting: (text) => wasm.__typeForTesting(String(text)),
    __presenterForTesting: () => wasm.__presenterForTesting(),
  };

  if (options.bridge && options.bridge.origin) {
    bridge(api, options.bridge.origin, options.bridge.target || window.parent);
  }

  if (options.deckUrl) {
    const response = await fetch(options.deckUrl);
    if (!response.ok) throw new Error(`could not fetch ${options.deckUrl}: ${response.status}`);
    const name = decodeURIComponent(
      new URL(options.deckUrl, location.href).pathname.split("/").pop() || "presentation.pptx",
    );
    api.openDeck(name, new Uint8Array(await response.arrayBuffer()));
  }
  window.adk = api;
  return api;
}

const BRIDGED = [
  "openDeck", "newDeck", "deckBytes", "deckStatus", "save", "downloadDeck", "setDownloads",
];

// Answer a host page on `origin` through postMessage, and tell it about events.
function bridge(api, origin, target) {
  if (origin === "*") throw new Error("the bridge needs the host's exact origin, not *");
  const post = (message) => target.postMessage({ adk: 1, ...message }, origin);
  window.addEventListener("message", async (event) => {
    if (event.origin !== origin || event.source !== target) return;
    const message = event.data;
    if (!message || message.adk !== 1 || typeof message.method !== "string") return;
    const { id, method, args = [] } = message;
    try {
      if (!BRIDGED.includes(method)) throw new Error(`no such method: ${method}`);
      const result = await api[method](...args);
      post({ id, result });
    } catch (error) {
      post({ id, error: String(error && error.message ? error.message : error) });
    }
  });
  for (const name of EVENTS) api.on(name, (detail) => post({ event: name, detail }));
  post({ event: "ready" });
}

// Which renderer to ask for. "best" means WebGPU when this browser has a
// hardware adapter that hands out a device, and WebGL2 otherwise. A software
// adapter (SwiftShader, which headless browsers and machines without a
// usable GPU get) is passed over: there WebGPU lost its device after it was
// created, which gpui cannot fall back from, and the page stayed white. When
// WebGPU is asked for, gpui itself still falls back to WebGL2 if creating it
// fails. localStorage "adk/backend" pins a choice for this browser.
export async function chooseBackend(asked = "best") {
  const pinned = localStorage.getItem("adk/backend");
  if (asked === "best" && pinned) asked = pinned;
  if (asked !== "best") return asked;
  if (!navigator.gpu) return "webgl";
  try {
    const adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
    if (!adapter) return "webgl";
    const info = adapter.info || {};
    const described = `${info.vendor || ""} ${info.architecture || ""} ${info.description || ""}`;
    if (adapter.isFallbackAdapter || info.isFallbackAdapter || /swiftshader|llvmpipe|software/i.test(described)) {
      return "webgl";
    }
    const device = await adapter.requestDevice();
    device.destroy();
    return "auto";
  } catch (error) {
    return "webgl";
  }
}
