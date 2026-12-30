// The driver of tests/dom_islands.rs: each step plays the user on the
// page and gives one line of `key=value` fields, or `lsc-error: ...`.
// tests/dom_islands.rs sends the trusted keys between steps.
(() => {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (ok, what) => {
    for (let waited = 0; waited < 10000; waited += 10) {
      if (ok()) return;
      await sleep(10);
    }
    throw new Error("waited 10 s for " + what);
  };
  const el = (id) => document.getElementById(id);
  const text = (id) => (el(id) === null ? "none" : el(id).textContent);
  const host = (id) => (el(id) === null ? "none" : el(id).getAttribute("data-lsc-host") || "none");
  // The views' ids are written `lsc-<root>-<id>`.
  const a = (id) => el("lsc-alpha-" + id);
  const b = (id) => el("lsc-beta-" + id);
  const pa = (id) => el("lsc-pa-" + id);
  const pb = (id) => el("lsc-pb-" + id);
  const overflow = () => document.documentElement.style.overflow || "none";
  // The inline overflow and the islands' shared lock count.
  const lockOf = () => {
    const r = document[Symbol.for("lsc.islands")];
    return overflow() + "/" + (r && r.locks !== undefined && r.locks !== null ? String(r.locks) : "none");
  };
  const focus = () => (document.activeElement === document.body ? "body" : document.activeElement.id || "?");
  // A user's click moves focus to the button first: a modal opens only
  // while focus is in its island or on nothing (the membrane's rule).
  const press = (button) => {
    button.focus();
    button.click();
  };
  const clean = (s) => String(s).replaceAll('"', "'").replaceAll("\\", "/");
  const steps = {
    async mounted() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      return "alpha=" + host("alpha") + " beta=" + host("beta");
    },
    async state() {
      const d = b("draft");
      d.focus();
      d.value = "hi";
      d.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "hi" }));
      for (let i = 0; i < 3; i++) a("plus").click();
      b("plus").click();
      await until(() => text("lsc-alpha-count") === "alpha 3", "alpha's three clicks");
      await until(() => text("lsc-beta-count") === "beta 1" && text("lsc-beta-model") === "draft hi", "beta's click and draft");
      return "alpha=" + text("lsc-alpha-count") + " beta=" + text("lsc-beta-count") + " draft=" + b("draft").value + " model=" + text("lsc-beta-model");
    },
    async push() {
      b("push").click();
      a("push").click();
      await until(() => text("lsc-alpha-pushed") !== "push none" && text("lsc-beta-pushed") !== "push none", "both pushes");
      return "alpha=" + text("lsc-alpha-pushed") + " beta=" + text("lsc-beta-pushed") + " path=" + location.pathname;
    },
    async locks() {
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      const o1 = overflow();
      // A second modal opens only with focus on nothing, as the page's
      // own script or beta's timer could open it: the page takes focus out
      // of alpha's dialog, then clicks beta's button, which is inert under
      // alpha's modal for the user but not for the page's own click.
      document.activeElement.blur();
      b("dialogon").click();
      let open = true;
      try {
        await until(() => b("dialog").open, "beta's dialog");
      } catch (e) {
        open = false;
      }
      const o2 = overflow();
      await sleep(50);
      // Focus on nothing for the Escape tests/dom_islands.rs sends next.
      document.activeElement.blur();
      return "o1=" + o1 + " beta_open=" + open + " o2=" + o2 + " focus=" + focus();
    },
    async escapetwo() {
      // Beta's dialog opened last, so the Escape is beta's.
      await until(() => !b("dialog").open, "Escape to close beta's dialog");
      await sleep(100);
      return "alpha_open=" + a("dialog").open + " beta_open=" + b("dialog").open + " o3=" + overflow();
    },
    async lockend() {
      a("dialogclose").click();
      await until(() => !a("dialog").open, "alpha's dialog to close");
      await sleep(50);
      return "alpha_open=" + a("dialog").open + " o4=" + overflow();
    },
    async back() {
      history.back();
      await until(() => text("lsc-alpha-back") !== "back none", "alpha's Back");
      // Long enough for beta's loop to draw a Back it heard.
      await sleep(300);
      return "alpha=" + text("lsc-alpha-back") + " beta=" + text("lsc-beta-back") + " path=" + location.pathname;
    },
    // A page script spoils the islands' shared record while alpha's modal
    // holds the scroll lock: the saved overflow's shape and the tops.
    async corrupt() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      const rec = document[Symbol.for("lsc.islands")];
      rec.was.overflow = null;
      rec.tops = 5;
      a("dialogclose").click();
      await until(() => !a("dialog").open, "alpha's dialog to close");
      await sleep(100);
      const said = (part) => globalThis.lscConsole.filter((l) => l.includes(part)).length;
      return (
        "alpha_open=" + a("dialog").open + " overflow_lines=" + said("holds an overflow that is not lsc's") +
        " dropped=" + said("dropped") + " o=" + overflow()
      );
    },
    // Then both modals again, focus on nothing, for an Escape by order.
    async corruptprep() {
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      document.activeElement.blur();
      b("dialogon").click();
      await until(() => b("dialog").open, "beta's dialog");
      await sleep(50);
      document.activeElement.blur();
      return "both_open=" + (a("dialog").open && b("dialog").open) + " focus=" + focus();
    },
    async corruptescape() {
      await until(() => !b("dialog").open, "Escape to close beta's dialog");
      await sleep(100);
      return "alpha_open=" + a("dialog").open + " beta_open=" + b("dialog").open;
    },
    // Alpha fails with its sheet open: its layers leave the record.
    async failprep() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      a("boom").click();
      await until(() => host("alpha") === "failed", "alpha to fail");
      await sleep(100);
      document.activeElement.blur();
      return "alpha=" + host("alpha") + " sheet_open=" + !a("sheet").hidden + " focus=" + focus();
    },
    async failkey() {
      await until(() => text("lsc-beta-count") === "beta 1", "beta's page shortcut");
      return "beta=" + text("lsc-beta-count");
    },
    // Listeners on the document, the window, a root and a script that the
    // page's instrument (tests/dom_islands.rs, LISTENERS) still counts.
    async unmountprep() {
      await until(() => a("count") !== null, "alpha's view");
      // A ticker in flight when the page unmounts alpha.
      a("tickson").click();
      await until(() => text("lsc-alpha-ticks") === "ticks 3", "alpha's ticker");
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      return "live=" + (globalThis.lscLive.length > 0) + " channels=" + globalThis.lscChannels + " o=" + overflow();
    },
    async unmount() {
      document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
      await until(() => host("alpha") === "unmounted", "alpha to unmount");
      // Ten of the ticker's waits: a tick after the stop would draw again,
      // or say something on the console.
      await sleep(500);
      return (
        "host=" + host("alpha") + " paint=" + text("paint") + " kids=" + el("alpha").children.length +
        " view=" + (a("count") !== null) + " o=" + overflow() +
        " live=" + globalThis.lscLive.length + " channels=" + globalThis.lscChannels +
        " style=" + (el("alpha").getAttribute("style") || "none") +
        " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "")
      );
    },
    // Sa unmounted while its first open of `lsc-storage` was in flight
    // (the page's instrument did it): once both opens have succeeded,
    // sa's connection is closed and sb's alone is open, and sb's storage
    // goes on.
    async storagelate() {
      const count = (id) => {
        const m = /^s[ab] (\d+)$/.exec(text(id));
        return m === null ? -1 : Number(m[1]);
      };
      await until(() => host("sa") === "unmounted", "sa to unmount");
      await until(() => globalThis.lscOpened === 2, "both islands' opens to finish");
      await until(() => count("sb") >= 1, "sb's storage");
      const at = count("sb");
      await until(() => count("sb") >= at + 3, "sb's storage to go on");
      return (
        "sa=" + host("sa") + " opened=" + globalThis.lscOpened + " open=" + globalThis.lscDbs +
        " sb_goes=" + (count("sb") >= at + 3) + " sb=" + host("sb") + " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "")
      );
    },
    // The same word beside a running island: beta hears it and stops, and
    // its clear empties `lsc-storage` and so spends the key it set, while
    // the unmounted alpha stays as it was.
    async signout() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
      await until(() => host("alpha") === "unmounted", "alpha to unmount");
      localStorage.removeItem("lsc!signed-out");
      const other = new BroadcastChannel("lsc-signed-out");
      other.postMessage("another page");
      other.close();
      await until(() => host("beta") === "failed", "beta to hear the sign-out");
      await sleep(200);
      const key = localStorage.getItem("lsc!signed-out") || "none";
      localStorage.removeItem("lsc!signed-out");
      return "alpha=" + host("alpha") + " beta=" + host("beta") + " key=" + key;
    },
    async unmounttwo() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
      await until(() => host("alpha") === "unmounted", "alpha to unmount");
      await sleep(100);
      document.activeElement.blur();
      return "alpha=" + host("alpha") + " beta=" + host("beta") + " focus=" + focus();
    },
    async failone() {
      await until(() => a("count") !== null, "alpha's view");
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      a("boom").click();
      await until(() => host("alpha") === "failed", "alpha to fail");
      await sleep(200);
      return (
        "host=" + host("alpha") + " sheet_open=" + !a("sheet").hidden + " view=" + text("lsc-alpha-count") +
        " live=" + globalThis.lscLive.length
      );
    },
    async planted() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      await sleep(100);
      const said = globalThis.lscConsole.filter((l) => l.includes("a record of its islands that is not lsc's")).length;
      return "alpha=" + host("alpha") + " beta=" + host("beta") + " lines=" + said;
    },
    async escapeprep() {
      press(a("dialogon"));
      await until(() => a("dialog").open, "alpha's dialog");
      await sleep(50);
      return "alpha_open=" + a("dialog").open + " focus_in_alpha=" + el("alpha").contains(document.activeElement);
    },
    async escaped() {
      await until(() => !a("dialog").open, "Escape to close alpha's dialog");
      return "alpha_open=" + a("dialog").open + " beta=" + text("lsc-beta-count");
    },
    async sheetprep() {
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      await sleep(50);
      // Beta's toast opens after it: a manual popover, which Escape passes
      // by, so it is no island's newest layer and the Escape stays alpha's.
      b("toaston").click();
      await until(() => b("toast").matches(":popover-open"), "beta's toast");
      await sleep(50);
      document.activeElement.blur();
      return "sheet_open=" + !a("sheet").hidden + " toast_open=" + b("toast").matches(":popover-open") + " focus=" + focus();
    },
    async keyheld() {
      // Long enough for a click's record to reach beta's loop and draw.
      await sleep(300);
      return "sheet_open=" + !a("sheet").hidden + " beta=" + text("lsc-beta-count");
    },
    async sheetshut() {
      await until(() => a("sheet").hidden, "Escape to close alpha's sheet");
      await sleep(50);
      // Focus went back to the sheet's opener; the next key is the page's.
      document.activeElement.blur();
      return "sheet_open=" + !a("sheet").hidden + " toast_open=" + b("toast").matches(":popover-open") + " focus=" + focus();
    },
    async keyfree() {
      await until(() => text("lsc-beta-count") === "beta 2", "beta's page shortcut");
      return "beta=" + text("lsc-beta-count");
    },
    async console() {
      return "errors=" + globalThis.lscConsole.length + (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "");
    },
    async onepush() {
      await until(() => b("push") !== null, "beta's view");
      b("push").click();
      await until(() => text("lsc-beta-pushed") !== "push none", "beta's push");
      return "beta=" + text("lsc-beta-pushed");
    },
    // Alpha, unmounted by the page before its module loaded, never
    // starts; beta, beside it, starts and holds history.
    async early() {
      await until(() => b("push") !== null, "beta's view");
      b("push").click();
      await until(() => text("lsc-beta-pushed") !== "push none", "beta's push");
      await sleep(200);
      return (
        "alpha=" + host("alpha") + " paint=" + text("paint") + " view=" + (a("count") !== null) +
        " beta=" + host("beta") + " pushed=" + (location.pathname === "/two/beta") +
        " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "")
      );
    },
    // The early-unmount variants (tests/dom_islands.rs, item 11).
    async earlynoroot() {
      const s = document.querySelector('script[src="/alpha.mjs"]');
      await until(() => s.getAttribute("data-lsc-host") !== null, "alpha's script to be marked");
      await sleep(200);
      return "script=" + s.getAttribute("data-lsc-host") + " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "");
    },
    async earlynest() {
      const bs = document.querySelector('script[src="/beta.mjs"]');
      const as = document.querySelector('script[src="/alpha.mjs"]');
      await until(() => bs.getAttribute("data-lsc-host") === "failed", "beta's script to be marked failed");
      // Alpha's root holds beta's, so alpha marks its script, not its root.
      await until(() => as.getAttribute("data-lsc-host") !== null || host("alpha") !== "none", "alpha to be marked");
      return "alpha=" + host("alpha") + " script=" + (as.getAttribute("data-lsc-host") || "none") + " paint=" + text("paint") +
        " beta=" + bs.getAttribute("data-lsc-host") + " said=" + clean(globalThis.lscConsole.join(" / "));
    },
    // The mirror of earlynest: the early beta's root sits inside alpha's.
    async earlyinner() {
      const bs = document.querySelector('script[src="/beta.mjs"]');
      const as = document.querySelector('script[src="/alpha.mjs"]');
      await until(() => as.getAttribute("data-lsc-host") !== null || host("alpha") !== "none", "alpha to be marked");
      await until(() => bs.getAttribute("data-lsc-host") !== null || host("beta") !== "none", "beta to be marked");
      await sleep(200);
      return "beta=" + host("beta") + " script=" + (bs.getAttribute("data-lsc-host") || "none") +
        " alpha=" + (as.getAttribute("data-lsc-host") || host("alpha")) + " errors=" + globalThis.lscConsole.length +
        " said=" + clean(globalThis.lscConsole.join(" / "));
    },
    // A beta the page adds unmounted early, whose script names the running
    // alpha's root: beta marks its script, and alpha's root keeps its mark.
    async earlyover() {
      await until(() => a("count") !== null, "alpha's view");
      document.body.appendChild(document.importNode(el("late").content, true));
      const bs = () => document.querySelector('script[src="/beta.mjs"]');
      await until(
        () => (bs() !== null && bs().getAttribute("data-lsc-host") !== null) || host("alpha") !== "running",
        "beta to be marked"
      );
      await sleep(200);
      return "alpha=" + host("alpha") + " beta=" + (bs().getAttribute("data-lsc-host") || "none") +
        " view=" + (a("count") !== null) + " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "");
    },
    // Then a gamma with the same history grant as that early beta, and a
    // root of its own: it starts.
    async earlyovergrant() {
      await until(() => a("count") !== null, "alpha's view");
      document.body.appendChild(document.importNode(el("late").content, true));
      const bs = () => document.querySelector('script[src="/beta.mjs"]');
      await until(
        () => (bs() !== null && bs().getAttribute("data-lsc-host") !== null) || host("alpha") !== "running",
        "beta to be marked"
      );
      document.body.appendChild(document.importNode(el("later").content, true));
      const gs = () => document.querySelector('script[src="/gamma.mjs"]');
      // A gamma that fails marks its script, not its root.
      await until(() => host("gamma") !== "none" || (gs() !== null && gs().getAttribute("data-lsc-host") !== null), "gamma to be marked");
      await sleep(200);
      return "alpha=" + host("alpha") + " beta=" + (bs().getAttribute("data-lsc-host") || "none") +
        " gamma=" + host("gamma") + " errors=" + globalThis.lscConsole.length +
        (globalThis.lscConsole.length ? " said=" + clean(globalThis.lscConsole.join(" / ")) : "");
    },
    // The sign-out channel's end hook throws as alpha unmounts: one line,
    // and the hooks after it, the paint's return the last, still run.
    async endthrows() {
      await until(() => a("count") !== null, "alpha's view");
      document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
      await until(() => host("alpha") === "unmounted", "alpha to unmount");
      await sleep(200);
      return "host=" + host("alpha") + " paint=" + text("paint") + " view=" + (a("count") !== null) +
        " errors=" + globalThis.lscConsole.length + " said=" + clean(globalThis.lscConsole.join(" / "));
    },
    async earlyrunning() {
      await until(() => a("count") !== null, "alpha's view");
      document.querySelector('script[src="/alpha.mjs"]').setAttribute("data-lsc-unmount", "");
      document.body.appendChild(document.importNode(el("late").content, true));
      const bs = () => document.querySelector('script[src="/beta.mjs"]');
      await until(() => bs() !== null && bs().getAttribute("data-lsc-host") === "failed", "beta's script to be marked failed");
      return "alpha=" + host("alpha") + " beta=" + bs().getAttribute("data-lsc-host") +
        " said=" + clean(globalThis.lscConsole.join(" / "));
    },
    async failed() {
      // An island that does not start marks its script: it never took
      // its root.
      const mark = (name) => {
        const s = document.querySelector('script[src="/' + name + '.mjs"]');
        return s === null ? "none" : s.getAttribute("data-lsc-host") || "none";
      };
      const names = ["alpha", "beta"].filter((n) => document.querySelector('script[src="/' + n + '.mjs"]') !== null);
      await until(() => names.every((n) => mark(n) === "failed"), "every island's script marked failed");
      await sleep(100);
      const roots = ["alpha", "beta"].every((r) => el(r) === null || host(r) === "none");
      return "alpha=" + mark("alpha") + " beta=" + mark("beta") + " roots_unmarked=" + roots + " said=" + clean(globalThis.lscConsole.join(" / "));
    },
    // /pagesheet (thought experiment 4 of the page sheet's design): island
    // pa's page sheet beside island pb's contained sheet, whose root is
    // slotted into a host element with a shadow root. Each lend records
    // the element's own state, so whichever closes first leaves the
    // other's lend in place. Both open, pa's closes first.
    async psboth() {
      await until(() => pa("open") !== null && pb("open") !== null, "both islands' views");
      const shell = el("shell");
      press(pb("open"));
      await until(() => !pb("sheet").hidden, "pb's sheet");
      const lent = pb("other").inert;
      press(pa("open"));
      await until(() => pa("sheet").matches(":popover-open"), "pa's page sheet");
      await sleep(50);
      const both =
        "pb_lent=" + lent + " pa_open=" + pa("sheet").getAttribute("aria-modal") + " pb_open=" + !pb("sheet").hidden +
        " shell=" + shell.inert + " hostp=" + el("hostp").inert + " pb_other=" + pb("other").inert + " pa_path=" + (pa("sheet").closest("[inert]") === null);
      press(pa("close"));
      await until(() => !pa("sheet").matches(":popover-open"), "pa's page sheet to close");
      await sleep(50);
      const one = "shell=" + shell.inert + " hostp=" + el("hostp").inert + " pb_other=" + pb("other").inert + " pb_open=" + !pb("sheet").hidden;
      press(pb("close"));
      await until(() => pb("sheet").hidden, "pb's sheet to close");
      await sleep(50);
      return both + " | " + one + " | pb_other=" + pb("other").inert + " inert=" + document.querySelectorAll("[inert]").length + " errors=" + globalThis.lscConsole.length;
    },
    // The other order: pb's sheet closes by itself (its "later", 400 ms on)
    // while pa's page sheet is open over it.
    async psorder() {
      const shell = el("shell");
      press(pb("open"));
      await until(() => !pb("sheet").hidden, "pb's sheet");
      press(pb("later"));
      press(pa("open"));
      await until(() => pa("sheet").matches(":popover-open"), "pa's page sheet");
      const lentBoth = pb("other").inert && shell.inert;
      await until(() => pb("sheet").hidden, "pb's sheet to close by itself");
      await sleep(50);
      const one = "pa_open=" + pa("sheet").matches(":popover-open") + " shell=" + shell.inert + " pb_other=" + pb("other").inert;
      press(pa("close"));
      await until(() => !pa("sheet").matches(":popover-open"), "pa's page sheet to close");
      await sleep(50);
      return "both=" + lentBoth + " | " + one + " | shell=" + shell.inert + " inert=" + document.querySelectorAll("[inert]").length + " errors=" + globalThis.lscConsole.length;
    },
    // A contained sheet that locks the page's scroll (`ui.sheet(lock_scroll:
    // true)`) in alpha, beside beta's modal: one page lock counted across
    // the islands, in both close orders, and the flag changed in place.
    async lsmodal() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      const o0 = overflow();
      a("lockon").click();
      await until(() => text("lsc-alpha-lockstate") === "locks", "alpha's lock flag");
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      const o1 = lockOf();
      document.activeElement.blur();
      b("dialogon").click();
      await until(() => b("dialog").open, "beta's dialog");
      const o2 = lockOf();
      b("dialogclose").click();
      await until(() => !b("dialog").open, "beta's dialog to close");
      await sleep(50);
      const o3 = lockOf();
      a("sheetclose").click();
      await until(() => a("sheet").hidden, "alpha's sheet to close");
      await sleep(50);
      const o4 = lockOf();
      // The other order: the sheet closes first, under beta's modal.
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      document.activeElement.blur();
      b("dialogon").click();
      await until(() => b("dialog").open, "beta's dialog");
      const o5 = lockOf();
      a("sheetclose").click();
      await until(() => a("sheet").hidden, "alpha's sheet to close");
      await sleep(50);
      const o6 = lockOf();
      b("dialogclose").click();
      await until(() => !b("dialog").open, "beta's dialog to close");
      await sleep(50);
      const o7 = lockOf();
      // In place: the page's own click on the flag, focus left in the sheet.
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      const f0 = focus();
      a("lockon").click();
      await until(() => text("lsc-alpha-lockstate") === "free", "alpha's lock flag off");
      await sleep(50);
      const o8 = lockOf() + " open=" + !a("sheet").hidden + " focus_kept=" + (focus() === f0);
      a("lockon").click();
      await until(() => text("lsc-alpha-lockstate") === "locks", "alpha's lock flag on");
      await sleep(50);
      const o9 = lockOf() + " open=" + !a("sheet").hidden + " focus_kept=" + (focus() === f0);
      a("sheetclose").click();
      await until(() => a("sheet").hidden, "alpha's sheet to close");
      await sleep(50);
      return [o0, o1, o2, o3, o4, o5, o6, o7, o8, o9, lockOf()].join(" | ") + " errors=" + globalThis.lscConsole.length;
    },
    // Alpha's lock sheet open as the page unmounts alpha, or as alpha fails:
    // the lock goes with it.
    async lsunmount() {
      await until(() => a("count") !== null, "alpha's view");
      a("lockon").click();
      await until(() => text("lsc-alpha-lockstate") === "locks", "alpha's lock flag");
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      const o1 = lockOf();
      document.querySelector('script[src="/alpha.mjs"]').dispatchEvent(new Event("lsc-unmount"));
      await until(() => host("alpha") === "unmounted", "alpha to unmount");
      await sleep(100);
      return "o1=" + o1 + " host=" + host("alpha") + " o2=" + lockOf() + " errors=" + globalThis.lscConsole.length;
    },
    async lsfail() {
      await until(() => a("count") !== null && b("count") !== null, "both islands' views");
      a("lockon").click();
      await until(() => text("lsc-alpha-lockstate") === "locks", "alpha's lock flag");
      press(a("sheeton"));
      await until(() => !a("sheet").hidden, "alpha's sheet");
      const o1 = lockOf();
      // Beta's modal opens beside it, so the page holds two locks when alpha
      // fails: alpha's alone goes, beta's stays until its modal closes.
      document.activeElement.blur();
      b("dialogon").click();
      await until(() => b("dialog").open, "beta's dialog");
      const o2 = lockOf();
      a("boom").click();
      await until(() => host("alpha") === "failed", "alpha to fail");
      await sleep(100);
      const o3 = lockOf() + " beta_open=" + b("dialog").open;
      b("dialogclose").click();
      await until(() => !b("dialog").open, "beta's dialog to close");
      await sleep(50);
      return "o1=" + o1 + " o2=" + o2 + " host=" + host("alpha") + " o3=" + o3 + " beta=" + host("beta") + " o4=" + lockOf();
    },
    // Pb's contained sheet, locking, with pa's page sheet over it: the
    // page sheet closes first, then the other order (pb's "later").
    async pslock() {
      await until(() => pa("open") !== null && pb("open") !== null, "both islands' views");
      pb("lock").click();
      await until(() => text("lsc-pb-lockstate") === "locks", "pb's lock flag");
      press(pb("open"));
      await until(() => !pb("sheet").hidden, "pb's sheet");
      const o1 = lockOf() + " pb_other=" + pb("other").inert + " pb_modal=" + pb("sheet").hasAttribute("aria-modal") + " pb_top=" + pb("sheet").hasAttribute("popover");
      press(pa("open"));
      await until(() => pa("sheet").matches(":popover-open"), "pa's page sheet");
      await sleep(50);
      const o2 = lockOf();
      press(pa("close"));
      await until(() => !pa("sheet").matches(":popover-open"), "pa's page sheet to close");
      await sleep(50);
      const o3 = lockOf() + " pb_open=" + !pb("sheet").hidden;
      press(pb("close"));
      await until(() => pb("sheet").hidden, "pb's sheet to close");
      await sleep(50);
      return [o1, o2, o3, lockOf()].join(" | ");
    },
    async pslockorder() {
      press(pb("open"));
      await until(() => !pb("sheet").hidden, "pb's sheet");
      press(pb("later"));
      press(pa("open"));
      await until(() => pa("sheet").matches(":popover-open"), "pa's page sheet");
      const o1 = lockOf();
      await until(() => pb("sheet").hidden, "pb's sheet to close by itself");
      await sleep(50);
      const o2 = lockOf() + " pa_open=" + pa("sheet").matches(":popover-open");
      press(pa("close"));
      await until(() => !pa("sheet").matches(":popover-open"), "pa's page sheet to close");
      await sleep(50);
      return [o1, o2, lockOf()].join(" | ") + " inert=" + document.querySelectorAll("[inert]").length + " errors=" + globalThis.lscConsole.length;
    },
  };
  globalThis.lscStep = async (name) => {
    try {
      return await steps[name]();
    } catch (e) {
      return "lsc-error: " + clean((e && e.stack) || e) + " console=" + clean(globalThis.lscConsole.join(" / "));
    }
  };
})();
