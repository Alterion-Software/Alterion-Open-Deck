#!/usr/bin/env python3
"""Smoke test the browser build headless: load, new deck, type, save bytes.

    python3 web/serve.py 8766 &      # serves web/dist
    python3 web/qa.py [URL]

URL defaults to http://127.0.0.1:8766/index.html. Needs a Chromium (brave,
chromium or google-chrome on PATH) and the websocket-client module. Prints
each step and exits non-zero on the first failure, with the page's console.
"""
import base64
import json
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request

import websocket

URL = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8766/index.html"
PORT = 9341


def browser():
    for name in ("brave", "chromium", "google-chrome", "chromium-browser"):
        if shutil.which(name):
            return name
    raise SystemExit("no Chromium on PATH")


class Page:
    def __init__(self):
        self.profile = tempfile.mkdtemp()
        self.proc = subprocess.Popen(
            [browser(), "--headless=new", "--no-sandbox", f"--user-data-dir={self.profile}",
             "--no-first-run", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
             f"--remote-debugging-port={PORT}", "--window-size=1400,900", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        page = None
        for _ in range(100):
            try:
                tabs = json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json"))
                page = [t for t in tabs if t["type"] == "page"][0]
                break
            except Exception:
                time.sleep(0.2)
        if page is None:
            raise SystemExit("the browser did not start")
        self.ws = websocket.create_connection(page["webSocketDebuggerUrl"], timeout=120)
        self.n = 0
        self.console = []
        for method in ("Runtime.enable", "Log.enable", "Page.enable"):
            self.call(method)

    def note(self, message):
        if message.get("method") == "Runtime.consoleAPICalled":
            args = message["params"].get("args", [])
            self.console.append(" ".join(str(a.get("value", a.get("description", ""))) for a in args))
        elif message.get("method") == "Runtime.exceptionThrown":
            self.console.append("exception: " + json.dumps(message["params"]["exceptionDetails"])[:500])

    def call(self, method, params=None):
        self.n += 1
        mine = self.n
        self.ws.send(json.dumps({"id": mine, "method": method, "params": params or {}}))
        while True:
            message = json.loads(self.ws.recv())
            self.note(message)
            if message.get("id") == mine:
                return message.get("result", {})

    def eval(self, expression):
        result = self.call("Runtime.evaluate", {"expression": expression, "awaitPromise": True, "returnByValue": True})
        if "exceptionDetails" in result:
            raise RuntimeError(json.dumps(result["exceptionDetails"])[:800])
        return result.get("result", {}).get("value")

    def close(self):
        self.proc.terminate()
        shutil.rmtree(self.profile, ignore_errors=True)


def wait_for(page, expression, seconds=90):
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            if page.eval(expression):
                return True
        except RuntimeError:
            pass
        time.sleep(0.5)
    return False


def main():
    page = Page()
    failed = False
    try:
        page.call("Page.navigate", {"url": URL})
        steps = [
            ("load", lambda: wait_for(page, "!!(window.adk && window.adk.deckStatus && window.adk.deckStatus())")),
            ("new deck", lambda: page.eval("adk.newDeck(1), true") and wait_for(page, "adk.deckStatus().slides >= 1")),
            ("type", lambda: page.eval("adk.__typeForTesting('Hello from the browser')")),
            ("dirty", lambda: page.eval("adk.deckStatus().dirty")),
            ("pptx bytes", lambda: page.eval("(() => { const b = adk.deckBytes('pptx'); return b.length > 1000 && b[0] === 0x50 && b[1] === 0x4b; })()")),
            ("odp bytes", lambda: page.eval("adk.deckBytes('odp').length > 500")),
        ]
        for name, step in steps:
            ok = bool(step())
            print(f"{'ok  ' if ok else 'FAIL'} {name}")
            if not ok:
                failed = True
                break
        shot = page.call("Page.captureScreenshot", {"format": "png"})
        if shot.get("data"):
            with open("qa-deck.png", "wb") as f:
                f.write(base64.b64decode(shot["data"]))
            print("screenshot: qa-deck.png")
        if not failed:
            # Presenter View, for its picture: a second slide, then the show.
            ok = bool(page.eval("adk.__presenterForTesting()"))
            print(f"{'ok  ' if ok else 'FAIL'} presenter view")
            failed = not ok
            time.sleep(2)
            shot = page.call("Page.captureScreenshot", {"format": "png"})
            if shot.get("data"):
                with open("qa-presenter.png", "wb") as f:
                    f.write(base64.b64decode(shot["data"]))
                print("screenshot: qa-presenter.png")
    finally:
        if failed:
            print("console:")
            for line in page.console[-40:]:
                print("  " + line[:300])
        page.close()
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
