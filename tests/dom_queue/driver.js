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
  // The queue as the page's storage keeps it: the `lsc:q:sends` value in
  // IndexedDB's `lsc-storage` ("" when there is none yet). The driver
  // never makes the database: it opens it only once the page has.
  const readSaved = async () => {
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
        const get = db.transaction("kv").objectStore("kv").get("lsc:q:sends");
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
  // Whether the saved queue comes to pass `ok` within 4 s, and the last
  // value read.
  const savedUntil = async (ok) => {
    let last = "";
    for (let waited = 0; waited < 4000; waited += 20) {
      last = await readSaved();
      if (ok(last)) return [true, last];
      await sleep(10);
      await pause();
    }
    return [false, last];
  };
  const checkSaved = async (name, ok) => {
    const [passed, last] = await savedUntil(ok);
    check(name, passed, "saved: " + last);
  };

  // The browser's `onLine`, which the driver turns; set before the module
  // loads, as the runtime captures each built-in then.
  const twoLoads = mode === "reload" || mode === "owner" || mode === "nobody";
  const fake = { offline: mode === "offline" || (twoLoads && phase === 1) };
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
    } catch (e) {
      say("driver: " + e);
    }
    say("done");
  }
  run();
})();
