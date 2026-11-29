// Reports for tests/dom_offline.rs, one line each in #report, then `done`.
// `lscWant` says what to wait for: "controlled" (the app drew and a worker
// controls the page), "drawn" (the app drew), "gone" (no worker is
// registered), "framed" (the page in the frame failed its root) or
// "frames" (every `iframe.f`'s page drew and at least 32 pages are
// saved) or "cleared" (as "framed", after the driver fetches `/clear`).
// A wait asks the server for `/pause` between checks, which
// holds the page's virtual clock while the worker installs on the real
// one; offline, that fails at once and the page's clock runs 10 ms.
(async () => {
  const want = globalThis.lscWant;
  // "held" starts from no database (the step before left version 2):
  // queued before the module's own open.
  if (want === "held") indexedDB.deleteDatabase("lsc-storage");
  const report = document.getElementById("report");
  const say = (line) => {
    report.textContent += line + "\n";
  };
  const pause = async () => {
    try {
      await fetch("/pause", { cache: "no-store" });
    } catch (e) {
      await new Promise((r) => setTimeout(r, 10));
    }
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
    const dbs = typeof indexedDB.databases === "function" ? await indexedDB.databases() : [];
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
      if ((await indexedDB.databases()).some((d) => d.name === "lsc-storage") && (await stored())) break;
      await pause();
    }
    const lock = await new Promise((ok) => {
      const open = indexedDB.open("lsc-storage");
      open.onsuccess = () => ok(open.result);
      open.onerror = () => ok(null);
    });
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
      await started;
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
      dbs = await indexedDB.databases();
      if (dbs.some((d) => d.name === "lsc-storage")) break;
      await pause();
    }
    const fw0 = f === null ? null : f.contentWindow;
    let state = "text=" + (root === null ? "none" : JSON.stringify(root.textContent)) + " console=" + JSON.stringify(fw0 === null ? null : fw0.lscConsole) + " ";
    state += "host=" + (root === null ? "none" : root.getAttribute("data-lsc-host")) + " dbs=" + dbs.map((d) => d.name + "@" + d.version).join(",");
    let held = 0;
    if (dbs.some((d) => d.name === "lsc-storage")) {
      const lock = await new Promise((ok) => {
        const open = indexedDB.open("lsc-storage");
        open.onsuccess = () => ok(open.result);
        open.onerror = () => ok(null);
        open.onblocked = () => ok(null);
      });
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
        await started;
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
  const rounds = want === "framed" ? 1500 : want === "long" ? 6000 : 400;
  for (let i = 0; i < rounds; i++) {
    let ok = drawn();
    if (want === "controlled") ok = ok && sw.controller !== null;
    if (want === "held") ok = app().getAttribute("data-lsc-host") === "failed";
    if (want === "unmount") ok = app().getAttribute("data-lsc-host") === "unmounted";
    if (want === "gone") {
      // The worker goes first, then its two caches.
      ok = ok && (await sw.getRegistrations()).length === 0 && !(await caches.keys()).some((n) => n.startsWith("lsc-offline"));
    }
    if (want === "frames") {
      // Every frame's page drew, and the worker saved at least 32 pages.
      const frames = [...document.querySelectorAll("iframe.f")];
      const drew = frames.every((f) => f.contentDocument !== null && f.contentDocument.getElementById("app") !== null && f.contentDocument.getElementById("app").getAttribute("data-lsc-host") !== null);
      ok = ok && drew && (await savedPages()).length >= 32;
    }
    if (want === "framed" || want === "cleared" || want === "upgrade" || want === "busy" || want === "deleted") {
      const f = document.getElementById("frame");
      const root = f === null || f.contentDocument === null ? null : f.contentDocument.getElementById("app");
      ok = ok && root !== null && root.getAttribute("data-lsc-host") === "failed";
      // and its own clear, after it stopped, is done.
      if (ok && f.getAttribute("src") === "/w") ok = (await keep(late())) === "null none";
    }
    if (ok) break;
    await pause();
  }
  say("host " + app().getAttribute("data-lsc-host"));
  say("text " + app().textContent);
  say("controller " + (sw.controller === null ? "none" : sw.controller.scriptURL.split("?")[0]));
  say("registrations " + (await sw.getRegistrations()).length);
  say("caches " + (await caches.keys()).map((n) => n.split(":")[0]).sort().join(","));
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
  say("saved " + (await savedPages()).join(","));
  say("violations " + JSON.stringify(globalThis.lscViolations));
  say("trace " + JSON.stringify(globalThis.lscTrace));
  say("console " + JSON.stringify(globalThis.lscConsole));
  say("done");
})();
