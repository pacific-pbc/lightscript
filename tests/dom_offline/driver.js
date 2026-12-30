// Reports for tests/dom_offline.rs, one line each in #report, then `done`.
// `lscWant` says what to wait for: "controlled" (the app drew and a worker
// controls the page), "drawn" (the app drew), "gone" (no worker is
// registered), "framed" (the page in the frame failed its root) or
// "frames" (every `iframe.f`'s page drew, every save the worker queued for
// them is done, and it keeps 32 pages, all of them the frames' own) or
// "cleared" (as "framed", after the driver fetches `/clear`).
// A wait asks the server for `/pause` between checks, which holds the
// page's virtual clock while the worker or IndexedDB answers on the real
// one; the server keeps `/pause` up while `down` holds (tests/dom_offline.rs,
// `serve`) so offline runs pace on the real clock too.
(async () => {
  const want = globalThis.lscWant;
  // "held" starts from no database (the step before left version 2):
  // queued before the module's own open.
  let heldDeleted = null;
  if (want === "held") {
    const del = indexedDB.deleteDatabase("lsc-storage");
    heldDeleted = new Promise((ok) => {
      del.onsuccess = () => ok();
      del.onerror = () => ok();
    });
  }
  const report = document.getElementById("report");
  const say = (line) => {
    report.textContent += line + "\n";
  };
  // Where the wait is, on `<html data-lsc-at>`: a page Chrome dumps before
  // its report says where it stopped (tests/dom_offline.rs prints it).
  const at = (step) => document.documentElement.setAttribute("data-lsc-at", step);
  // A round reads the whole reply, then gives the page one turn with no
  // load pending. Chrome holds the page's IndexedDB answers while a fetch
  // is pending (tests/dom_offline.rs, `AFTER`): back to back, the rounds
  // held them for hundreds of rounds, and `/five`'s frame learned of
  // `/clear` some 368 rounds late, where now it takes at most one.
  const pause = async () => {
    try {
      const reply = await fetch("/pause", { cache: "no-store" });
      await reply.arrayBuffer();
    } catch (e) {
      await new Promise((r) => setTimeout(r, 10));
      return;
    }
    await new Promise((r) => setTimeout(r, 0));
  };
  // Virtual time passes, and Chrome spends the whole budget and dumps the
  // page, whenever no load is pending: an IndexedDB call is no load.
  // `keep(work)` keeps a `/pause` asked for until `work` settles, so a slow
  // host can't end the run in the middle of `late()`; but for 500 rounds
  // at most (10 s or more), since an open that never answers (blocked for
  // good) must still let the page go idle and dump, as before.
  const keep = async (work) => {
    let busy = true;
    const kept = (async () => {
      for (let i = 0; busy && i < 500; i++) await pause();
    })();
    try {
      return await work;
    } finally {
      busy = false;
      await kept;
    }
  };
  // A `databases()` asked while the browser deletes the site's storage
  // (just after `/clear`'s `Clear-Site-Data`) can go unanswered for good,
  // where one asked later answers at once (2 runs in 256 of the storage
  // test on a loaded host: the first went 6,000 rounds unanswered, a
  // second asked at round 500 answered in that round). That is Chrome's
  // own call, which neither the runtime nor this page wraps, and it was
  // lost, not held: the rounds between leave no load pending. Unanswered,
  // `late()` outlived `keep` and the page dumped before its `frame` line.
  // So ask again after each 50 unanswered rounds, 10 asks in all (the last
  // is kept up to `keep`'s cap), and say so: the test prints each `reasked` line.
  const databases = async () => {
    if (typeof indexedDB.databases !== "function") return [];
    for (let n = 0; ; n++) {
      let answered = false;
      if (n > 0) say("reasked databases " + n);
      const asked = indexedDB.databases();
      if (n === 9) return keep(asked);
      asked.then(
        () => (answered = true),
        () => (answered = true),
      );
      for (let i = 0; i < 50 && !answered; i++) await pause();
      if (answered) return asked;
    }
  };
  const app = () => document.getElementById("app");
  // A page that says what phase it is in has not drawn yet.
  const drawn = () =>
    app().getAttribute("data-lsc-host") !== null && app().textContent !== "server paint" && !app().textContent.startsWith("phase ");
  const sw = navigator.serviceWorker;
  // What a page wrote as `storage`'s `late` under prefix `t`: in
  // `localStorage`, then in IndexedDB's `lsc-storage` where that runtime
  // keeps it ("none" when it holds no such key or no such database; the
  // driver never makes the database).
  const late = async () => {
    const ls = localStorage.getItem("lsc:t:late");
    const dbs = await databases();
    if (!dbs.some((d) => d.name === "lsc-storage")) return ls + " none";
    const inDb = await new Promise((ok) => {
      const open = indexedDB.open("lsc-storage");
      open.onerror = () => ok("refused");
      open.onsuccess = () => {
        const db = open.result;
        if (!db.objectStoreNames.contains("kv")) {
          globalThis.lscClose.call(db);
          return ok("none");
        }
        const get = db.transaction("kv").objectStore("kv").get("lsc:t:late");
        get.onsuccess = () => {
          globalThis.lscClose.call(db);
          ok(get.result === undefined ? "none" : get.result);
        };
        get.onerror = () => {
          globalThis.lscClose.call(db);
          ok("refused");
        };
      };
    });
    return ls + " " + inDb;
  };
  // The paths in the worker's saved-pages cache.
  const savedPages = async () => {
    const name = (await caches.keys()).find((n) => n.startsWith("lsc-offline-pages:"));
    if (name === undefined) return [];
    return (await (await caches.open(name)).keys()).map((r) => new URL(r.url).pathname).sort();
  };
  // The `X-Lsc-Mark` of the worker's shell copy of `path`: the mark the
  // request it answered carried (tests/dom_offline.rs, `MARK`), or null
  // with no copy or no mark.
  const shellMark = async (path) => {
    const name = (await caches.keys()).find((n) => n.startsWith("lsc-offline:"));
    if (name === undefined) return null;
    const copy = await (await caches.open(name)).match(new URL(path, location.href).href);
    return copy === undefined ? null : copy.headers.get("X-Lsc-Mark");
  };
  // "cleared": once the frame's page has drawn, a reply carrying
  // `Clear-Site-Data: "storage"` clears the site; then as "framed".
  // "upgrade": once the frame's page has drawn, the driver opens
  // `lsc-storage` at version 2, which the frame's connection must let go
  // of; the outcome ("upgraded", "upgraded after blocked", "still
  // blocked", "no answer" or "refused") goes in the report.
  let upgraded = "";
  if (want === "upgrade") {
    for (let i = 0; i < 400; i++) {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      if (root !== null && root.getAttribute("data-lsc-host") === "ended") break;
      await pause();
    }
    let blocked = false;
    const asked = new Promise((ok) => {
      const open = indexedDB.open("lsc-storage", 2);
      open.onblocked = () => {
        blocked = true;
      };
      open.onsuccess = () => {
        globalThis.lscClose.call(open.result);
        ok(blocked ? "upgraded after blocked" : "upgraded");
      };
      open.onerror = () => ok("refused");
    });
    const waited = (async () => {
      for (let i = 0; i < 300; i++) await pause();
      return blocked ? "still blocked" : "no answer";
    })();
    upgraded = await Promise.race([asked, waited]);
  }
  // "held": the page stores, then signs out by a post; the driver holds
  // `kv` busy from its own connection so the sign-out's clear waits,
  // then opens version 2 while it waits. Its hold lets go on
  // `versionchange`, the clear commits, then the upgrade goes ahead; the
  // report says whether `lsc!signed-out` stayed and the stop mark is in
  // the upgraded database.
  let heldUp = "";
  if (want === "held") {
    // Wait for the version-2 delete queued above to finish (kept alive so
    // virtual time does not dump before it settles), so `databases()`
    // neither races the delete nor sees version 2 and lets `stored()`
    // create an empty version-1 database ahead of the module.
    at("held delete");
    await keep(heldDeleted);
    // The page's first `set` must commit before the hold, or it waits
    // behind it and never signs out.
    const stored = () =>
      new Promise((ok) => {
        const open = indexedDB.open("lsc-storage");
        open.onerror = () => ok(false);
        open.onsuccess = () => {
          const db = open.result;
          if (!db.objectStoreNames.contains("kv")) {
            globalThis.lscClose.call(db);
            return ok(false);
          }
          const get = db.transaction("kv").objectStore("kv").get("lsc:t:held");
          get.onsuccess = () => {
            globalThis.lscClose.call(db);
            ok(get.result !== undefined);
          };
          get.onerror = () => {
            globalThis.lscClose.call(db);
            ok(false);
          };
        };
      });
    for (let i = 0; i < 400; i++) {
      at("held wait round " + i);
      if ((await databases()).some((d) => d.name === "lsc-storage" && d.version === 1) && (await keep(stored()))) break;
      await pause();
    }
    at("held open lock");
    const lock = await keep(
      new Promise((ok) => {
        const open = indexedDB.open("lsc-storage");
        open.onsuccess = () => ok(open.result);
        open.onerror = () => ok(null);
      }),
    );
    let stop = false;
    let held = 0;
    if (lock !== null && lock.objectStoreNames.contains("kv")) {
      lock.onversionchange = () => {
        stop = true;
        globalThis.lscClose.call(lock);
      };
      const tx = lock.transaction("kv", "readwrite");
      tx.onabort = () => {};
      const store = tx.objectStore("kv");
      let first;
      const started = new Promise((ok) => (first = ok));
      const spin = () => {
        const get = store.get("lsc:t:held");
        get.onsuccess = () => {
          held++;
          first();
          if (!stop) spin();
        };
        get.onerror = () => first();
      };
      spin();
      at("held spin");
      await keep(started);
    }
    say("heldlock " + held);
    // Now the page may sign out: its polls of `/api/until-held` say `ok`
    // from here on.
    await fetch("/api/held", { cache: "no-store" });
    // The page's clear writes the key first, then waits behind the hold.
    // 2,000 rounds: the post and its reply can be slow on a loaded host.
    for (let i = 0; i < 2000; i++) {
      if (localStorage.getItem("lsc!signed-out") !== null) break;
      await pause();
    }
    say("heldqueued " + localStorage.getItem("lsc!signed-out"));
    for (let i = 0; i < 10; i++) await pause();
    const asked = new Promise((ok) => {
      const open = indexedDB.open("lsc-storage", 2);
      open.onsuccess = () => {
        const db = open.result;
        let mark = "none";
        try {
          const get = db.transaction("moved").objectStore("moved").get("!cleared");
          get.onsuccess = () => {
            mark = get.result === undefined ? "none" : String(get.result);
            globalThis.lscClose.call(db);
            ok("upgraded mark=" + mark);
          };
          get.onerror = () => {
            globalThis.lscClose.call(db);
            ok("upgraded mark=unread");
          };
        } catch (e) {
          globalThis.lscClose.call(db);
          ok("upgraded mark=nostore");
        }
      };
      open.onerror = () => ok("refused");
    });
    const waited = (async () => {
      for (let i = 0; i < 300; i++) await pause();
      return "no answer";
    })();
    heldUp = await Promise.race([asked, waited]);
    say("heldup " + heldUp);
    say("heldkey " + localStorage.getItem("lsc!signed-out"));
  }
  // "unmount": once the page drew, the driver unmounts its island (the
  // `lsc-unmount` event on its module's script), then deletes
  // `lsc-storage`, which must not wait on the stopped island; the outcome
  // goes in the report as "deleted" does.
  let unmounted = "";
  if (want === "unmount") {
    for (let i = 0; i < 400; i++) {
      if (drawn() && app().getAttribute("data-lsc-host") === "ended") break;
      await pause();
    }
    document.querySelector('script[type="module"]').dispatchEvent(new Event("lsc-unmount"));
    for (let i = 0; i < 400; i++) {
      if (app().getAttribute("data-lsc-host") === "unmounted") break;
      await pause();
    }
    let blocked = false;
    // Marks where the delete starts, so the close must come before it:
    // a connection still open would be closed only by the delete's own
    // `versionchange`, after this mark.
    globalThis.lscTrace.push("delete asked");
    const asked = new Promise((ok) => {
      const del = indexedDB.deleteDatabase("lsc-storage");
      del.onblocked = () => {
        blocked = true;
      };
      del.onsuccess = () => ok(blocked ? "deleted after blocked" : "deleted");
      del.onerror = () => ok("refused");
    });
    const waited = (async () => {
      for (let i = 0; i < 300; i++) await pause();
      return blocked ? "still blocked" : "no answer";
    })();
    unmounted = await Promise.race([asked, waited]);
  }
  // "deleted": as "upgrade", but the driver deletes `lsc-storage`; the
  // outcome ("deleted", "deleted after blocked", "still blocked", "no
  // answer" or "refused") goes in the report.
  let deleted = "";
  if (want === "deleted") {
    for (let i = 0; i < 400; i++) {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      if (root !== null && root.getAttribute("data-lsc-host") === "ended") break;
      await pause();
    }
    let blocked = false;
    const asked = new Promise((ok) => {
      const del = indexedDB.deleteDatabase("lsc-storage");
      del.onblocked = () => {
        blocked = true;
      };
      del.onsuccess = () => ok(blocked ? "deleted after blocked" : "deleted");
      del.onerror = () => ok("refused");
    });
    const waited = (async () => {
      for (let i = 0; i < 300; i++) await pause();
      return blocked ? "still blocked" : "no answer";
    })();
    deleted = await Promise.race([asked, waited]);
  }
  // "busy": once the frame's page runs (page w, writing `storage` every
  // 50 ms), the driver holds a write lock on `kv` from its own connection,
  // long enough for one of the frame's writes to wait behind it, then
  // fetches `/clear` (which also takes the driver's connection); then as
  // "framed".
  if (want === "busy") {
    for (let i = 0; i < 400; i++) {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      if (root !== null && root.getAttribute("data-lsc-host") === "running") break;
      await pause();
    }
    for (let i = 0; i < 10; i++) await pause();
    const f = document.getElementById("frame");
    const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
    let dbs = [];
    for (let i = 0; i < 300; i++) {
      at("busy databases round " + i);
      dbs = await databases();
      if (dbs.some((d) => d.name === "lsc-storage")) break;
      await pause();
    }
    const fw0 = f === null ? null : f.contentWindow;
    let state = "text=" + (root === null ? "none" : JSON.stringify(root.textContent)) + " console=" + JSON.stringify(fw0 === null ? null : fw0.lscConsole) + " ";
    state += "host=" + (root === null ? "none" : root.getAttribute("data-lsc-host")) + " dbs=" + dbs.map((d) => d.name + "@" + d.version).join(",");
    let held = 0;
    if (dbs.some((d) => d.name === "lsc-storage")) {
      at("busy open lock");
      const lock = await keep(
        new Promise((ok) => {
          const open = indexedDB.open("lsc-storage");
          open.onsuccess = () => ok(open.result);
          open.onerror = () => ok(null);
          open.onblocked = () => ok(null);
        }),
      );
      state += " open=" + (lock === null ? "no" : [...lock.objectStoreNames].join(","));
      if (lock !== null && lock.objectStoreNames.contains("kv")) {
        const tx = lock.transaction("kv", "readwrite");
        tx.onabort = () => {};
        const store = tx.objectStore("kv");
        // Each read asks for the next, which keeps the transaction open.
        let first;
        const started = new Promise((ok) => (first = ok));
        const spin = () => {
          const get = store.get("lsc:t:late");
          get.onsuccess = () => {
            held++;
            first();
            spin();
          };
          get.onerror = () => first();
        };
        spin();
        at("busy spin");
        await keep(started);
      }
    }
    for (let i = 0; i < 15; i++) await pause();
    say("lockstate " + state);
    say("lockheld " + held);
    await fetch("/clear", { cache: "no-store" });
  }
  if (want === "cleared") {
    for (let i = 0; i < 400; i++) {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      if (root !== null && root.getAttribute("data-lsc-host") === "ended") break;
      await pause();
    }
    await fetch("/clear", { cache: "no-store" });
  }
  // A sign-out in a frame's page takes longer: its page waits 1.5 s first.
  // The caps page writes 15 values of 4 Mi units first: "long" waits as
  // "drawn", up to 6,000 rounds.
  // "frames" waits for 33 saves, which the worker makes one at a time.
  const rounds = want === "framed" || want === "frames" ? 1500 : want === "long" ? 6000 : 400;
  // "frames": the mark the driver's own `/b.dom.mjs` request carries.
  let mark = null;
  // Who answered it: the server, or the worker's older copy (its 2 s wait
  // passed first).
  let answered = "none";
  for (let i = 0; i < rounds; i++) {
    at(want + " round " + i);
    let ok = drawn();
    if (want === "controlled") ok = ok && sw.controller !== null;
    if (want === "held") ok = app().getAttribute("data-lsc-host") === "failed";
    if (want === "unmount") ok = app().getAttribute("data-lsc-host") === "unmounted";
    if (want === "gone") {
      // The worker goes first, then its two caches. Both are browser IPCs
      // (no network load), so each is kept under virtual time.
      ok =
        ok &&
        (await keep(sw.getRegistrations())).length === 0 &&
        !(await keep(caches.keys())).some((n) => n.startsWith("lsc-offline"));
    }
    if (want === "frames") {
      // Every frame's page drew, every save the worker queued for them is
      // done, and it keeps 32 pages, each a frame's own: the pages saved
      // before the frames are the oldest, so they went first.
      //
      // The cache alone can't say the saves are done. Before the last
      // frame's save the worker already keeps 32 pages, all of them
      // frames' own (the 32 saved first), and that save drops the oldest
      // before its put, so for a moment it keeps 31 (main, Dec 13 2026:
      // `saved` read 31 after the wait had seen 32). So once every frame
      // drew, the driver asks for the shell's `/b.dom.mjs` itself, its
      // request marked (`X-Lsc-Mark`, which the server echoes). The worker
      // saves in the order it finished reading the answers' bodies, one at
      // a time; each frame's page had its whole body before it drew, and
      // the worker's copy of that body came in with it, before the
      // driver's request was even sent, so the server's answer to the
      // driver is read and saved after every frame's. Once the shell copy
      // carries the driver's mark, the frames' saves are done. The worker
      // may answer the page from an older copy when the server takes over
      // 2 s (`$offlineShellWait`), but it still saves the server's answer
      // when it comes, so the wait reads the copy's mark, never the answer
      // the page got.
      //
      // A cache read is no load: each is kept (`keep`), or Chrome may
      // spend the budget and dump the page, its report empty, while the
      // worker's saves hold the read up (main, Dec 13 2026, twice).
      const frames = [...document.querySelectorAll("iframe.f")];
      const drew = frames.every((f) => f.contentDocument !== null && f.contentDocument.getElementById("app") !== null && f.contentDocument.getElementById("app").getAttribute("data-lsc-host") !== null);
      if (ok && drew && mark === null) {
        at("frames round " + i + ": the driver's /b.dom.mjs");
        mark = "frames " + crypto.randomUUID();
        const r = await fetch("/b.dom.mjs", { cache: "no-store", headers: { "X-Lsc-Mark": mark } });
        await r.arrayBuffer();
        answered = r.headers.get("X-Lsc-Mark") === mark ? "the server" : "an older copy";
      }
      at("frames round " + i + ": the shell's copy");
      const done = mark !== null && (await keep(shellMark("/b.dom.mjs"))) === mark;
      at("frames round " + i + ": the saved pages");
      const own = new Set(frames.map((f) => new URL(f.src).pathname));
      const saved = done ? await keep(savedPages()) : [];
      ok = ok && drew && done && saved.length === 32 && saved.every((p) => own.has(p));
    }
    if (want === "framed" || want === "cleared" || want === "upgrade" || want === "busy" || want === "deleted") {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      ok = ok && root !== null && root.getAttribute("data-lsc-host") === "failed";
      // and its own clear, after it stopped, is done.
      if (ok && f.getAttribute("src") === "/w") ok = (await keep(late())) === "null none";
    }
    if (ok) break;
    at(want + " round " + i + ": /pause");
    await pause();
  }
  at("report");
  say("host " + app().getAttribute("data-lsc-host"));
  say("text " + app().textContent);
  say("controller " + (sw.controller === null ? "none" : sw.controller.scriptURL.split("?")[0]));
  // Neither `getRegistrations()` nor `caches.keys()` is a network load:
  // without `keep`, Chrome can spend the virtual-time budget and dump the
  // page mid-report (right after `registrations 0`, before `caches` and
  // `frame`), especially just after `/clear`'s `Clear-Site-Data: "storage"`.
  at("report: registrations");
  say("registrations " + (await keep(sw.getRegistrations())).length);
  at("report: caches");
  say("caches " + (await keep(caches.keys())).map((n) => n.split(":")[0]).sort().join(","));
  at("report: frame");
  const f = document.getElementById("frame");
  if (f !== null) {
    const root = f.contentDocument === null ? null : f.contentDocument.getElementById("app");
    say("frame " + (root === null ? "none" : root.getAttribute("data-lsc-host")));
  }
  // "cleared": then another page posts a sign-out, which the stopped frame,
  // its channel closed, must not act on.
  if (want === "cleared") {
    const c = new BroadcastChannel("lsc-signed-out");
    c.postMessage("driver");
    c.close();
    for (let i = 0; i < 100; i++) await pause();
    const fw = document.getElementById("frame").contentWindow;
    say("frameconsole " + JSON.stringify(fw === null ? null : fw.lscConsole));
    // The top page hears the post too, and its own clear spends the key it
    // emptied the database for: the frame's own trace tells what it did.
    say("heardtrace " + JSON.stringify(fw === null ? null : fw.lscTrace));
    // The clears just heard leave the stop mark, which would end the later
    // steps' move: the site's storage is cleared again, as it was before.
    await fetch("/clear", { cache: "no-store" });
    for (let i = 0; i < 20; i++) await pause();
  }
  if (want === "busy") {
    const fw = document.getElementById("frame").contentWindow;
    say("frameconsole " + JSON.stringify(fw === null ? null : fw.lscConsole));
  }
  say("signedout " + localStorage.getItem("lsc!signed-out"));
  // After an upgrade, a plain open could queue behind a blocked one.
  if (unmounted !== "") {
    say("unmounted " + unmounted);
  } else if (heldUp !== "") {
    // The upgraded database is the driver's to leave alone now.
  } else if (deleted !== "") {
    say("deleted " + deleted);
    const fw = document.getElementById("frame").contentWindow;
    say("frametrace " + JSON.stringify(fw === null ? null : fw.lscTrace));
    say("frameconsole " + JSON.stringify(fw === null ? null : fw.lscConsole));
  } else if (upgraded !== "") {
    say("upgraded " + upgraded);
    // Then another page posts a sign-out, which the stopped frame must not
    // act on.
    const c = new BroadcastChannel("lsc-signed-out");
    c.postMessage("driver");
    c.close();
    for (let i = 0; i < 100; i++) await pause();
    const fw = document.getElementById("frame").contentWindow;
    say("frametrace " + JSON.stringify(fw === null ? null : fw.lscTrace));
  }
  // A page in a frame opens no connection of its own: the top page's
  // steps (an upgrade) must see the runtime's connections alone.
  else if (window.parent === window) say("late " + (await keep(late())));
  say("saved " + (await keep(savedPages())).join(","));
  if (want === "frames") say("marked " + answered);
  say("violations " + JSON.stringify(globalThis.lscViolations));
  say("trace " + JSON.stringify(globalThis.lscTrace));
  say("console " + JSON.stringify(globalThis.lscConsole));
  say("done");
})();
