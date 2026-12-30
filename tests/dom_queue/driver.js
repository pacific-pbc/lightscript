// Plays the user and the browser's `onLine` for tests/dom_queue.rs
// a classic script of the page's own, which runs before
// the module. Each check writes one line to `#report`, `<name>: ok` or
// `<name>: <what went wrong>`, and the last line is `done`.
(() => {
  const mode = globalThis.lscTestMode;
  const report = document.getElementById("report");
  // The reload and owner modes load the page twice in one run: the lines
  // so far, and which load this is, live in sessionStorage across the
  // reload (outside the page's own `lsc:` keys).
  const lines = JSON.parse(sessionStorage.getItem("driver-lines") || "[]");
  const phase = Number(sessionStorage.getItem("driver-phase") || "1");
  const say = (line) => {
    lines.push(line);
    sessionStorage.setItem("driver-lines", JSON.stringify(lines));
    report.textContent = lines.join("\n");
  };
  report.textContent = lines.join("\n");
  const reloadAs = async (become) => {
    if (become !== "") await fetch("/api/become/" + become, { cache: "no-store" });
    sessionStorage.setItem("driver-phase", String(phase + 1));
    location.reload();
  };
  const check = (name, ok, what) => say(name + ": " + (ok ? "ok" : what));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const el = (id) => document.getElementById("lsc-app-" + id);
  const text = (id) => (el(id) === null ? null : el(id).textContent);
  // A reply's body comes on the real clock (tests/dom_app/driver.js,
  // `untilReplied`): each round lets the page's clock run 10 ms, then waits
  // 20 ms of the real clock on `/pause`.
  const pause = () => fetch("/pause", { cache: "no-store" }).then((r) => r.text());
  const untilReplied = async (ok, ms) => {
    for (let waited = 0; waited < ms; waited += 20) {
      if (ok()) return true;
      await sleep(10);
      await pause();
    }
    return ok();
  };
  // The keys the server took, in order, as `/api/sends` lists them.
  const sends = () => fetch("/api/sends", { cache: "no-store" }).then((r) => r.text());
  // The queue as the page's storage keeps it: the `lsc:q:<key>` value
  // (`sends` unless named) in IndexedDB's `lsc-storage` ("" when there is
  // none yet). The driver never makes the database: it opens it only once
  // the page has.
  const readSaved = async (key = "sends") => {
    const dbs = await indexedDB.databases();
    if (!dbs.some((d) => d.name === "lsc-storage")) return "";
    return new Promise((ok) => {
      const open = indexedDB.open("lsc-storage");
      open.onerror = () => ok("");
      open.onsuccess = () => {
        const db = open.result;
        if (!db.objectStoreNames.contains("kv")) {
          db.close();
          return ok("");
        }
        const get = db.transaction("kv").objectStore("kv").get("lsc:q:" + key);
        get.onsuccess = () => {
          db.close();
          ok(typeof get.result === "string" ? get.result : "");
        };
        get.onerror = () => {
          db.close();
          ok("");
        };
      };
    });
  };
  // Whether the saved queue (under `key`) comes to pass `ok` within 4 s,
  // and the last value read.
  const savedUntil = async (ok, key = "sends") => {
    let last = "";
    for (let waited = 0; waited < 4000; waited += 20) {
      last = await readSaved(key);
      if (ok(last)) return [true, last];
      await sleep(10);
      await pause();
    }
    return [false, last];
  };
  const checkSaved = async (name, ok, key = "sends") => {
    const [passed, last] = await savedUntil(ok, key);
    check(name, passed, "saved: " + last);
  };

  // The browser's `onLine`, which the driver turns; set before the module
  // loads, as the runtime captures each built-in then.
  const twoLoads = mode === "reload" || mode === "owner" || mode === "nobody";
  const fake = { offline: mode === "offline" || mode === "race" || mode === "blocked" || mode === "saves" || mode === "held" || (twoLoads && phase === 1) };

  // `blocked`: another tab of the site holds `lsc-storage` open and never
  // lets go, while a delete of it waits behind that connection.
  // The open and the delete are asked for here, in one turn, before the
  // module runs, so the page's own open queues behind the delete, which
  // the held connection blocks for good: IndexedDB never answers it
  // (no `success`, `error` or `blocked`). The connection has no
  // `versionchange` handler, so it stays open.
  if (mode === "blocked") {
    const held = indexedDB.open("lsc-storage", 1);
    held.onupgradeneeded = () => {
      for (const name of ["kv", "sizes", "moved"]) held.result.createObjectStore(name);
    };
    globalThis.lscHeld = held;
    globalThis.lscDelete = indexedDB.deleteDatabase("lsc-storage");
  }
  Object.defineProperty(Navigator.prototype, "onLine", { configurable: true, get: () => !fake.offline });
  const goOnline = () => {
    fake.offline = false;
    window.dispatchEvent(new Event("online"));
  };

  async function offline() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    el("send").click();
    check("waiting at once", await untilReplied(() => text("waiting") === "waiting k1", 4000), text("waiting"));
    el("send").click();
    check("two waiting", await untilReplied(() => text("waiting") === "waiting k1 k2", 4000), text("waiting"));
    check("nothing sent offline", (await sends()) === "", "server took: " + (await sends()));
    await checkSaved("saved", (v) => v.includes('"k1"') && v.includes('"k2"'));
    goOnline();
    check("drained", await untilReplied(() => text("sent") === "sent k1 k2" && text("waiting") === "waiting", 4000), text("sent") + ", " + text("waiting"));
    check("each sent once, in order, under its key", (await sends()) === "k1 k2", "server took: " + (await sends()));
    check("online", text("online") === "online", text("online"));
    check("nothing failed", text("failed") === "failed", text("failed"));
  }

  // The first load: one send queued offline, left waiting when the page
  // goes.
  async function reloadOffline() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    el("send").click();
    check("waiting", await untilReplied(() => text("waiting") === "waiting k1", 4000), text("waiting"));
    await checkSaved("saved", (v) => v.includes('"k1"'));
  }

  // The second load, online: the send the first left goes once, read back
  // from the page's storage.
  async function reloadOnline() {
    check("resumed and sent", await untilReplied(() => text("sent") === "sent k1" && text("waiting") === "waiting", 4000), text("sent") + ", " + text("waiting"));
    check("sent once after the reload", (await sends()) === "k1", "server took: " + (await sends()));
  }

  // Online from the start: one send, which the server answers as the
  // mode says (`/page/<mode>`, tests/dom_queue.rs).
  async function answered(sent, failed, took) {
    check("mount", await untilReplied(() => text("online") === "online", 4000), "online: " + text("online"));
    el("send").click();
    check("settled", await untilReplied(() => text("sent") === sent && text("failed") === failed && text("waiting") === "waiting", 8000), text("sent") + ", " + text("failed") + ", " + text("waiting"));
    check("what the server took", (await sends()) === took, "server took: " + (await sends()));
  }

  // Two loads: alice queues a send offline; then bob, online, loads the
  // page: alice's queue is dropped, said, and never posted.
  async function ownerA() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    el("send").click();
    check("waiting", await untilReplied(() => text("waiting") === "waiting k1", 4000), text("waiting"));
    await checkSaved("saved under alice", (v) => v.includes('"alice"') && v.includes('"k1"'));
  }

  async function ownerB() {
    check("dropped and said", await untilReplied(() => text("note") === "dropped 1 of another account", 4000), "note: " + text("note"));
    check("nothing waits for bob", text("waiting") === "waiting" && text("sent") === "sent", text("waiting") + ", " + text("sent"));
    await checkSaved("alice's queue gone from storage", (v) => !v.includes('"alice"'));
    check("nothing posted under bob", (await sends()) === "", "server took: " + (await sends()));
  }

  // The second load of `nobody`: `/api/me` does not answer, so the page
  // loads, saves and sends nothing, and alice's queue stays in storage.
  async function nobody() {
    check("says it is not signed in", await untilReplied(() => text("note") === "not signed in: nothing is sent", 4000), "note: " + text("note"));
    el("send").click();
    await untilReplied(() => false, 400);
    check("nothing queued", text("waiting") === "waiting", text("waiting"));
    await checkSaved("alice's queue still in storage", (v) => v.includes('"alice"') && v.includes('"k1"'));
    check("nothing posted", (await sends()) === "", "server took: " + (await sends()));
  }

  // Two copies of the queue, read at once, each queue a send and save
  // together (the page's race button): storage keeps both, and both go
  // once online.
  async function race() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    el("race").click();
    await checkSaved("both saves kept", (v) => v.includes('"r1"') && v.includes('"r2"'));
    const both = () => text("waiting") === "waiting r1 r2" || text("waiting") === "waiting r2 r1";
    check("both waiting", await untilReplied(both, 4000), text("waiting"));
    goOnline();
    const sentBoth = () => (text("sent") === "sent r1 r2" || text("sent") === "sent r2 r1") && text("waiting") === "waiting";
    check("drained", await untilReplied(sentBoth, 4000), text("sent") + ", " + text("waiting"));
    const took = (await sends()).split(" ").sort().join(" ");
    check("each sent once", took === "r1 r2", "server took: " + took);
    check("nothing logged", globalThis.lscConsole.length === 0, globalThis.lscConsole.join(" | "));
  }

  // `blocked`: the page's storage never answers its open. The page's
  // first load gives up at its 5 s deadline (of the page's clock), says
  // why, and the screen takes events: 70 clicks, more than its inbox
  // holds, then a change to online that it shows.
  async function blocked() {
    const said = () => (text("note") || "").startsWith("not loaded: storage.get sends: IndexedDB did not open lsc-storage in 5 s");
    let gave = false;
    for (let round = 0; round < 60 && !gave; round += 1) {
      gave = said();
      if (!gave) {
        await sleep(200);
        await pause();
      }
    }
    check("gave up and said why", gave, "note: " + text("note"));
    const lines = globalThis.lscConsole.filter((l) => l.includes("did not open lsc-storage"));
    check("one console line", lines.length === 1, globalThis.lscConsole.join(" | "));
    for (let n = 0; n < 70; n += 1) el("send").click();
    goOnline();
    check("takes events", await untilReplied(() => text("online") === "online", 4000), "online: " + text("online"));
    check("nothing queued or sent", text("waiting") === "waiting" && (await sends()) === "", text("waiting") + ", server took: " + (await sends()));
  }

  // Waits, up to `rounds` of 200 ms of the page's clock, for `ok`. Each
  // round also waits 20 ms of the real clock on `/pause`, and IndexedDB
  // runs on the real clock: a busy host (all the browser suites at once)
  // needs many rounds for a few IndexedDB writes, so the counts below are
  // generous, and a passing wait ends at its first good round.
  const within = async (ok, rounds) => {
    for (let round = 0; round < rounds; round += 1) {
      if (ok()) return true;
      await sleep(200);
      await pause();
    }
    return ok();
  };

  // `saves`: `saveQueue`'s rounds after the first (the page's saves
  // button, `playSaves`). A page that ignores what its first save gave
  // back saves again and keeps both sends; a queue that did not come from
  // storage reads it first and keeps what it holds; a store where another
  // page saves before each write gives up after 8 rounds. Then all three
  // sends go once online.
  async function saves() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    el("saves").click();
    const note = () => text("note") || "";
    check("played", await within(() => note().startsWith("saves:"), 1000), "note: " + note());
    const part = (name) => {
      const at = note().split("; ").find((p) => p.startsWith(name + " ") || p.startsWith("saves: " + name + " "));
      return at === undefined ? "" : at.slice(at.indexOf(name + " ") + name.length + 1);
    };
    const sorted = (keys) => keys.split(" ").sort().join(" ");
    check("first save", part("first") === "i1", note());
    check("a save that ignored the first keeps both", sorted(part("ignored")) === "i1 i2", note());
    check("a queue not read from storage keeps what it holds", sorted(part("unread")) === "i1 i2 n1", note());
    const lost = "queue error: the queue was not saved: other pages of this site saved it 8 times while this one merged";
    check("losing every round is a QueueError", part("busy") === lost && part("tries") === "8", note());
    check("a load that drops another owner's queue keeps this owner's save made in between", part("swap") === "1 s1", note());
    await checkSaved("and storage keeps that save, not the other owner's", (v) => v.includes('"s1"') && !v.includes('"bob"') && !v.includes('"b1"'), "swap");
    await checkSaved("all three saved", (v) => v.includes('"i1"') && v.includes('"i2"') && v.includes('"n1"'));
    goOnline();
    const sentAll = () => sorted((text("sent") || "").replace(/^sent ?/, "")) === "i1 i2 n1" && text("waiting") === "waiting";
    check("drained", await untilReplied(sentAll, 4000), text("sent") + ", " + text("waiting"));
    const took = sorted(await sends());
    check("each sent once", took === "i1 i2 n1", "server took: " + took);
    check("nothing logged", globalThis.lscConsole.length === 0, globalThis.lscConsole.join(" | "));
  }

  // `held`: another tab of the site holds a read-write transaction on
  // the page's stores for as long as the driver says, as a page whose
  // transaction never ends would: IndexedDB keeps the page's own calls
  // waiting behind it, but still answers its list of databases. A save
  // and a remove each give up at the deadline and say they may still be
  // done; once the hold ends the page saves and sends.
  let holding = false;
  const hold = () =>
    new Promise((ok) => {
      const open = indexedDB.open("lsc-storage");
      open.onerror = () => ok(false);
      open.onsuccess = () => {
        const db = open.result;
        const tx = db.transaction(["kv", "sizes", "moved"], "readwrite");
        const kv = tx.objectStore("kv");
        // Each answer asks again, so the transaction never runs out of
        // requests and stays open until `holding` is false.
        const again = () => {
          if (holding) kv.get("lsc:held").onsuccess = again;
        };
        tx.oncomplete = () => db.close();
        holding = true;
        again();
        ok(true);
      };
    });
  async function held() {
    check("mount", await untilReplied(() => text("online") === "offline", 4000), "online: " + text("online"));
    check("held", await hold(), "the driver could not open lsc-storage");
    const late = "IndexedDB gave no answer in 5 s: another page of this site may hold lsc-storage in a long transaction";
    el("send").click();
    const saveSaid = "not saved: storage.setIf sends: " + late + "; the value may still be written";
    check("a save gives up and says it may still be written", await within(() => text("note") === saveSaid, 500), "note: " + text("note"));
    el("forget").click();
    const removeSaid = "not removed: storage.remove gone: " + late + "; it may still be removed";
    check("a remove gives up and says it may still be done", await within(() => text("note") === removeSaid, 500), "note: " + text("note"));
    const lines = globalThis.lscConsole.filter((l) => l.startsWith("lsc: storage:"));
    check("one console line", lines.length === 1 && lines[0] === "lsc: storage: " + late, globalThis.lscConsole.join(" | "));
    holding = false;
    goOnline();
    check("sent once the hold ends", await within(() => text("sent") === "sent k1" && text("waiting") === "waiting", 500), text("sent") + ", " + text("waiting"));
    check("sent once", (await sends()) === "k1", "server took: " + (await sends()));
  }

  async function run() {
    try {
      if (mode === "offline") await offline();
      else if (mode === "reload" && phase === 1) {
        await reloadOffline();
        await reloadAs("");
        return;
      } else if (mode === "reload") await reloadOnline();
      // A 503, then a 200: retried once after its backoff, under the same key.
      else if (mode === "retry") await answered("sent k1", "failed", "k1 k1");
      // The first attempt's connection dropped with no answer: retried, sent once.
      else if (mode === "drop") await answered("sent k1", "failed", "k1 k1");
      // A 422: refused for good, shown as failed, not retried.
      else if (mode === "refuse") await answered("sent", "failed k1", "k1");
      // A page whose script grants no Idempotency-Key header: the request is
      // never made, and the send ends failed.
      else if (mode === "nogrant") await answered("sent", "failed k1", "");
      else if (mode === "owner" && phase === 1) {
        await ownerA();
        await reloadAs("bob");
        return;
      } else if (mode === "owner") await ownerB();
      else if (mode === "nobody" && phase === 1) {
        await ownerA();
        await reloadAs("nobody");
        return;
      } else if (mode === "nobody") await nobody();
      else if (mode === "race") await race();
      else if (mode === "blocked") await blocked();
      else if (mode === "saves") await saves();
      else if (mode === "held") await held();
    } catch (e) {
      say("driver: " + e);
    }
    say("done");
  }
  run();
})();
