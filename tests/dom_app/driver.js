// Plays the user for tests/dom_app.rs (M6 U4): a classic script of the
// page's own, which runs before the module and waits for the app on the
// page's clock (virtual time under `--virtual-time-budget`). Each check
// writes one line to `#report`, `<name>: ok` or `<name>: <what went
// wrong>`, and the last line is `done`.
(() => {
  const mode = globalThis.lscTestMode;
  const report = document.getElementById("report");
  const lines = [];
  const say = (line) => {
    lines.push(line);
    report.textContent = lines.join("\n");
  };
  const check = (name, ok, what) => say(name + ": " + (ok ? "ok" : what));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const el = (id) => document.getElementById("lsc-app-" + id);
  const text = (id) => (el(id) === null ? null : el(id).textContent);
  const root = () => document.getElementById("app");
  // Waits up to `ms` of the page's clock for `ok()`.
  const until = async (ok, ms) => {
    for (let waited = 0; waited < ms; waited += 10) {
      if (ok()) return true;
      await sleep(10);
    }
    return ok();
  };
  // A reply's body comes on the real clock, and the page's clock does not
  // wait for it: virtual time stands still while a fetch is pending, but
  // lsc/page reads a body through a stream reader, which holds none open,
  // so the clock runs on between a reply's head and the end of its body.
  // On a build host (Nov 8) a body 2 ms behind its head ran the page's clock 1.6
  // to 5.7 s, and our CI once saw `back reads a` wait out 4000 ms of it
  // on a loaded host. So a step that waits for a reply waits up to `ms`
  // of the real clock: each round lets the page's clock run 10 ms, for
  // the timers that start a read, then asks the server for `/pause`,
  // which answers 20 ms later, while the page's clock stands still
  // (`text()` holds the fetch open).
  const pause = () => fetch("/pause", { cache: "no-store" }).then((r) => r.text());
  const untilReplied = async (ok, ms) => {
    for (let waited = 0; waited < ms; waited += 20) {
      if (ok()) return true;
      await sleep(10);
      await pause();
    }
    return ok();
  };
  // How many times the root's subtree changed, by task: one patch list a
  // task, so a click that renders once adds one.
  let batches = 0;
  const watch = () => {
    new MutationObserver(() => {
      batches++;
    }).observe(root(), { subtree: true, childList: true, characterData: true, attributes: true });
  };
  const click = (id) => el(id).click();
  // F7, acceptance 14: on the components page, the next insert throws,
  // once, when the driver asks, so a patch list stops in the middle. The
  // membrane takes insertBefore when its module loads, after this script.
  if (mode === "components") {
    const insert = Node.prototype.insertBefore;
    Node.prototype.insertBefore = function (node, before) {
      if (globalThis.lscStopNext === true) {
        globalThis.lscStopNext = false;
        throw new Error("the driver stopped this insert");
      }
      return insert.call(this, node, before);
    };
  }

  async function counter() {
    check("mount", await until(() => text("count") === "count 0 renders 1", 2000), "the first view never showed: " + text("count"));
    watch();
    for (let i = 1; i <= 3; i++) {
      const before = batches;
      click("inc");
      const want = "count " + i + " renders " + (i + 1);
      // The click's `storage.set` runs on IndexedDB, on the real clock,
      // before the next render: wait with `/pause` rounds.
      check("click " + i, await untilReplied(() => text("count") === want, 4000), "after the click: " + text("count"));
      // Nothing more: a second list for the click would come in this time.
      await sleep(50);
      check("click " + i + " patches once", batches - before === 1, "the click changed the root in " + (batches - before) + " tasks");
    }
    // `storage.under("counter")`'s key `n`, under the page's prefix `t`,
    // in IndexedDB's `lsc-storage`; it is
    // written on the real clock, so each round asks for `/pause`.
    const kept = () =>
      new Promise((ok) => {
        const open = indexedDB.open("lsc-storage");
        open.onerror = () => ok("no database: " + open.error);
        open.onsuccess = () => {
          const db = open.result;
          if (!db.objectStoreNames.contains("kv")) {
            db.close();
            return ok("no kv store");
          }
          const get = db.transaction("kv").objectStore("kv").get("lsc:t:counter:n");
          get.onsuccess = () => {
            db.close();
            ok(get.result);
          };
          get.onerror = () => {
            db.close();
            ok("refused: " + get.error);
          };
        };
      });
    let value = await kept();
    for (let i = 0; i < 100 && value !== "3"; i++) {
      await pause();
      value = await kept();
    }
    check("stored", value === "3", "lsc-storage holds " + JSON.stringify(value) + "; localStorage: " + JSON.stringify(Object.keys(localStorage)));
  }

  async function reads() {
    // `a` answers late and `b` at once: `a`'s reply is stale when it comes.
    click("a");
    click("b");
    // `a`'s reply may be in by the time this looks.
    check("read b", await untilReplied(() => text("status").startsWith("loaded /app/b stale"), 4000), "status: " + text("status"));
    check("items of b", el("items").textContent === "b1b2", "items: " + el("items").textContent);
    check("stale a dropped", await untilReplied(() => text("status") === "loaded /app/b stale 1", 4000), "status: " + text("status"));
    check("items still b", el("items").textContent === "b1b2", "items: " + el("items").textContent);
    check("pushed", text("path") === "at /app/b" && new URL(document.URL).pathname === "/app/b", "path: " + text("path") + ", URL " + document.URL);
  }

  async function popstate() {
    history.back();
    check("back", await until(() => text("path") === "at /app/a", 4000), "path: " + text("path"));
    check("back reads a", await untilReplied(() => text("status") === "loaded /app/a stale 1", 4000), "status: " + text("status"));
    check("items of a", el("items").textContent === "a1a2a3", "items: " + el("items").textContent);
  }

  async function escaped() {
    const kept = text("count");
    click("boom");
    check("failed", await until(() => root().getAttribute("data-lsc-host") === "failed", 2000), "data-lsc-host: " + root().getAttribute("data-lsc-host"));
    check("console", await until(() => globalThis.lscConsole.some((l) => l.includes("Boom: the boom button")), 2000), "console: " + JSON.stringify(globalThis.lscConsole));
    click("inc");
    // Nothing happens: a list for the click would come in this time.
    await sleep(200);
    check("last DOM kept", text("count") === kept && el("boom") !== null, "count: " + text("count"));
  }

  async function refused() {
    const failed = await until(() => root().getAttribute("data-lsc-host") === "failed", 20000);
    check("not started", failed, "root: " + root().getAttribute("data-lsc-host"));
    check("says why", globalThis.lscConsole.some((l) => l.includes("`main` lists `net`, and the page grants it no path")), "console: " + JSON.stringify(globalThis.lscConsole));
    check("nothing mounted", root().textContent === "server paint", "root: " + root().textContent);
  }

  // The first race: "hi", Enter, then "x" in one task, before the loop takes
  // any of them; the send's render resets the field and replays "x".
  async function composer() {
    check("mount", await until(() => el("draft") !== null && text("model") === "model ", 2000), "the first view never showed");
    const d = el("draft");
    d.focus();
    const type = (value, data) => {
      d.value = value;
      d.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data }));
    };
    type("h", "h");
    type("hi", "i");
    d.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true, cancelable: true }));
    type("hix", "x");
    check("x kept after the reset", await until(() => text("model") === "model x" && d.value === "x", 4000), "field " + JSON.stringify(d.value) + ", " + text("model"));
    check("sent hi", await untilReplied(() => text("sent") === "sent hi", 4000), text("sent"));
    check("field and model agree", d.value === "x" && text("model") === "model x", "field " + JSON.stringify(d.value) + ", " + text("model"));
    // The second race: both clicks name row 3's button; the second's message comes
    // from the tree the user clicked, where it removes r3, not r4.
    const buttons = el("rows").querySelectorAll("button");
    buttons[3].click();
    buttons[3].click();
    check("second click names r3", await until(() => el("rows").textContent === "r0x12r1x12r2x12r4x12", 2000), el("rows").textContent);
    // Nothing more: a list that removed r4 too would come in this time.
    await sleep(100);
    check("r4 kept", el("rows").textContent === "r0x12r1x12r2x12r4x12", el("rows").textContent);
    // A select's record takes its message from the tree the user chose
    // on: r1 goes first, and the select the user changed was r2's.
    const rows = el("rows").querySelectorAll("li");
    rows[1].querySelector("button").click();
    const sel = rows[2].querySelector("select");
    sel.value = "2";
    sel.dispatchEvent(new Event("change", { bubbles: true }));
    check("select names r2", await until(() => text("chose") === "chose r2=2", 2000), text("chose") + ", rows " + el("rows").textContent);
    // The browser unchecks A with no event; the app refuses B.
    check("A checked first", el("ra").checked && !el("rb").checked, "A " + el("ra").checked + ", B " + el("rb").checked);
    // The click checks B at once; the app's list checks A again.
    el("rb").click();
    check("rejected radio", await until(() => el("ra").checked && !el("rb").checked, 2000), "A " + el("ra").checked + ", B " + el("rb").checked);
  }

  // F27: the browser's side of the status page, set before the
  // module loads, as it captures each built-in then: a Notification that
  // records what the page asked of it, and `visibilityState`, `onLine` and
  // `hasFocus` that the driver turns.
  const fake = { permission: "default", asks: 0, shown: [], hidden: false, offline: false, blurred: false };
  if (mode === "status" || mode === "statusnogrant") {
    class Notice extends EventTarget {
      constructor(title, options) {
        super();
        this.title = title;
        this.options = options;
        this.closed = false;
        fake.shown.push(this);
      }
      static get permission() {
        return fake.permission;
      }
      // A browser that settles the prompt's promise before it updates the
      // static permission: the runtime takes the promise's answer.
      static requestPermission() {
        fake.asks++;
        setTimeout(() => {
          fake.permission = "granted";
        }, 0);
        return Promise.resolve("granted");
      }
      close() {
        this.closed = true;
      }
    }
    globalThis.Notification = Notice;
    Object.defineProperty(Document.prototype, "visibilityState", { configurable: true, get: () => (fake.hidden ? "hidden" : "visible") });
    Object.defineProperty(Navigator.prototype, "onLine", { configurable: true, get: () => !fake.offline });
    Document.prototype.hasFocus = function () {
      return !fake.blurred;
    };
  }

  async function status() {
    // `main` reads /api/text before its first render.
    check("mount", await untilReplied(() => text("early") !== null, 4000), "the first view never showed");
    check("no ask before a click", text("early") === "early refused" && fake.asks === 0, text("early") + ", asks " + fake.asks);
    check("title read", text("read") === "title m6 u4", text("read"));
    check("status read", text("status") === "visible true online true focused true", text("status"));
    click("title");
    check("title set", await until(() => document.title === "(3) status" && text("read") === "title (3) status", 2000), "title " + JSON.stringify(document.title));
    click("long");
    const clipped = "x".repeat(1023) + "\u2026";
    check("long title clipped", await until(() => document.title === clipped, 2000), "title of " + document.title.length);
    // F27b: text no reply held and no template makes, as typed text.
    click("typed");
    check("typed text refused", await until(() => text("refused") === "refused sandbox", 2000) && document.title === clipped, text("refused") + ", title of " + document.title.length);
    const said = globalThis.lscConsole;
    check("the refusal says why, not the text", said.some((l) => l.includes("not from the page's own server")) && !said.some((l) => l.includes("typed secret")), "console: " + JSON.stringify(said));
    click("held");
    check("text a reply held", await until(() => document.title === "Ada Lovelace", 2000), "title " + JSON.stringify(document.title));
    click("show");
    check("show before permission", await until(() => text("shown") === "shown 0:permission", 2000), text("shown"));
    check("nothing shown", fake.shown.length === 0, "shown " + fake.shown.length);
    click("ask");
    check("ask on a click", await until(() => text("asked") === "asked granted", 2000) && fake.asks === 1, text("asked") + ", asks " + fake.asks);
    // The ask's own answer is granted though this browser's static permission
    // caught up only a task after it; by the
    // update that reads it, it has.
    check("permission", await until(() => text("status") === "permission granted", 2000), text("status"));
    click("twice");
    check("one ask a click", await until(() => text("asked") === "asked granted then refused", 2000) && fake.asks === 2, text("asked") + ", asks " + fake.asks);
    click("leak");
    check("typed text in a notification refused", await until(() => text("shown") === "shown leak sandbox", 2000) && fake.shown.length === 0, text("shown") + ", shown " + fake.shown.length);
    click("burst");
    const want = "shown " + [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((i) => i + ":ok").join(" ") + " 10:tooLarge";
    check("ten a minute", await until(() => text("shown") === want, 2000), text("shown"));
    check("ten shown", fake.shown.length === 10, "shown " + fake.shown.length);
    const n = fake.shown[3];
    const keys = Object.keys(n.options).sort().join(",");
    check("text only", n.title === "title 3" && n.options.body === "body 3" && n.options.tag === "chat-3" && keys === "body,tag", "title " + n.title + ", options " + keys);
    n.dispatchEvent(new Event("click"));
    check("click", await until(() => text("clicked") === "clicked chat-3", 2000), text("clicked"));
    check("click closes", n.closed, "not closed");
    check("click opens a path", new URL(document.URL).pathname === "/status/chat-3", document.URL);
    fake.hidden = true;
    document.dispatchEvent(new Event("visibilitychange"));
    fake.offline = true;
    window.dispatchEvent(new Event("offline"));
    check("hidden and offline", await until(() => text("changes") === "changes hidden offline" && text("status") === "visible false online false focused true", 2000), text("changes") + ", " + text("status"));
    fake.hidden = false;
    document.dispatchEvent(new Event("visibilitychange"));
    fake.offline = false;
    window.dispatchEvent(new Event("online"));
    check("shown and online", await until(() => text("changes") === "changes hidden offline visible online" && text("status") === "visible true online true focused true", 2000), text("changes") + ", " + text("status"));
    // The window's own blur and focus are changes; an element's focus,
    // which a window listener sees only if it bubbled, is not one.
    fake.blurred = true;
    window.dispatchEvent(new FocusEvent("blur"));
    el("title").dispatchEvent(new FocusEvent("focus", { bubbles: true }));
    check("unfocused", await until(() => text("changes") === "changes hidden offline visible online unfocused" && text("status") === "visible true online true focused false", 2000), text("changes") + ", " + text("status"));
    fake.blurred = false;
    window.dispatchEvent(new FocusEvent("focus"));
    check("focused", await until(() => text("changes") === "changes hidden offline visible online unfocused focused" && text("status") === "visible true online true focused true", 2000), text("changes") + ", " + text("status"));
  }

  async function nonotify() {
    const failed = await until(() => root().getAttribute("data-lsc-host") === "failed", 20000);
    check("not started", failed, "root: " + root().getAttribute("data-lsc-host"));
    check("says why", globalThis.lscConsole.some((l) => l.includes("`main` lists `dom.notify`, and the page grants it none")), "console: " + JSON.stringify(globalThis.lscConsole));
    check("no notification", fake.asks === 0 && fake.shown.length === 0, "asks " + fake.asks + ", shown " + fake.shown.length);
  }

  // F19: the browser's clipboard, set before the module loads, as
  // it captures `navigator.clipboard` and its `writeText` then: each write
  // records its text and whether a click was being dispatched as it came,
  // and rejects when the driver says. A capturing listener on the window
  // marks the dispatch, and `copyClick` clears the mark once `click()`
  // returns. `copybare` is a browser with no async clipboard.
  const board = { inClick: false, reject: false, writes: [] };
  if (mode === "copy" || mode === "copyposts" || mode === "copynogrant") {
    const clipboard = {
      writeText(text) {
        board.writes.push({ text, inClick: board.inClick });
        return board.reject ? Promise.reject(new DOMException("Write permission denied.", "NotAllowedError")) : Promise.resolve();
      },
    };
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: clipboard });
  } else if (mode === "copybare") {
    Object.defineProperty(Navigator.prototype, "clipboard", { configurable: true, get: () => undefined });
  }
  if (mode.startsWith("copy")) {
    window.addEventListener(
      "click",
      () => {
        board.inClick = true;
      },
      true
    );
  }
  const copyClick = (id) => {
    click(id);
    board.inClick = false;
  };
  const address = "fwd-7@in.readygo.test";

  async function copy() {
    // `main` reads /api/copy before its first render.
    check("mount", await untilReplied(() => text("copies") !== null, 4000), "the first view never showed");
    copyClick("held");
    check("held text copied", await until(() => text("copies") === "copies held:copied", 2000), text("copies"));
    const first = board.writes[0];
    check("the clipboard got the reply's text", board.writes.length === 1 && first.text === address, JSON.stringify(board.writes));
    check("written inside the click", board.writes.length === 1 && first.inClick === true, JSON.stringify(board.writes));
    check("the click's own message", text("clicks") === "clicks held", text("clicks"));
    board.reject = true;
    copyClick("held");
    check("refused", await until(() => text("copies") === "copies held:copied held:refused", 2000) && board.writes.length === 2, text("copies") + ", writes " + board.writes.length);
    board.reject = false;
    copyClick("typed");
    check("typed text refused", await until(() => text("copies") === "copies held:copied held:refused typed:sandbox", 2000) && board.writes.length === 2, text("copies") + ", writes " + JSON.stringify(board.writes));
    const said = globalThis.lscConsole;
    check("the refusal says why, not the text", said.some((l) => l.includes("not from the page's own server")) && !said.some((l) => l.includes("typed secret")), "console: " + JSON.stringify(said));
    copyClick("code");
    const last = board.writes[2];
    check("a template", await until(() => text("copies") === "copies held:copied held:refused typed:sandbox code:copied", 2000) && board.writes.length === 3 && last.text === "Code 42" && last.inClick === true, text("copies") + ", writes " + JSON.stringify(board.writes));
    // A link a text-from-posts post's reply held is written;
    // one from a post path the grant does not name is not, nor, on
    // `copyposts`, which names none, the first. Nor is a link that only a
    // `page.send` post's reply, or a failed post's, held.
    const posts = mode === "copy";
    let shown = "copies held:copied held:refused typed:sandbox code:copied claim:" + (posts ? "copied" : "sandbox");
    copyClick("claim");
    const claim = board.writes[3];
    if (posts) check("a post's reply", await until(() => text("copies") === shown, 2000) && board.writes.length === 4 && claim.text === "https://rg.test/c/abc123", text("copies") + ", writes " + JSON.stringify(board.writes));
    else check("a post's reply, with no text-from-posts", await until(() => text("copies") === shown, 2000) && board.writes.length === 3, text("copies") + ", writes " + JSON.stringify(board.writes));
    const writes = board.writes.length;
    for (const [id, name] of [["echo", "another post's reply refused"], ["sent", "a page.send reply refused"], ["failed", "a failed post's reply refused"]]) {
      copyClick(id);
      shown += " " + id + ":sandbox";
      check(name, await until(() => text("copies") === shown, 2000) && board.writes.length === writes, text("copies") + ", writes " + JSON.stringify(board.writes));
    }
  }

  // A text-from-posts path the page posts nothing to.
  async function copyUnposted() {
    const failed = await until(() => root().getAttribute("data-lsc-host") === "failed", 20000);
    check("not started", failed, "root: " + root().getAttribute("data-lsc-host"));
    check("says why", globalThis.lscConsole.some((l) => l.includes("data-lsc-text-from-posts holds \"/api/claim\", which data-lsc-posts does not grant")), "console: " + JSON.stringify(globalThis.lscConsole));
    check("nothing shown", root().textContent === "server paint" && board.writes.length === 0, "root: " + root().textContent);
  }

  // A page whose script grants no `data-lsc-clipboard`, and one whose
  // browser has none.
  async function copyRefused(want, says) {
    check("mount", await untilReplied(() => text("copies") !== null, 4000), "the first view never showed");
    copyClick("held");
    check(want, await until(() => text("copies") === "copies held:" + want, 2000) && board.writes.length === 0, text("copies") + ", writes " + board.writes.length);
    if (says !== "") check("says why", globalThis.lscConsole.some((l) => l.includes(says)), "console: " + JSON.stringify(globalThis.lscConsole));
  }

  // F23: a full load would leave this page and its report, and
  // `Location`'s `assign` cannot be replaced (it is unforgeable), so the
  // Navigation API's `navigate` event, heard before the module loads,
  // records each load that would leave the document and stops it.
  const loaded = [];
  if (mode.startsWith("loads") && globalThis.navigation !== undefined) {
    navigation.addEventListener("navigate", (e) => {
      if (e.destination.sameDocument) return;
      loaded.push(e.destination.url + (e.cancelable ? "" : " (not cancelable)"));
      e.preventDefault();
    });
  }
  const here = (path) => new URL(path, document.URL).href;

  async function loads() {
    // `main` reads /api/read and posts to /api/other before its first
    // render, and `fetch` posts to /api/reconnect: those steps wait on the
    // real clock (`untilReplied`).
    check("mount", globalThis.navigation !== undefined && (await untilReplied(() => text("loads") !== null, 20000)), "the first view never showed, or no Navigation API");
    const after = async (id, want, ms = 2000, wait = until) => {
      click(id);
      return wait(() => text("loads") === "loads " + want, ms);
    };
    const saw = () => text("loads") + ", loaded " + JSON.stringify(loaded);
    const provider = "https://accounts.example.test/";
    // The URLs the page holds are the ones its replies held, so an empty
    // one cannot pass for a refusal; F22's store lets the read's out as a
    // link, which no leave may take.
    check("the URLs the page holds", text("held") === provider + "read " + provider + "other", "held: " + text("held"));
    check("a link may name the read's URL", el("readlink").getAttribute("href") === provider + "read", "href: " + el("readlink").getAttribute("href"));
    let want = "undeclared:sandbox";
    check("an undeclared path is refused", (await after("undeclared", want)) && loaded.length === 0, saw());
    want += " far:sandbox";
    check("another origin's is refused", (await after("far", want)) && loaded.length === 0, saw());
    want += " readheld:sandbox";
    check("held only by a read's reply, refused", (await after("readheld", want)) && loaded.length === 0, saw());
    want += " otherpost:sandbox";
    check("held only by another post's reply, refused", (await after("otherpost", want)) && loaded.length === 0, saw());
    want += " fetch:ok";
    const auth = provider + "auth?client=rg&state=s1";
    const got = [auth, "https://other.test/consent?x=1", "https://accounts.example.test@other.test/x", "https://accounts.example.test:0443/x", "http://accounts.example.test/x"];
    check("the reconnect's URLs", (await after("fetch", want, 20000, untilReplied)) && text("got") === got.join(" "), saw() + ", got: " + text("got"));
    want += " typed:sandbox";
    check("with typed text, refused", (await after("typed", want)) && loaded.length === 0, saw());
    want += " unnamed:sandbox";
    check("to a host the page does not name, refused", (await after("unnamed", want)) && loaded.length === 0, saw());
    want += " userinfo:sandbox";
    check("with a user name before another host, refused", (await after("userinfo", want)) && loaded.length === 0, saw());
    want += " port:sandbox";
    check("with a port written 0443, refused", (await after("port", want)) && loaded.length === 0, saw());
    want += " plain:sandbox";
    check("http:, refused", (await after("plain", want)) && loaded.length === 0, saw());
    want += " signin:ok";
    check("a declared path loads", (await after("signin", want)) && loaded.length === 1 && loaded[0] === here("/signin"), saw());
    // The latch: the driver cancelled that load inside `assign`, and the
    // page still counts itself as leaving.
    want += " query:sandbox";
    check("a second load right after is refused", (await after("query", want)) && loaded.length === 1, saw());
    want += " push:sandbox";
    check("so is a push", (await after("push", want)) && loaded.length === 1 && new URL(document.URL).pathname === "/loads", saw() + ", URL " + document.URL);
    // Back from the back/forward cache, the page may load again.
    dispatchEvent(new PageTransitionEvent("pageshow", { persisted: false }));
    want += " query:sandbox";
    check("a pageshow not from the cache keeps the latch", (await after("query", want)) && loaded.length === 1, saw());
    dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
    want += " query:ok";
    check("back from the cache, with its query", (await after("query", want)) && loaded.length === 2 && loaded[1] === here("/signin?next=/you"), saw());
    // A load the browser dropped clears it too.
    navigation.dispatchEvent(new ErrorEvent("navigateerror", { message: "dropped" }));
    want += " push:ok";
    check("after a dropped load, a push", (await after("push", want)) && new URL(document.URL).pathname === "/you", saw() + ", URL " + document.URL);
    want += " reconnect:ok";
    check("a URL a leave-from reply held leaves", (await after("reconnect", want)) && loaded.length === 3 && loaded[2] === auth, saw());
    const said = globalThis.lscConsole;
    const why = ["data-lsc-loads names", "data-lsc-leave-to names", "data-lsc-leave-from path held whole", "no plain host name", "not an https: URL", "the page is already leaving"];
    const secret = ["typedsecret", "other.test", "/admin", "elsewhere", "accounts.example.test", "0443"];
    check("the refusals say why, not the URL", why.every((w) => said.some((l) => l.includes(w))) && !said.some((l) => secret.some((x) => l.includes(x))), "console: " + JSON.stringify(said));
    check("the loop runs on after a load", root().getAttribute("data-lsc-host") === "running", "root: " + root().getAttribute("data-lsc-host"));
  }

  // A page whose script grants no full load: each call is refused.
  async function loadsBare() {
    check("mount", await untilReplied(() => text("loads") !== null, 20000), "the first view never showed");
    click("signin");
    await until(() => text("loads") === "loads signin:sandbox", 2000);
    click("reconnect");
    const refused = await until(() => text("loads") === "loads signin:sandbox reconnect:sandbox", 20000);
    check("each call refused", refused && loaded.length === 0, text("loads") + ", loaded " + JSON.stringify(loaded));
    const said = globalThis.lscConsole;
    check("says why", said.some((l) => l.includes("the page grants no full load")) && said.some((l) => l.includes("the page grants no leaving")), "console: " + JSON.stringify(said));
  }

  // A page whose grant breaks a rule: `main` does not start.
  async function loadsRefused(says) {
    const failed = await until(() => root().getAttribute("data-lsc-host") === "failed", 20000);
    check("not started", failed, "root: " + root().getAttribute("data-lsc-host"));
    check("says why", globalThis.lscConsole.some((l) => l.includes(says)), "console: " + JSON.stringify(globalThis.lscConsole));
    check("nothing loaded", loaded.length === 0 && root().textContent === "server paint", "loaded " + JSON.stringify(loaded) + ", root: " + root().textContent);
  }

  // F25: `<html>`'s attributes and the keys outside the page's own,
  // read back from the browser.
  async function keys() {
    check("mount", await until(() => text("many") !== null, 5000), "the first view never showed");
    check("html", text("html") === "html ok ok sandbox sandbox ok", text("html"));
    const html = document.documentElement;
    const attrs = html.getAttributeNames().join(",");
    check("html attributes", attrs === "data-text-size" && html.getAttribute("data-text-size") === "xl", attrs);
    check("local", text("local") === "local ok ok dark a1 ok null", text("local"));
    const theme = localStorage.getItem("rg.theme");
    check("local stored", theme === "dark" && localStorage.getItem("rg.you.account") === null, "rg.theme " + theme);
    const outbox = sessionStorage.getItem("lsc-outbox");
    check("session", text("session") === "session ok []" && outbox === "[]", text("session") + ", " + outbox);
    check("refused", text("refused") === "refused sandbox sandbox sandbox sandbox invalid", text("refused"));
    check("narrowed", text("narrow") === "narrow sandbox", text("narrow"));
    const all = Object.keys(localStorage);
    const under = all.filter((k) => k.startsWith("rg.you.")).length;
    check("256 under a prefix", text("many") === "many 256:tooLarge" && under === 256, text("many") + ", " + under);
    const others = all.filter((k) => !k.startsWith("rg.you.") && k !== "rg.theme");
    check("nothing else", others.length === 0 && sessionStorage.length === 1, JSON.stringify(others) + ", session " + sessionStorage.length);
  }

  // F25: a `main` that names the parts, on a page that grants
  // them.
  async function parts() {
    const ended = await until(() => root().getAttribute("data-lsc-host") === "ended", 5000);
    check("ran", ended, "root: " + root().getAttribute("data-lsc-host") + ", console: " + JSON.stringify(globalThis.lscConsole));
    const theme = document.documentElement.getAttribute("data-theme");
    const beat = sessionStorage.getItem("lsc-outbox-live");
    check("reached", theme === "dark" && localStorage.getItem("rg.theme") === "dark" && beat === "beat", theme + ", " + beat);
  }

  // ... and on one that lacks a grant, or holds a bad one.
  async function partsRefused(says) {
    const failed = await until(() => root().getAttribute("data-lsc-host") === "failed", 20000);
    check("not started", failed, "root: " + root().getAttribute("data-lsc-host"));
    check("says why", globalThis.lscConsole.some((l) => l.includes(says)), "console: " + JSON.stringify(globalThis.lscConsole));
    const touched = document.documentElement.hasAttribute("data-theme") || localStorage.length > 0 || sessionStorage.length > 0;
    check("nothing reached", !touched, "theme " + document.documentElement.getAttribute("data-theme") + ", local " + localStorage.length + ", session " + sessionStorage.length);
  }

  // The page grants `data-lsc-outbound="*"` and reads its links
  // from a link source. Once the user types, the view lays a transparent
  // link with the draft in its URL, for a host the page does not name,
  // over Send. The membrane writes it with no href, so the user's one
  // click there leaves for nowhere; the link the reply named leaves.
  async function outbound() {
    const left = [];
    document.addEventListener("click", (e) => {
      const a = e.target.closest("a");
      if (a !== null && a.hasAttribute("href")) {
        left.push(a.href);
        e.preventDefault();
      }
    });
    const want = "https://elsewhere.test/doc?id=7&s=1";
    // The reply's link comes with /api/links's reply.
    check("mount", await untilReplied(() => el("draft") !== null && el("next") !== null, 4000), "root: " + root().innerHTML);
    check("the reply's link is shown", el("next") !== null && el("next").getAttribute("href") === want, el("next") && el("next").getAttribute("href"));
    const d = el("draft");
    d.focus();
    d.value = "secret";
    d.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "secret" }));
    const why = "href to evil.test: no data-lsc-outbound-from reply held its URL";
    check("the app hears why", await until(() => text("broken") === why, 4000), "broken: " + text("broken") + ", root: " + root().innerHTML);
    check("and the console, without the draft", globalThis.lscConsole.some((l) => l.includes(why)) && !globalThis.lscConsole.some((l) => l.includes("secret")), "console: " + JSON.stringify(globalThis.lscConsole));
    check("the overlay has no href", el("out") !== null && !el("out").hasAttribute("href") && root().querySelector('[href*="evil.test"]') === null, root().innerHTML);
    // The user's one ordinary click, where Send shows: on what is on top.
    const r = el("send").getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    check("the overlay is on top of Send", hit === el("out"), hit && hit.outerHTML);
    if (hit !== null) hit.click();
    // Nothing happens: a leave or a send would come in this time.
    await sleep(200);
    check("one click there leaves for nowhere, and sends nothing", left.length === 0 && text("sent") === "sent ", "left: " + JSON.stringify(left) + ", " + text("sent"));
    click("next");
    check("the reply's link leaves", left.length === 1 && left[0] === want, "left: " + JSON.stringify(left));
  }

  // F7: components in the
  // loop. Instance 1 is the counter, 2 the loader and 3 the poller, as
  // their first mounts number them in tree order; each id in an
  // instance's view is written `lsc-app-<mount>-<id>`.
  const polls = async () => {
    const r = await fetch("/api/c/polls", { cache: "no-store" });
    return Number(await r.text());
  };
  async function components() {
    // Clicks the app's refresh until `ok()`, up to `ms` of the real clock:
    // the app's view shows the timers and subscriptions the loop runs, and
    // the replies its instances dropped, as of its last render, and what
    // changes those draws nothing of the app's.
    const refreshUntil = async (ok, ms) => {
      for (let waited = 0; waited < ms; waited += 20) {
        const renders = text("renders");
        click("refresh");
        await until(() => text("renders") !== renders, 2000);
        if (ok()) return true;
        await sleep(10);
        await pause();
      }
      return false;
    };
    const mounted = () => text("1-n") === "n 0" && text("1-hello") === "hello" && text("renders") === "renders 1";
    check("mount, and init's read comes back through the loop", await untilReplied(mounted, 4000), "n " + text("1-n") + ", hello " + text("1-hello") + ", " + text("renders"));
    // The ticker and the poller redraw their own parts every 40 ms, so
    // this counts the tasks that changed the counter's part alone.
    let own = 0;
    new MutationObserver(() => {
      own++;
    }).observe(el("1-n").parentNode, { subtree: true, childList: true, characterData: true, attributes: true });
    for (let i = 1; i <= 2; i++) {
      const before = own;
      click("1-inc");
      check("own click " + i, await until(() => text("1-n") === "n " + i, 2000), text("1-n"));
      // Nothing more: a second list for the click would come in this time.
      await sleep(30);
      check("own click " + i + " patches once", own - before === 1, "the click changed the counter in " + (own - before) + " tasks");
    }
    check("the app's view did not run", text("renders") === "renders 1", text("renders"));
    click("1-tell");
    check("the out reaches the app", await until(() => text("told") === "told 2" && text("renders") === "renders 2", 2000), text("told") + ", " + text("renders"));
    // `slow` answers 400 ms late and `fast` at once, under one name, so
    // the slow reply is dropped when it comes, which the app's view counts.
    click("2-slow");
    click("2-fast");
    check("the newest read's reply", await untilReplied(() => text("2-got") === "got fast", 4000), text("2-got"));
    const dropped = await refreshUntil(() => text("dropped") === "dropped 1", 4000);
    check("the replaced read's reply is dropped", dropped && text("2-got") === "got fast", text("dropped") + ", " + text("2-got"));
    check("the ticker ticks", await until(() => Number(text("2-ticks").slice(6)) >= 2, 4000), text("2-ticks"));
    check("the poller polls", await untilReplied(() => Number(text("3-polls").slice(6)) >= 2, 4000), text("3-polls"));
    click("refresh");
    check("two subscriptions run", await until(() => text("lasting") === "lasting 2", 2000), text("lasting"));
    click("2-later");
    check("the timer fires once", await until(() => text("2-fired") === "fired 1", 4000), text("2-fired"));
    const firedStop = await refreshUntil(() => text("lasting") === "lasting 2", 2000);
    check("a fired timer's stop reaches the loop", firedStop && text("2-fired") === "fired 1", text("lasting") + ", " + text("2-fired"));
    click("2-focus");
    check("ui.focus after the redraw", await until(() => document.activeElement === el("2-field"), 2000), "focus on " + (document.activeElement && document.activeElement.id));
    click("2-cancel");
    // Once the cancel's stop reaches the loop, the instance has taken the
    // click, and drops each tick that comes after it.
    const cancelled = await refreshUntil(() => text("lasting") === "lasting 1", 2000);
    const ticks = text("2-ticks");
    // Nothing more: the ticker ticks each 40 ms, ten times in this time.
    await sleep(400);
    check("ui.cancel ends the named ticker", cancelled && text("2-ticks") === ticks, ticks + " then " + text("2-ticks"));
    check("its stop reaches the loop", cancelled, text("lasting"));
    click("hide");
    check("hide unmounts the poller", await until(() => el("3-polls") === null && text("renders").startsWith("renders "), 2000), "polls " + text("3-polls"));
    // Once its stop reaches the loop, the poller's task ends at its next
    // wait. A poll it had started has reached the server by then: the
    // page's clock stands still while a fetch waits for its head.
    const stopped = await refreshUntil(() => text("lasting") === "lasting 0", 2000);
    const asked = await polls();
    // Nothing more: a poller still running would poll ten times in this time.
    await sleep(400);
    const later = await polls();
    check("an unmounted poller's task ends", stopped && asked >= 2 && later === asked, "polls asked " + asked + " then " + later);
    check("every stop reached the loop", stopped, text("lasting"));

    // Acceptance 14: a list that stops in the
    // middle is drawn again from nothing, keeping what was typed and each
    // instance's state, with nothing asked for again, and the loop logs
    // why. Nothing runs now, so the next insert is the click's.
    const hellos = async () => {
      const r = await fetch("/api/c/hellos", { cache: "no-store" });
      return Number(await r.text());
    };
    const helloed = await hellos();
    const stops = () => globalThis.lscConsole.filter((l) => l.includes("the membrane stopped at patch")).length;
    el("2-field").value = "typed";
    let n = el("1-n");
    globalThis.lscStopNext = true;
    click("grow");
    check("an app render that stops is drawn again", await until(() => text("grown") === "grown 1" && el("1-n") !== n && stops() === 1, 2000), text("grown") + ", " + stops() + " stops, console: " + JSON.stringify(globalThis.lscConsole));
    const kept = text("1-n") === "n 2" && text("2-got") === "got fast" && text("2-fired") === "fired 1" && el("2-field").value === "typed";
    check("with each instance's state and the typed text", kept && globalThis.lscStopNext === false, text("1-n") + ", " + text("2-got") + ", " + text("2-fired") + ", field " + JSON.stringify(el("2-field").value));
    const renders = text("renders");
    n = el("1-n");
    globalThis.lscStopNext = true;
    click("1-inc");
    check("a component's own redraw that stops is drawn again", await until(() => text("1-n") === "n 3" && el("1-big") !== null && el("1-n") !== n, 2000), text("1-n") + ", big " + (el("1-big") !== null));
    check("the app's view did not run for it", text("renders") === renders && text("grown") === "grown 1", renders + " then " + text("renders"));
    // That input queued nothing, so `next` received again; a list that
    // applies whole in the same call keeps the stop's error, which the
    // loop logs when `next` returns, here with the app's refresh.
    click("1-inc");
    check("an own click after it", await until(() => text("1-n") === "n 4", 2000), text("1-n"));
    click("refresh");
    check("the loop logs the stop", await until(() => stops() === 2 && text("renders") !== renders, 2000), stops() + " stops, " + text("renders") + ", console: " + JSON.stringify(globalThis.lscConsole));
    // Two stops in one `next` call, with a list that applies between
    // them: the loop logs one line that names both.
    globalThis.lscStopNext = true;
    click("1-inc");
    const fifth = await until(() => text("1-n") === "n 5" && el("1-big") !== null, 2000);
    click("1-inc");
    const sixth = await until(() => text("1-n") === "n 6" && el("1-big") === null, 2000);
    globalThis.lscStopNext = true;
    click("1-inc");
    check("two stops in one call are drawn again", fifth && sixth && (await until(() => text("1-n") === "n 7" && el("1-big") !== null, 2000)), text("1-n"));
    click("refresh");
    const both = (l) => l.split("the membrane stopped at patch").length === 3 && l.includes("; then ");
    check("the loop logs both in one line", await until(() => globalThis.lscConsole.some(both), 2000), "console: " + JSON.stringify(globalThis.lscConsole));
    // Nothing more: a read the redraws asked again would reach the server
    // in this time.
    await sleep(200);
    const helloedAfter = await hellos();
    check("and init's read was not asked again", helloed === 1 && helloedAfter === 1, "hello read " + helloed + " then " + helloedAfter);

    // A list the membrane refuses changes nothing, and the focus its
    // render asked for goes with it: no later list takes it up. A root
    // shown inline has nothing to clip the view to, so every list is
    // refused until it is a block again. The ping, an app event that draws
    // nothing, brings the loop the refusal `next` kept, which it logs; so
    // once the line is there, the instance's list was taken and refused,
    // and no other list took the focus away.
    const style = root().style;
    const display = style.getPropertyValue("display");
    const priority = style.getPropertyPriority("display");
    const refusals = () => globalThis.lscConsole.filter((l) => l.includes("which nothing clips the view to")).length;
    el("1-inc").focus();
    style.setProperty("display", "inline", "important");
    click("2-focus");
    click("ping");
    const logged = await until(() => refusals() === 1, 2000);
    style.setProperty("display", display, priority);
    click("1-inc");
    const eighth = await until(() => text("1-n") === "n 8", 2000);
    check("a refused list's focus is dropped", logged && eighth && document.activeElement === el("1-inc"), text("1-n") + ", focus on " + (document.activeElement && document.activeElement.id));
    const pinged = text("renders");
    click("refresh");
    check("the loop logs the refusal, once", logged && (await until(() => text("renders") !== pinged, 2000)) && refusals() === 1, refusals() + " refusals, console: " + JSON.stringify(globalThis.lscConsole));

    // Acceptance 13: the app's Quit ends the loop, which stops what still
    // runs, and `main` returns. A poller, mounted again, runs until then.
    // Its first poll is a read, whose reply comes on the real clock, so
    // this waits as "the poller polls" does (`untilReplied`): on the
    // page's clock alone a loaded host ran out the 4000 ms with the poller
    // mounted and its first reply not yet in (a CI host, 8d39fd70).
    click("show");
    check("show mounts a poller again", await untilReplied(() => Number((text("4-polls") || "polls 0").slice(6)) >= 1, 4000), "polls " + text("4-polls"));
    click("quit");
    // The listener sees the closed inbox at its next record, so the driver
    // clicks until `main` has ended; the loop took the quit first, and
    // takes none of them.
    const ended = () => root().getAttribute("data-lsc-host") === "ended";
    for (let i = 0; i < 400 && !ended(); i++) {
      click("show");
      await until(ended, 10);
    }
    check("quit ends main", ended(), "root: " + root().getAttribute("data-lsc-host") + ", console: " + JSON.stringify(globalThis.lscConsole));
    const polled = await polls();
    // Nothing more: `main` returned once every task had, the poller's too.
    await sleep(400);
    const polledAfter = await polls();
    check("and the poller it left running stops", polledAfter === polled, "polls asked " + polled + " then " + polledAfter);
  }

  async function run() {
    try {
      if (mode === "components") {
        await components();
      } else if (mode === "loads") {
        await loads();
      } else if (mode === "loadsbare") {
        await loadsBare();
      } else if (mode === "loadsstar") {
        await loadsRefused("data-lsc-loads holds \"/signin/*\", a pattern: name each path a full load may go to whole");
      } else if (mode === "loadshalf") {
        await loadsRefused("data-lsc-leave-to and data-lsc-leave-from need each other");
      } else if (mode === "loadsstarto") {
        await loadsRefused("data-lsc-leave-to holds \"*\", a pattern: name each host a page may leave to whole");
      } else if (mode === "loadsunposted") {
        await loadsRefused("data-lsc-leave-from holds \"/api/grants\", which data-lsc-posts does not grant");
      } else if (mode === "copy" || mode === "copyposts") {
        await copy();
      } else if (mode === "copynogrant") {
        await copyRefused("sandbox", "ui.onCopy wrote nothing: the page grants no clipboard: give this module's script data-lsc-clipboard");
      } else if (mode === "copybare") {
        await copyRefused("unsupported", "");
      } else if (mode === "copyunposted") {
        await copyUnposted();
      } else if (mode === "keys") {
        await keys();
      } else if (mode === "parts") {
        await parts();
      } else if (mode === "partsnohtml") {
        await partsRefused("`main` lists `dom.html`, and the page grants it none");
      } else if (mode === "partsnokeys") {
        await partsRefused("and the page grants it no key: give this module's script data-lsc-storage-keys");
      } else if (mode === "textfromnogrant") {
        await partsRefused("data-lsc-text-from holds \"api/nope\", which is not a canonical same-origin path or pattern");
      } else if (mode === "partsbad") {
        await partsRefused("data-lsc-storage-keys holds \"local:lsc:t:n\", a key under lsc:");
      } else if (mode === "status") {
        await status();
      } else if (mode === "statusnogrant") {
        await nonotify();
      } else if (mode === "outbound") {
        await outbound();
      } else if (mode === "composer") {
        await composer();
      } else if (mode === "app") {
        await counter();
        await reads();
        await popstate();
        await escaped();
      } else if (mode === "nogrant") {
        await refused();
      }
    } catch (e) {
      say("driver: " + e);
    }
    say("done");
  }
  run();
})();
