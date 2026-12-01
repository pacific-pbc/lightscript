// ---------------------------------------------------------------------
// The test driver of tests/dom_layers.rs (M6 U5). The test puts it into a page's module, after
// the generated code, which keeps the membrane through lsc/page's loop
// (tests/dom_layers.rs, `PAGE_SOURCE`), with
// `SCENES` (lib/ui/tests/layers' output) just above it.
// It plays U4's loop: each record the membrane gives goes through the
// scene's edges to the model's next state, whose patch list it applies.
// It plays the user with trusted input it asks the test for: it puts an
// ask where `lscNext()` gives it to the test, which does it over the
// DevTools protocol and answers with `lscReply(...)`:
//
//   key <name> [shift] [ctrl] [alt] [meta] [repeat] [win]
//                                 a key down and up, which types as on
//                                 Windows with `win` (dom_layers.rs)
//   press <x> <y>                 a left press and release at a point
//   move <x> <y> [pen]            the pointer moves to a point, a mouse
//                                 or, with `pen`, a pen hovering
//   touch <x> <y>                 a touch's tap at a point
//   touchdrag <x0> <y0> <x1> <y1> <steps> <ms>
//                                 a touch down at the first point, <steps>
//                                 moves to the second over <ms>, then up
//   mousedrag <x0> <y0> <x1> <y1> <steps> <ms>
//                                 the same with a mouse's left button
//   touchhold <x> <y>             a touch goes down and stays
//   touchto <x> <y>               the held touch moves to a point
//   touchup                       the held touch goes up
//   touchcancel                   the held touch is cancelled (pointercancel)
//   shot <name>                   a screenshot of the page, which the test
//                                 writes to $LSC_LAYERS_SHOTS/<name>.png
//                                 where that is set
//   counters                      after a GC: documents, nodes and
//                                 listeners (`Memory.getDOMCounters`)
//   viewport <width> <height>     the window's size in CSS pixels
//                                 (`Emulation.setDeviceMetricsOverride`)
//   done <hex>                    the report, then nothing more
//
// `globalThis.lscTestMode` is the scene ("menu", "modal", "nested", "sheet", "drag",
// "popup", "moves", "switch", "keys", "flow", "hint", "toast"), then "-fallback"
// where the page has no Popover API,
// "-nomove" where it has no `moveBefore`, "-mac" or "-safari" where it
// is macOS's, as Chrome or as Safari reports the platform, "-win"
// where it is Windows' and "-ios" where `userAgentData` says iOS,
// each of which plays its own checks only. The report is one line per
// check, `<name>: ok` or `<name>: FAIL <why>`, and `snapshot <json>` for
// each page the accessibility check measured (a11y.js), then `record
// <json>` for each record the membrane gave, in order.
// ---------------------------------------------------------------------
// lsc builds keep only the runtime a page's code reaches, and no
// page's code reaches the U2-era `$domTake` now: lsc/page's `page.next`
// takes a record with `dom.take(place)` (`$pageTake`) and, once its
// model has it, `dom.known()` (`$pageKnown`). This is `$domTake` through
// those two, as tests/dom_membrane/driver.js has it.
const lscDomTake = () => {
  while ($domState !== 3 && $mHead !== $mTail) {
    $pageTake($mHead);
    const e = $pageTaken;
    if (e === null) continue;
    $pageKnown();
    return Object.freeze({
      __proto__: null,
      type: e.type,
      id: e.id,
      value: e.value,
      checked: e.checked,
      key: e.key,
      shift: e.shift,
      alt: e.alt,
      ctrl: e.ctrl,
      meta: e.meta,
      seq: e.seq,
      render: e.render,
    });
  }
  return null;
};
let lscAsk = null;
let lscAskWaiter = null;
let lscAnswer = null;
globalThis.lscNext = () =>
  new Promise((resolve) => {
    if (lscAsk === null) {
      lscAskWaiter = resolve;
      return;
    }
    const a = lscAsk;
    lscAsk = null;
    resolve(a);
  });
globalThis.lscReply = (value) => {
  const r = lscAnswer;
  lscAnswer = null;
  if (r !== null) r(value);
  return "";
};
const lscHost = (ask) =>
  new Promise((resolve) => {
    lscAnswer = resolve;
    if (lscAskWaiter === null) {
      lscAsk = ask;
      return;
    }
    const w = lscAskWaiter;
    lscAskWaiter = null;
    w(ask);
  });
const lscHex = (text) => [...new TextEncoder().encode(text)].map((b) => b.toString(16).padStart(2, "0")).join("");
const lscTaken = [];
(async () => {
  const mode = globalThis.lscTestMode;
  const [scene, variant] = mode.split("-");
  const S = SCENES[scene];
  const lines = [];
  const check = (name, ok, why) => {
    lines.push(name + ": " + (ok ? "ok" : "FAIL " + (why === undefined ? "" : String(why))));
  };
  const same = (name, got, want) => check(name, got === want, "got " + JSON.stringify(got) + ", want " + JSON.stringify(want));
  const asPatches = (list) =>
    list.map(([op, id, parent, before, name, value]) => Object.freeze({ __proto__: null, op, id, parent, before, name, value }));
  const patch = (list) => $domPatch(asPatches(list));
  let state = 0;
  const records = [];
  // The app's loop: each waiting record through the model's edges.
  const settle = () => {
    for (let r = lscDomTake(); r !== null; r = lscDomTake()) {
      records.push(r);
      lscTaken.push(JSON.stringify(r));
      const edges = S.edges[String(state)] || {};
      const to = edges[r.type + " " + r.id + " " + r.key + " " + r.checked];
      if (to === undefined) continue;
      const list = S.lists[state + ">" + to];
      const out = patch(list);
      if (out !== null) check("render " + state + ">" + to, false, out);
      state = to;
    }
  };
  const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve()));
  // The browser's `toggle` and `close` come in tasks of their own, after
  // a frame or so.
  const wait = async () => {
    for (let i = 0; i < 3; i++) {
      await frame();
      settle();
    }
  };
  const model = (field) => {
    const name = S.names[String(state)];
    const at = name.split(" ").find((w) => w.startsWith(field + "="));
    return at === undefined ? "" : at.slice(field.length + 1);
  };
  // On a Windows page, the harness types AltGr's character for Ctrl and
  // Alt, as Windows does; elsewhere a chord with Ctrl types nothing.
  const key = async (name, how) => {
    await lscHost("key " + name + (how === undefined ? "" : " " + how) + (variant === "win" ? " win" : ""));
    await wait();
  };
  const pressAt = async (x, y) => {
    await lscHost("press " + x.toFixed(1) + " " + y.toFixed(1));
    await wait();
  };
  const press = async (el, fx, fy) => {
    const r = el.getBoundingClientRect();
    await pressAt(r.left + r.width * (fx === undefined ? 0.5 : fx), r.top + r.height * (fy === undefined ? 0.5 : fy));
  };
  const counters = async () => {
    const [documents, nodes, listeners] = (await lscHost("counters")).split(" ").map(Number);
    return { documents, nodes, listeners };
  };
  // The accessibility check, on each scene's own page: the state's snapshot, then the same state with a
  // fault for each rule, in the top modal or else in a box fixed to the
  // window, then with the page-wide faults and links in text (a11y.js).
  // The test has lib/ui/tests/a11y judge them all.
  const a11yCheck = (name) => {
    if (variant !== undefined) return;
    const modals = [...document.querySelectorAll(":modal")];
    const host = modals.length > 0 ? modals[modals.length - 1] : null;
    lines.push("snapshot " + lscA11ySnapshot(name));
    lines.push("snapshot " + lscA11yWithFaults(name, host));
    for (const s of lscA11yWithPageFaults(name, host)) lines.push("snapshot " + s);
  };
  const byId = (id) => document.getElementById("lsc-app-" + id);
  const active = () => document.activeElement;
  const nameOf = (el) => (el === null ? "null" : el === document.body ? "body" : el.id || el.localName);
  const inside = (outer, el) => el !== null && outer.contains(el);
  const shown = (el) => getComputedStyle(el).display !== "none";
  const doc = document.documentElement;
  const tables = () => [$mById.size, $mStack.n, $mTail - $mHead, $mLocks].join(" ");

  // The drag scene's first paint, read before the membrane mounts: the
  // closed sheet is placed by its `data-lsc-at` alone, with no script.
  let paint0 = null;
  if (scene === "drag") {
    const p0 = byId("dpanel");
    paint0 = {
      top: p0.getBoundingClientRect().top,
      frameBottom: byId("dframe").getBoundingClientRect().bottom,
      at: p0.getAttribute("data-lsc-at"),
      style: p0.getAttribute("style"),
    };
  }
  same("mount", patch(S.mount), null);
  settle();
  const outsideText = document.getElementById("outside-text");
  const outsideBtn = document.getElementById("outside");

  // macOS's keys, on a page whose setup reports a Mac, as
  // Chrome does (`-mac`) or as Safari does (`-safari`): `Mod+` is Meta, and
  // the layout's chord is Option (Alt alone), so Ctrl+Option is a chord,
  // and no character's. The scene's other checks are not macOS's, so such
  // a page plays only these.
  if (variant === "mac" || variant === "safari") {
    let prevented = null;
    window.addEventListener("keydown", (e) => {
      prevented = e.defaultPrevented;
    });
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " records " + records.length + " prevented " + prevented;
    const platform = () => (navigator.userAgentData ? navigator.userAgentData.platform : "none") + " " + navigator.platform;
    check("the page is macOS's", $mApple === true, platform());
    if (scene === "menu") {
      const btn = byId("btn");
      const menu = byId("acts");
      const current = () => menu.getAttribute("aria-activedescendant");
      await press(btn);
      check("a click on the button opens the menu", menu.matches(":popover-open") && inside(menu, active()), how());
      const before = current();
      const taken = records.length;
      await key("c", "ctrl alt");
      check("Ctrl+Option's c is no typeahead", records.length === taken && current() === before && prevented === false, how() + " active " + current());
      await key("c", "alt");
      same("Option's c is typeahead: Copy is active", current(), "lsc-app-acts-2");
      await key("Escape");
      check("Escape closes the menu", !menu.matches(":popover-open") && model("open") === "false", how());
    }
    if (scene === "keys") {
      const feedback = byId("feedback");
      const inner = byId("inner");
      const value = () => " value " + JSON.stringify(feedback.value);
      const nothing = () => {
        document.activeElement.blur();
        same("focus is on nothing", active(), document.body);
      };
      feedback.focus();
      await key("/", "meta");
      check("Mod+/ is Meta and /: in a text field it fires, and prevents the default", model("noted") === "true" && feedback.value === "" && prevented === true, how() + value());
      const typing = records.length;
      await key("/", "ctrl");
      check("Ctrl and / is not Mod+/", model("noted") === "true" && records.length === typing && prevented === false && feedback.value === "", how() + value());
      await key("[", "alt");
      check("Option's [ in a text field types itself and fires nothing", feedback.value === "[" && records.length === typing && prevented === false, how() + value());
      // Ctrl+Option types nothing on a Mac, so in a field it is the top
      // element's Ctrl+Alt+[.
      await key("[", "ctrl alt");
      check("Ctrl+Option's [ in a text field types nothing and is the top element's Ctrl+Alt+[", model("edge") === "altgr" && feedback.value === "[" && prevented === true, how() + value());
      inner.focus();
      await key("[", "alt");
      check("Option's [ fires the inner [ binding", model("edge") === "inner" && prevented === true, how());
      await key("[", "ctrl alt");
      check("Ctrl+Option's [ is the top element's Ctrl+Alt+[, not the inner [", model("edge") === "altgr" && prevented === true, how());
      nothing();
      await key("[", "alt");
      check("Option's [ with focus on nothing folds the rail", model("folded") === "true" && prevented === true, how());
      await key("k");
      check("k with focus on nothing fires", model("edge") === "k", how());
      await key("[", "ctrl alt");
      check("and Ctrl+Option's [ there is the top element's Ctrl+Alt+[", model("edge") === "altgr" && model("folded") === "true", how());
      await key("/", "meta");
      check("and Mod+/ there notes", model("noted") === "false" && prevented === true, how());
    }
    return lines;
  }

  // Apple's by `userAgentData`'s exact `iOS`, with a
  // `navigator.platform` that is not; the page plays only this.
  if (variant === "ios") {
    check("the page is Apple's", $mOs === 1 && $mApple === true, navigator.platform);
    return lines;
  }

  // Windows' keys, on a page whose setup reports Windows as
  // Chrome does there: AltGr comes as Ctrl and Alt and types its
  // character, so Ctrl and Alt is the layout's chord, which it is not on
  // the scene's Linux page. Such a page plays only these.
  if (variant === "win") {
    let prevented = null;
    window.addEventListener("keydown", (e) => {
      prevented = e.defaultPrevented;
    });
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " records " + records.length + " prevented " + prevented;
    check("the page is Windows'", $mOs === 2 && $mApple === false, navigator.platform);
    const feedback = byId("feedback");
    const inner = byId("inner");
    feedback.focus();
    const typing = records.length;
    await key("[", "ctrl alt");
    check("AltGr's [ in a text field fires nothing, and its default runs", records.length === typing && prevented === false, how());
    inner.focus();
    await key("[", "ctrl alt");
    check("AltGr's [ fires the inner [ binding", model("edge") === "inner" && prevented === true, how());
    await key("k");
    check("k there is the top element's", model("edge") === "k", how());
    const alone = records.length;
    await key("[", "alt");
    check("Alt and [ fires nothing", records.length === alone && model("edge") === "k" && prevented === false, how());
    document.activeElement.blur();
    same("focus is on nothing", active(), document.body);
    await key("[", "ctrl alt");
    check("AltGr's [ with focus on nothing is the top element's Ctrl+Alt+[", model("edge") === "altgr" && prevented === true, how());
    return lines;
  }

  if (scene === "menu") {
    const btn = byId("btn");
    const menu = byId("acts");
    const other = byId("other");
    const fallback = variant === "fallback";
    const isOpen = () => (fallback ? !menu.hidden : menu.matches(":popover-open"));
    const how = () => "open=" + isOpen() + " model " + S.names[String(state)] + " focus " + nameOf(active());
    const step = async (n, name, act, want) => {
      await act();
      check("verify-46 step " + n + ": " + name, isOpen() === want && model("open") === String(want), how());
    };
    const safariOpen = async () => {
      if (active() !== null) active().blur();
      btn.click();
      await wait();
      if (active() !== null) active().blur();
    };
    check("a closed popover is held at display none", !shown(menu) && menu.style.getPropertyPriority("display") === "important", getComputedStyle(menu).display);
    // The hold is `transition-property` alone, so the view's timing stays.
    const timing = () => menu.style.getPropertyValue("transition-duration") + " " + menu.style.getPropertyValue("transition-property") + " " + menu.style.getPropertyPriority("transition-property");
    same("and held at transition-property none, the view's timing kept", timing(), "4s none important");
    await step(1, "a click on the button opens the menu", () => press(btn), true);
    check("focus moves into the menu", inside(menu, active()), nameOf(active()));
    if (!fallback) {
      const b = btn.getBoundingClientRect();
      const m = menu.getBoundingClientRect();
      check("the menu is placed below its button, start edges aligned", Math.abs(m.top - b.bottom) <= 1 && Math.abs(m.left - b.left) <= 1, JSON.stringify([b.bottom, b.left, m.top, m.left]));
    }
    a11yCheck("an open menu");
    await step(2, "Escape closes it", () => key("Escape"), false);
    same("and focus goes back to the button", active(), btn);
    check("once closed, page CSS with an exit transition does not show it", !shown(menu), getComputedStyle(menu).display);
    same("held again, with the view's timing", timing(), "4s none important");
    await step(3, "reopen", () => press(btn), true);
    same("an open menu has the view's timing and no hold", timing(), "4s  ");
    await step(4, "a click inside the menu keeps it open", () => press(menu, 0.5, 0.2), true);
    await step(5, "a click elsewhere in the shell closes it", () => press(other), false);
    await step(6, "reopen", () => press(btn), true);
    await step(7, "a click on the page's text outside the root closes it", () => press(outsideText), false);
    await step(8, "reopen", () => press(btn), true);
    await step(9, "a click on the page's button outside the root closes it", () => press(outsideBtn), false);
    await step(10, "reopen", () => press(btn), true);
    await step(11, "Shift+Tab out of the menu closes it", () => key("Tab", "shift"), false);
    await step(12, "a typed a is typeahead, not a toggle", async () => {
      await press(btn);
      await key("a");
    }, true);
    same("typeahead makes Archive active", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-0");
    // Linux's Ctrl+Alt+c is a chord, not typeahead: its AltGr types with no
    // Ctrl or Alt, as a plain key (Windows' AltGr is
    // typeahead).
    await key("c", "ctrl alt");
    same("Ctrl+Alt+c is no typeahead on Linux", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-0");
    await key("c");
    same("c makes Copy active", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-2");
    await key("Escape");
    await step(13, "[Safari] opened with focus on the body", safariOpen, true);
    await step(14, "[Safari] Escape with focus on the body closes it", () => key("Escape"), false);
    same("[Safari] and focus goes to the button last clicked", active(), btn);
    await step(15, "[Safari] a click on the page's text outside the root closes it", async () => {
      await safariOpen();
      await press(outsideText);
    }, false);
    // The menu's keys, and its button's second click.
    await press(btn);
    await key("ArrowDown");
    await key("ArrowDown");
    same("ArrowDown twice: Block", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-1");
    await key("Enter");
    check("Enter on a disabled item picks nothing", isOpen() && model("picked") === "", how());
    await key("ArrowDown", "repeat");
    same("a held ArrowDown repeats", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-2");
    await key("d");
    same("d: Delete", menu.getAttribute("aria-activedescendant"), "lsc-app-acts-3");
    await key("Space");
    check("Space picks Delete and closes the menu", !isOpen() && byId("picked").textContent === "picked Delete", how());
    same("focus back on the button", active(), btn);
    // Where the membrane closes it too: a press on its anchor is the click's.
    await press(btn);
    await press(btn);
    check("the button's second click closes the menu, once", !isOpen() && model("open") === "false", how());
    if (!fallback) {
      // A popover the browser owns: a press on its `popovertarget` button
      // moves focus out of it at mousedown, as a menu's button does.
      const tipBtn = byId("tipBtn");
      const tip = byId("tip");
      await press(tipBtn);
      check("a popovertarget button opens its popover", tip.matches(":popover-open"), how());
      a11yCheck("a popovertarget popover");
      await press(tipBtn);
      check("and its second press closes it, once", !tip.matches(":popover-open"), how());
      // A popover hung from its button's end edge, 4px below it, and
      // above it with the gap where the window has no room below:
      // through CSS, and measured
      // in "menu-noanchor".
      const endBtn = byId("endBtn");
      const ends = byId("ends");
      const hangs = (above) => {
        const b = endBtn.getBoundingClientRect();
        const e = ends.getBoundingClientRect();
        const off = above ? b.top - 4 - e.bottom : e.top - b.bottom - 4;
        return [Math.abs(e.right - b.right) <= 1 && Math.abs(off) <= 1 && e.width > b.width + 50, JSON.stringify([b.top, b.bottom, b.right, b.width, e.top, e.bottom, e.right, e.width])];
      };
      // Chrome places it through CSS, with the popover's own direction's
      // start and end; "menu-noanchor" measures.
      if (variant === undefined) check("the engine places a popover through CSS", $mAnchorCss === true, String($mAnchorCss));
      await press(endBtn);
      check("an end-aligned popover opens", ends.matches(":popover-open") && model("pop") === "true", how());
      check("it hangs 4px below its button, end edges aligned", ...hangs(false));
      const eh = ends.getBoundingClientRect().height;
      same("its button says it is open, and names it", endBtn.getAttribute("aria-expanded") + " " + endBtn.getAttribute("aria-controls"), "true " + ends.id);
      a11yCheck("an open end-aligned popover");
      await press(endBtn);
      check("its button's second press closes it, once", !ends.matches(":popover-open") && model("pop") === "false", how());
      same("and says so", endBtn.getAttribute("aria-expanded"), "false");
      // A popover right to left in a box left to right: its own end edge
      // is its left one, through CSS as when measured.
      const rtlBtn = byId("rtlBtn");
      const rtls = byId("rtls");
      await press(rtlBtn);
      const rb = rtlBtn.getBoundingClientRect();
      const re = rtls.getBoundingClientRect();
      check(
        "right to left, an end-aligned popover hangs 4px below its button, left edges aligned",
        rtls.matches(":popover-open") && model("rtl") === "true" && Math.abs(re.left - rb.left) <= 1 && Math.abs(re.top - rb.bottom - 4) <= 1 && re.width > rb.width + 50,
        JSON.stringify([rb.left, rb.right, rb.bottom, re.left, re.right, re.top, re.width]),
      );
      // Its direction turned left to right while it is open, with no
      // render, as a media query turns it: a resize places it again.
      rtls.style.direction = "ltr";
      window.dispatchEvent(new Event("resize"));
      await wait();
      const rb2 = rtlBtn.getBoundingClientRect();
      const re2 = rtls.getBoundingClientRect();
      check("turned left to right while open, a resize hangs it by its right edge", Math.abs(re2.right - rb2.right) <= 1, JSON.stringify([rb2.left, rb2.right, re2.left, re2.right]));
      rtls.style.direction = "";
      await press(rtlBtn);
      check("and its button's second press closes it", !rtls.matches(":popover-open") && model("rtl") === "false", how());
      // A popover whose writing mode is vertical, left to right, on a page
      // whose writing mode is not: its end edge is still its right one,
      // through CSS as when measured. Its height is set, so that
      // it fits below its button.
      ends.style.writingMode = "vertical-rl";
      ends.style.height = "120px";
      await press(endBtn);
      check("a vertical popover hangs 4px below its button, end edges aligned", ends.matches(":popover-open") && hangs(false)[0], hangs(false)[1] + " window " + innerHeight);
      await press(endBtn);
      check("and closes", !ends.matches(":popover-open") && model("pop") === "false", how());
      ends.style.writingMode = ends.style.height = "";
      // Room above and too little below: the page outside the root moves
      // the root down a window's height, and the window scrolls the button
      // to its foot, with room below for the popover and one gap, not its
      // gap on both sides, so it flips on its margin box.
      const spacer = document.createElement("div");
      spacer.style.height = innerHeight + "px";
      document.body.prepend(spacer);
      window.scrollTo(0, endBtn.getBoundingClientRect().bottom + scrollY - innerHeight + eh + 6);
      await wait();
      const y0 = scrollY;
      const room = innerHeight - endBtn.getBoundingClientRect().bottom;
      await press(endBtn);
      check("near the window's foot it opens above its button, the gap kept", hangs(true)[0], hangs(true)[1] + " window " + innerHeight + " room " + room + " for " + eh);
      check("and the page does not scroll as focus goes into it", scrollY === y0, y0 + " then " + scrollY);
      await press(endBtn);
      check("and closes", !ends.matches(":popover-open") && model("pop") === "false", how());
      spacer.remove();
      window.scrollTo(0, 0);
      await wait();
    } else {
      // Without the Popover API the menu opens unplaced, in the flow
      // near the window's foot, focus going into it
      // scrolls it into view.
      const spacer = document.createElement("div");
      spacer.style.height = innerHeight + "px";
      document.body.prepend(spacer);
      window.scrollTo(0, btn.getBoundingClientRect().bottom + scrollY - innerHeight + 8);
      await wait();
      await press(btn);
      const f = active().getBoundingClientRect();
      check("near the window's foot, focus going in scrolls the open menu into view", isOpen() && inside(menu, active()) && f.top >= 0 && f.bottom <= innerHeight, JSON.stringify([f.top, f.bottom, innerHeight]));
      await key("Escape");
      spacer.remove();
      window.scrollTo(0, 0);
      await wait();
    }
    // 100 opens and closes leave no listener and no record behind.
    const before = await counters();
    const tablesBefore = tables();
    let bad = 0;
    for (let i = 0; i < 100; i++) {
      await press(btn);
      if (!isOpen()) bad++;
      await key("Escape");
      if (isOpen()) bad++;
    }
    const after = await counters();
    same("100 opens and closes, each as asked", bad, 0);
    same("leave no listener behind", after.listeners, before.listeners);
    check("and no node", after.nodes <= before.nodes, before.nodes + " then " + after.nodes);
    same("nor anything in the membrane's tables", tables(), tablesBefore);
  }

  if (scene === "modal") {
    const openBtn = byId("open");
    const dlg = byId("dlg");
    const more = byId("more");
    const pop = byId("pop");
    const ask = byId("ask");
    const confirm = byId("confirm");
    const modal = (d) => d.open && d.matches(":modal");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active());
    check("page CSS that shows a closed dialog does not", !shown(dlg) && !shown(pop) && !shown(confirm), getComputedStyle(dlg).display);
    // The view gives the dialog a timing too, which its hold keeps.
    const dlgTiming = () => dlg.style.getPropertyValue("transition-duration") + " " + dlg.style.getPropertyValue("transition-property") + " " + dlg.style.getPropertyPriority("transition-property");
    same("a closed dialog is held at transition-property none, the view's timing kept", dlgTiming(), "3s none important");
    const scrolls = innerWidth > doc.clientWidth;
    check("the page shows a scrollbar, whose width the lock must keep", scrolls, innerWidth + " " + doc.clientWidth);
    const width = document.body.getBoundingClientRect().width;
    await press(openBtn);
    check("a click opens the modal, focus inside it", modal(dlg) && inside(dlg, active()), how());
    same("an open dialog has the view's timing and no hold", dlgTiming(), "3s  ");
    check("the page does not scroll behind it", getComputedStyle(doc).overflow === "hidden", getComputedStyle(doc).overflow);
    same("and its body keeps its width" + (scrolls ? ", where it shows a scrollbar" : ""), document.body.getBoundingClientRect().width, width);
    a11yCheck("an open modal");
    // Tab never reaches the page behind a modal.
    const seen = [];
    for (const how2 of [undefined, "shift"]) {
      for (let i = 0; i < 8; i++) {
        await key("Tab", how2);
        const a = active();
        seen.push(nameOf(a));
        if (!(a === null || a === document.body || inside(dlg, a))) check("Tab stays in the modal", false, seen.join(" "));
      }
    }
    check("Tab moves in the modal and nowhere else", seen.includes("lsc-app-done") && seen.includes("lsc-app-ask"), seen.join(" "));
    await key("Escape");
    check("Escape closes it", !dlg.open && model("open") === "false", how());
    check("once closed, page CSS with an exit transition does not show it", !shown(dlg), getComputedStyle(dlg).display);
    same("held again, with the view's timing", dlgTiming(), "3s none important");
    same("focus goes back to its opener", active(), openBtn);
    same("the page scrolls again, as it was", [doc.style.getPropertyValue("overflow"), doc.style.getPropertyValue("scrollbar-gutter"), document.body.getBoundingClientRect().width].join(), ",," + width);
    // A popover in the modal: Escape closes the top layer only.
    await press(openBtn);
    await press(more);
    check("a popover in the modal opens", pop.matches(":popover-open") && modal(dlg) && inside(pop, active()), how());
    a11yCheck("a popover in a modal");
    await key("Escape");
    check("Escape closes the popover, not the modal", !pop.matches(":popover-open") && modal(dlg) && model("pop") === "false", how());
    check("once closed, page CSS does not show the popover", !shown(pop), getComputedStyle(pop).display);
    same("focus back on its button", active(), more);
    await key("Escape");
    check("Escape again closes the modal", !dlg.open && active() === openBtn, how());
    // A modal in the modal.
    await press(openBtn);
    await press(ask);
    check("a modal in the modal opens", modal(confirm) && inside(confirm, active()), how());
    a11yCheck("a modal in a modal");
    for (let i = 0; i < 4; i++) {
      await key("Tab");
      const a = active();
      if (!(a === null || a === document.body || inside(confirm, a))) check("Tab stays in the inner modal", false, nameOf(a));
    }
    await key("Escape");
    check("Escape closes the inner modal only", !confirm.open && modal(dlg) && active() === ask, how());
    await key("Escape");
    check("then the outer", !dlg.open && active() === openBtn, how());
    // A press on the backdrop closes it; one on its own box does not.
    await press(openBtn);
    const d = dlg.getBoundingClientRect();
    await pressAt(d.left + 2, d.top + 2);
    check("a press on the modal's own box keeps it open", modal(dlg), how());
    await pressAt(4, 4);
    check("a press on its backdrop closes it", !dlg.open && model("open") === "false", how());
    same("focus back on its opener", active(), openBtn);
    // The page closes it, and a model that ignores the close reopens it.
    await press(byId("ignore"));
    await press(openBtn);
    if (typeof dlg.requestClose === "function") dlg.requestClose();
    else dlg.close();
    await wait();
    check("a modal the browser closes is a close record", records.length > 0 && records[records.length - 1].type === "close", JSON.stringify(records[records.length - 1]));
    check("which a model that ignores it reopens", modal(dlg) && model("open") === "true", how());
    await key("Escape");
    check("Escape too", modal(dlg) && records[records.length - 1].type === "close", how());
    await press(byId("done"));
    await press(byId("ignore"));
    check("the view closes it", !dlg.open && model("ignore") === "false", how());
    // A layer the page closes takes the layers it holds with it.
    await press(openBtn);
    await press(more);
    const k = records.length;
    dlg.close();
    await wait();
    const got = records.slice(k).map((r) => r.type + (r.type === "toggle" ? ":" + r.checked : ""));
    same("a close of the modal cascades, inner first", got.join(" "), "toggle:false close");
    check("both closed, as the model says", !dlg.open && !pop.matches(":popover-open") && model("open") === "false" && model("pop") === "false", how());
    // Safari: a click does not focus the button, so focus is on the body.
    if (active() !== null) active().blur();
    openBtn.click();
    await wait();
    if (active() !== null) active().blur();
    await key("Escape");
    check("[Safari] Escape with focus on the body closes it", !dlg.open, how());
    same("[Safari] and focus goes to the button last clicked", active(), openBtn);
    const before = await counters();
    const tablesBefore = tables();
    let bad = 0;
    for (let i = 0; i < 100; i++) {
      await press(openBtn);
      if (i % 10 === 0) {
        await press(more);
        await key("Escape");
      }
      if (!modal(dlg)) bad++;
      await key("Escape");
      if (dlg.open) bad++;
    }
    const after = await counters();
    same("100 opens and closes, each as asked", bad, 0);
    same("leave no listener behind", after.listeners, before.listeners);
    check("and no node", after.nodes <= before.nodes, before.nodes + " then " + after.nodes);
    same("nor anything in the membrane's tables", tables(), tablesBefore);
  }

  if (scene === "nested") {
    // Two modals the first render opens, with no user activation: HTML
    // puts their close watchers in one group, which one Escape would close
    // whole.
    const dlg = byId("dlg");
    const confirm = byId("confirm");
    const modal = (d) => d.open && d.matches(":modal");
    const how = () => "dlg " + dlg.open + " confirm " + confirm.open + " model " + S.names[String(state)] + " focus " + nameOf(active());
    check("the first render opens both modals, focus in the inner", modal(dlg) && modal(confirm) && inside(confirm, active()), how());
    a11yCheck("two modals a first render opened");
    await key("Escape");
    check("one Escape closes the inner modal only", !confirm.open && modal(dlg) && model("confirm") === "false" && model("open") === "true", how());
    await key("Escape");
    check("a second closes the outer", !dlg.open && model("open") === "false", how());
  }

  if (scene === "sheet") {
    const openSheet = byId("openSheet");
    const sheet = byId("sheet");
    const nav = byId("nav");
    const main = byId("main");
    const mark = byId("mark");
    const shut = byId("shut");
    const unmark = byId("unmark");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active());
    check("a closed sheet is hidden, page CSS or not", sheet.hidden && !shown(sheet), getComputedStyle(sheet).display);
    await press(openSheet);
    check("a click opens the sheet, focus inside it", shown(sheet) && inside(sheet, active()), how());
    check("the rest of its frame is inert", nav.inert && main.inert && !sheet.inert, [nav.inert, main.inert].join());
    check("the page outside its frame is not", !unmark.inert && !unmark.closest("[inert]"));
    a11yCheck("an open sheet");
    const seen = [];
    for (let i = 0; i < 4; i++) {
      await key("Tab");
      seen.push(nameOf(active()));
    }
    check("Tab goes round the sheet", seen.every((s) => inside(sheet, document.getElementById(s))) && seen.includes("lsc-app-mark"), seen.join(" "));
    shut.focus();
    await key("Tab");
    same("from its last element to its first", active(), mark);
    await key("Tab", "shift");
    same("and back", active(), shut);
    await key("Escape");
    check("Escape closes it", !shown(sheet) && model("open") === "false", how());
    check("its frame is usable again", !nav.inert && !main.inert);
    same("focus back on its opener", active(), openSheet);
    // verify-46's Escape with focus on the body, for a sheet.
    await press(openSheet);
    await press(outsideText);
    check("a press on plain text outside it leaves it open, focus on the body", shown(sheet) && active() === document.body, how());
    await key("Escape");
    check("Escape with focus on the body closes it", !shown(sheet) && model("open") === "false", how());
    same("and focus goes back to its opener", active(), openSheet);
    // A popover of the page's own, opened over the sheet: that Escape is
    // the page's, and the next one the sheet's.
    await press(openSheet);
    const pagePop = document.createElement("div");
    pagePop.setAttribute("popover", "auto");
    pagePop.textContent = "the page's own";
    document.body.append(pagePop);
    pagePop.showPopover();
    await key("Escape");
    check("Escape closes the page's own popover over the sheet, not the sheet", !pagePop.matches(":popover-open") && shown(sheet) && model("open") === "true", how());
    await key("Escape");
    check("and the next Escape the sheet", !shown(sheet) && model("open") === "false", how());
    pagePop.remove();
    // One the browser reads as manual (a value it does not know) does
    // not close on Escape, so that Escape stays the sheet's.
    await press(openSheet);
    const pageManual = document.createElement("div");
    pageManual.setAttribute("popover", "bogus");
    document.body.append(pageManual);
    pageManual.showPopover();
    await key("Escape");
    check("a page's manual popover leaves Escape to the sheet", !shown(sheet) && model("open") === "false" && pageManual.matches(":popover-open"), how());
    pageManual.hidePopover();
    pageManual.remove();
    await press(openSheet);
    const s = sheet.getBoundingClientRect();
    await pressAt(s.left + 6, s.top + 6);
    check("a press on its scrim closes it", !shown(sheet) && model("open") === "false", how());
    same("focus back on its opener", active(), openSheet);
    await press(openSheet);
    await press(mark);
    check("the view makes the folders inert while the sheet is open", nav.inert && model("marked") === "true", how());
    await key("Escape");
    check("they stay inert once it closes", nav.inert && !main.inert, [nav.inert, main.inert].join());
    await press(unmark);
    check("until the view says so", !nav.inert, how());
    // The sheet was written beside its button and lifted into the frame:
    // the page holds it as the
    // frame's last child, and no mark of it.
    const frameEl = byId("frame");
    check("the lifted sheet is the frame's last child", sheet.parentElement === frameEl && frameEl.lastElementChild === sheet && !main.contains(sheet));
    check("and its mark is not in the page", !sheet.hasAttribute("lift"));
    // A sheet over the window is a modal dialog drawn as one: from a
    // root that is not the window, it sits at the window's foot, its
    // backdrop covers the page outside the root, and a press there or
    // Escape closes it, focus going back.
    const openWin = byId("openWin");
    const win = byId("win");
    const rootBox = document.getElementById("app").getBoundingClientRect();
    await press(openWin);
    check("a window sheet opens as a modal, focus inside it", win.matches(":modal") && inside(win, active()), how());
    const w = win.getBoundingClientRect();
    check("it sits at the window's foot, wider than the root", Math.abs(w.bottom - innerHeight) <= 1 && w.left < rootBox.left && w.right > rootBox.right, JSON.stringify([w.left, w.right, w.bottom, innerHeight, rootBox.left, rootBox.right]));
    const t = outsideText.getBoundingClientRect();
    same("its backdrop covers the page's text outside the root", document.elementFromPoint(t.left + 4, t.top + 4), win);
    a11yCheck("an open window sheet");
    await press(outsideText);
    check("a press there closes it", !win.open && model("pop") === "false", how());
    same("focus back on its opener", active(), openWin);
    await press(openWin);
    await key("Escape");
    check("Escape closes it too", !win.open && model("pop") === "false", how());
    same("and focus goes back", active(), openWin);
    const before = await counters();
    const tablesBefore = tables();
    let bad = 0;
    for (let i = 0; i < 100; i++) {
      await press(openSheet);
      if (!shown(sheet) || !nav.inert) bad++;
      await key("Escape");
      if (shown(sheet) || nav.inert) bad++;
    }
    const after = await counters();
    same("100 opens and closes, each as asked", bad, 0);
    same("leave no listener behind", after.listeners, before.listeners);
    same("nor anything in the membrane's tables", tables(), tablesBefore);
  }

  if (scene === "popup") {
    const q = byId("q");
    const pop = byId("pop");
    const after = byId("after");
    const isOpen = () => pop.matches(":popover-open");
    const how = () => "open=" + isOpen() + " model " + S.names[String(state)] + " focus " + nameOf(active());
    await press(q);
    same("a click puts focus in the field", active(), q);
    await key("ArrowDown");
    check("ArrowDown opens its popup, focus left in the field", isOpen() && active() === q, how());
    same("its first option active", q.getAttribute("aria-activedescendant"), "lsc-app-hits-0");
    const f = q.getBoundingClientRect();
    const p = pop.getBoundingClientRect();
    check("the popup is placed below the field", Math.abs(p.top - f.bottom) <= 1 && Math.abs(p.left - f.left) <= 1, JSON.stringify([f.bottom, f.left, p.top, p.left]));
    a11yCheck("an open combobox");
    await press(q);
    check("a click on its field keeps it open", isOpen() && active() === q, how());
    await key("ArrowDown", "repeat");
    await key("ArrowDown");
    same("ArrowDown twice: Cherry", q.getAttribute("aria-activedescendant"), "lsc-app-hits-2");
    await key("Enter");
    check("Enter on a disabled option picks nothing", isOpen() && q.value === "", how());
    await key("ArrowDown");
    await key("Enter");
    check("Enter picks Date and closes the popup", !isOpen() && q.value === "Date" && active() === q, how());
    // A pick by pointer, as an emoji completion's: focus stays in the field.
    await key("ArrowDown");
    await press(byId("hits-2"));
    check("a press on a disabled option keeps the popup open, focus in the field", isOpen() && active() === q && q.value === "Date", how());
    await press(byId("hits-1"));
    check("a press on an option picks it and closes the popup, focus in the field", !isOpen() && q.value === "Banana" && active() === q, how());
    await key("ArrowDown");
    await key("Escape");
    check("Escape closes it, focus left in the field", !isOpen() && active() === q && model("open") === "false", how());
    await key("ArrowDown");
    await key("Tab");
    check("focus leaving the field closes it", !isOpen() && active() === after && model("open") === "false", how());
  }

  if (scene === "moves") {
    const dlgA = byId("dlgA");
    const popB = byId("popB");
    const shuffle = byId("shuffle");
    const shuffleB = byId("shuffleB");
    const order = () => [...document.querySelectorAll("ul.rows > li > span")].map((s) => s.textContent.slice(4)).join("");
    const how = () => "order " + order() + " model " + S.names[String(state)] + " focus " + nameOf(active());
    // Whether the last render's list moved the row that holds `el`.
    let lastList = [];
    const movedRow = (el) => lastList.some(([op, id]) => op === "move" && id === $mInfo(el.closest("li")).id);
    const shuffleWith = async (button) => {
      const from = state;
      await press(button);
      lastList = S.lists[from + ">" + state] || [];
    };
    await press(byId("openA"));
    check("row a's modal opens", dlgA.matches(":modal") && inside(dlgA, active()), how());
    a11yCheck("a modal in a row");
    shuffle.focus();
    await shuffleWith(shuffle);
    check("its row moves", order() === "bcda" && movedRow(dlgA), how());
    check("and it stays open, modal, focus kept", dlgA.matches(":modal") && active() === shuffle, how());
    await shuffleWith(shuffle);
    check("back again", order() === "abcd" && movedRow(dlgA) && dlgA.matches(":modal") && active() === shuffle, how());
    await press(byId("doneA"));
    check("then closes", !dlgA.open, how());
    await press(byId("openB"));
    check("row b's popover opens", popB.matches(":popover-open"), how());
    a11yCheck("a popover in a row");
    shuffleB.focus();
    await shuffleWith(shuffleB);
    check("its row moves, and it stays open, focus kept", order() === "acdb" && movedRow(popB) && popB.matches(":popover-open") && active() === shuffleB, how());
    await key("Escape");
    check("Escape closes it", !popB.matches(":popover-open") && model("pop") === "false", how());
  }
  if (scene === "switch") {
    // `ui.switch` (F8): Radix's Switch,
    // ported. The rows are its labels, as an app's are.
    const sw = byId("wifi");
    const bt = byId("bt");
    const knob = sw.firstElementChild;
    const how = () => "aria-checked " + sw.getAttribute("aria-checked") + " model " + S.names[String(state)] + " focus " + nameOf(active());
    const isOn = (want) =>
      sw.getAttribute("aria-checked") === String(want) &&
      sw.dataset.state === (want ? "checked" : "unchecked") &&
      knob.dataset.state === sw.dataset.state &&
      model("on") === String(want);
    check("a switch is a button with role switch, off", sw.localName === "button" && sw.type === "button" && sw.getAttribute("role") === "switch" && isOn(false), how());
    check("named by its label, and labelled by its row", sw.getAttribute("aria-label") === "Wi-Fi" && sw.labels.length === 1, how());
    a11yCheck("a switch that is off");
    await press(sw);
    check("a press turns it on", isOn(true), how());
    same("and focuses it", active(), sw);
    a11yCheck("a switch that is on");
    await press(sw);
    check("a second press turns it off", isOn(false), how());
    await key("Space");
    check("Space turns it on", isOn(true), how());
    await key("Enter");
    check("Enter turns it off", isOn(false), how());
    await press(byId("rowText"));
    check("a press on its row's text turns it on", isOn(true), how());
    await press(knob);
    check("a press on its thumb turns it off", isOn(false), how());
    await press(knob);
    same("the view follows the model", byId("said").textContent, "Wi-Fi is on");
    // Two presses before a render: each sends the message, and the
    // update flips it twice, as Radix's `setChecked(prev => !prev)`.
    const before = records.length;
    sw.click();
    sw.click();
    await wait();
    check("two presses before a render flip it twice", records.length === before + 2 && isOn(true), how());
    const taken = records.length;
    await press(bt);
    await press(byId("btText"));
    check("a disabled switch takes no press, on it or on its row", records.length === taken && bt.getAttribute("aria-checked") === "false", how());
    sw.focus();
    await key("Tab");
    same("and Tab passes it by", active(), byId("after"));
    a11yCheck("a switch beside a disabled one");
  }
  if (scene === "keys") {
    // Punctuation keys (F29): an app's
    // `[` folds its rail from anywhere but a field, where it types itself.
    const first = byId("first");
    const feedback = byId("feedback");
    const notes = byId("notes");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " records " + records.length;
    first.focus();
    await key("[");
    check("[ on a button folds the rail", model("folded") === "true" && byId("rail").textContent === "Rail folded", how());
    await key("[");
    check("and [ again opens it", model("folded") === "false", how());
    await key("?", "shift");
    check("? with its Shift shows the shortcuts", model("help") === "true", how());
    await key("?", "shift");
    a11yCheck("a shell with key bindings");
    const taken = records.length;
    feedback.focus();
    await key("[");
    check("[ in a text field types itself and folds nothing", feedback.value === "[" && model("folded") === "false" && records.length === taken, how() + " value " + JSON.stringify(feedback.value));
    await key("?", "shift");
    check("and so does ?", feedback.value === "[?" && model("help") === "false" && records.length === taken, how() + " value " + JSON.stringify(feedback.value));
    await key("/", "ctrl");
    check("Mod+/ in the field still fires, and types nothing", model("noted") === "true" && feedback.value === "[?", how() + " value " + JSON.stringify(feedback.value));
    notes.focus();
    await key("[");
    check("[ in a textarea types itself", notes.value === "[" && model("folded") === "false", how() + " value " + JSON.stringify(notes.value));
    // Focus on nothing, as after a press on plain text: the view's top
    // element's bindings are the page's shortcuts, as an app's window
    // listener is.
    notes.blur();
    same("focus is on nothing", active(), document.body);
    await key("[");
    check("[ with focus on nothing folds the rail", model("folded") === "true", how());
    await key("?", "shift");
    check("and ? shows the shortcuts", model("help") === "true", how());
    await key("Escape");
    check("Escape there sends no binding", model("folded") === "true" && model("help") === "true", how());
    const own = records.length;
    outsideBtn.focus();
    await key("[");
    check("[ on the page's own button is the page's", model("folded") === "true" && records.length === own, how());
    // What a field types and the page path leaves the browser. A
    // window listener sees each key last, and whether its default went.
    let prevented = null;
    const seen = (e) => {
      prevented = e.defaultPrevented;
    };
    window.addEventListener("keydown", seen);
    const nothing = () => {
      document.activeElement.blur();
      same("focus is on nothing", active(), document.body);
    };
    first.focus();
    await key("k");
    check("k on a button fires", model("edge") === "k", how());
    await key("End");
    check("End on a button fires", model("edge") === "end" && prevented === true, how());
    await key("Escape");
    check("Escape on a button fires, and its default runs", model("edge") === "esc" && prevented === false, how());
    await key("Tab");
    check("Tab on a button fires, and moves focus", model("edge") === "tab" && active() !== first, how());
    feedback.value = "";
    feedback.focus();
    const typing = records.length;
    await key("k");
    check("k in a text field types itself and fires nothing", feedback.value === "k" && records.length === typing && prevented === false, how() + " value " + JSON.stringify(feedback.value));
    // Linux sends AltGr as a modifier of its own, which types `[` with no
    // Ctrl or Alt (so it is `[` here), and Ctrl and Alt types nothing: a
    // Ctrl+Alt+[ is a chord, in a field too (Windows' page
    // plays AltGr as Ctrl and Alt).
    await key("[", "ctrl alt");
    check("Ctrl+Alt+[ in a text field types nothing and is the top element's", model("edge") === "altgr" && feedback.value === "k" && prevented === true, how());
    nothing();
    await key("k");
    await key("[", "ctrl alt");
    check("Ctrl+Alt+[ with focus on nothing fires", model("edge") === "altgr", how());
    // A [ binding with no chord takes no Ctrl+Alt+[ off Windows, and Alt
    // alone is a chord off macOS, not the layout's.
    const inner = byId("inner");
    inner.focus();
    await key("k");
    await key("[", "ctrl alt");
    check("Ctrl+Alt+[ is the top element's, not the inner [ binding", model("edge") === "altgr" && prevented === true, how());
    await key("k");
    check("k there is the top element's", model("edge") === "k", how());
    const alone = records.length;
    await key("[", "alt");
    check("Alt and [ fires nothing off macOS", records.length === alone && model("edge") === "k" && prevented === false, how());
    await key("[");
    check("and [ fires the inner binding", model("edge") === "inner", how());
    nothing();
    await key("k");
    check("k with focus on nothing fires", model("edge") === "k" && prevented === true, how());
    const top = scrollY;
    await key("End");
    check("End with focus on nothing scrolls the page and fires nothing", model("edge") === "k" && prevented === false && scrollY > top, how() + " scrollY " + scrollY);
    scrollTo(0, 0);
    await key("Escape");
    check("Escape with focus on nothing fires nothing", model("edge") === "k" && prevented === false, how());
    await key("Tab");
    check("Tab with focus on nothing fires nothing", model("edge") === "k" && prevented === false, how());
    // A key the page took first, a modal of the page's, an open layer of
    // the view's, and a view the page hides or makes inert fire nothing,
    // though the key reaches the page.
    const quiet = async (name) => {
      const before = records.length;
      prevented = null;
      await key("[");
      check(name, records.length === before && prevented === false, how() + " prevented " + prevented);
    };
    const take = (e) => {
      if (e.key === "[") e.preventDefault();
    };
    window.addEventListener("keydown", take, true);
    nothing();
    const taking = records.length;
    await key("[");
    check("[ the page took first folds nothing", records.length === taking && prevented === true, how());
    window.removeEventListener("keydown", take, true);
    const pageDialog = document.createElement("dialog");
    pageDialog.textContent = "The page's own dialog";
    document.body.append(pageDialog);
    pageDialog.showModal();
    nothing();
    await quiet("[ under the page's modal dialog folds nothing");
    pageDialog.close();
    pageDialog.remove();
    // The scene is taller than the window: press the button where it shows.
    byId("shortcuts").scrollIntoView({ block: "center" });
    await press(byId("shortcuts"));
    const at = byId("shortcuts").getBoundingClientRect();
    check("the shortcuts popover opens", model("open") === "true" && byId("sheetK").matches(":popover-open"), how() + " button top " + at.top + " of " + innerHeight);
    nothing();
    await quiet("[ with the view's popover open folds nothing");
    await key("Escape");
    check("and Escape closes the popover", model("open") === "false", how());
    // On the body, as the root's own attributes are the membrane's.
    for (const attr of ["inert", "hidden"]) {
      document.body.setAttribute(attr, "");
      nothing();
      await quiet("[ with the page " + attr + " folds nothing");
      document.body.removeAttribute(attr);
    }
    nothing();
    const was = model("folded");
    await key("[");
    check("and [ folds again once the page draws it", model("folded") !== was, how());
    window.removeEventListener("keydown", seen);
  }

  // Popovers in the flow: the
  // membrane shows each in place, `absolute` in its containing block and
  // placed by measure, with or without the Popover API ("flow-fallback").
  if (scene === "flow") {
    const fallback = variant === "fallback";
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active());
    const flowBtn = byId("flowBtn");
    const menu = byId("flow");
    const into = async (el) => {
      el.scrollIntoView({ block: "center" });
      await wait();
    };
    const box = (el) => el.getBoundingClientRect();
    const where = (b, m) => JSON.stringify([b.top, b.bottom, b.left, b.right, m.top, m.bottom, m.left, m.right, m.width]);
    // `m` hangs `gap` px below `b` (or above, `up`), at its start edge or
    // its end edge.
    const hangs = (b, m, gap, end, up) => {
      const off = up ? b.top - gap - m.bottom : m.top - b.bottom - gap;
      const edge = end ? m.right - b.right : m.left - b.left;
      return [Math.abs(off) <= 1 && Math.abs(edge) <= 1, where(b, m)];
    };
    const inFlow = (el) => shown(el) && !el.hidden && !el.hasAttribute("popover") && !el.matches(":popover-open") && getComputedStyle(el).position === "absolute";
    check("a closed flow popover is held at display none, page CSS or not, with no popover attribute", !shown(menu) && menu.hidden && !menu.hasAttribute("popover"), getComputedStyle(menu).display);
    await press(flowBtn);
    check("a click opens it in the flow, beside its button, not in the top layer", inFlow(menu) && menu.parentElement === flowBtn.parentElement && model("open") === "true", how());
    check("it hangs 4px below its button, end edges aligned", ...hangs(box(flowBtn), box(menu), 4, true, false));
    a11yCheck("an open flow popover");
    await press(menu, 0.5, 0.5);
    check("a press inside it keeps it open", inFlow(menu) && model("open") === "true", how());
    await press(flowBtn);
    check("its button's second click closes it, once", !shown(menu) && menu.hidden && model("open") === "false", how());
    await press(flowBtn);
    await key("Escape");
    check("Escape closes it", !shown(menu) && model("open") === "false", how());
    await press(flowBtn);
    await press(outsideText);
    check("a press on the page outside the root closes it", !shown(menu) && model("open") === "false", how());
    await press(flowBtn);
    byId("flowItem").focus();
    await key("Tab", "shift");
    check("Shift+Tab out of it closes it", !shown(menu) && model("open") === "false", how());
    // `s` in it moves it between the flow and the top layer while it is
    // open, and back.
    // Without the Popover API a top-layer popover is the membrane's too, in
    // place and unplaced.
    const onTop = (el) => (fallback ? shown(el) && !el.hidden && !el.hasAttribute("popover") : el.matches(":popover-open") && el.getAttribute("popover") === "auto");
    const scBtn = byId("scBtn");
    const sc = byId("sc");
    await press(flowBtn);
    // Focus on the popover itself: the switch opens the new kind, and focus
    // goes to its first item.
    menu.focus();
    await key("s");
    check("moved out of the flow while open, it stays open as a top-layer popover", onTop(menu) && model("folded") === "true" && model("open") === "true", how());
    same("and focus goes to its first item", active(), byId("flowItem"));
    if (!fallback) check("and hangs where it did", ...hangs(box(flowBtn), box(menu), 4, true, false));
    // Beside a top-layer popover: opening either closes the other. Without
    // the Popover API that one is in place, unplaced, and its close at the
    // press moves the page under the pointer before the click.
    if (!fallback) {
      await press(scBtn);
      check("a press opening a flow popover closes a top-layer one", !onTop(menu) && !shown(menu) && inFlow(sc) && model("open") === "false" && model("pop") === "true", how());
      await press(flowBtn);
      check("and one opening the top-layer popover closes the flow one", onTop(menu) && !shown(sc) && model("open") === "true" && model("pop") === "false", how());
    }
    byId("flowItem").focus();
    await key("s");
    check("moved back, it is open in the flow again", inFlow(menu) && model("folded") === "false" && model("open") === "true", how());
    check("and hangs where it did", ...hangs(box(flowBtn), box(menu), 4, true, false));
    await key("Escape");
    check("and Escape closes it", !shown(menu) && model("open") === "false", how());
    // In a box scaled 2x, the gap is the box's: 8 window px. The box is not
    // positioned, so it, not the nearest positioned element, is the
    // containing block whose scale counts.
    await press(scBtn);
    check("in a scaled box it opens in the flow", inFlow(sc) && model("pop") === "true", how());
    check("and hangs its gap, scaled, below its button, end edges aligned", ...hangs(box(scBtn), box(sc), 8, true, false));
    await press(scBtn);
    check("and its button's second click closes it", !shown(sc) && model("pop") === "false", how());
    // Right to left in a box left to right, its own end edge is its left
    // one.
    const rtlBtn = byId("rtlBtn");
    const rtls = byId("rtls");
    await press(rtlBtn);
    check("right to left it opens in the flow", inFlow(rtls) && model("rtl") === "true", how());
    check("and hangs 4px below its button, left edges aligned", ...hangs(box(rtlBtn), box(rtls), 4, false, false));
    await press(rtlBtn);
    check("and closes", !shown(rtls) && model("rtl") === "false", how());
    // At the window's foot, the root running on above and below it, it
    // opens above its button.
    const spacer = document.createElement("div");
    spacer.style.height = innerHeight + "px";
    document.body.prepend(spacer);
    window.scrollTo(0, rtlBtn.getBoundingClientRect().bottom + scrollY - innerHeight + 8);
    await wait();
    await press(rtlBtn);
    const app = document.getElementById("app").getBoundingClientRect();
    const up = hangs(box(rtlBtn), box(rtls), 4, false, true);
    check("at the window's foot it opens above its button", inFlow(rtls) && app.bottom > innerHeight && app.top < box(rtls).top && up[0], up[1] + " root " + app.top + " to " + app.bottom + " of " + innerHeight);
    await key("Escape");
    check("and Escape closes it", !shown(rtls) && model("rtl") === "false", how());
    spacer.remove();
    window.scrollTo(0, 0);
    await wait();
    // In a modal dialog and in a lifted sheet, Escape closes the popover
    // and leaves the layer under it open.
    const dlg = byId("fdlg");
    const dlgBtn = byId("dlgBtn");
    const dlgMenu = byId("dlg");
    await into(byId("openDlg"));
    await press(byId("openDlg"));
    // The root scrolled to end above the modal's button: the modal's top
    // layer escapes the root's clip, so the popover flips against the
    // window alone.
    window.scrollTo(0, scrollY + document.getElementById("app").getBoundingClientRect().bottom - 40);
    await wait();
    await press(dlgBtn);
    check("in a modal it opens in the flow", dlg.matches(":modal") && inFlow(dlgMenu) && model("help") === "true", how());
    const rootEnd = document.getElementById("app").getBoundingClientRect().bottom;
    check("below its button, the root ending above it", rootEnd < box(dlgBtn).top && hangs(box(dlgBtn), box(dlgMenu), 0, false, false)[0], where(box(dlgBtn), box(dlgMenu)) + " root foot " + rootEnd);
    a11yCheck("a flow popover in a modal");
    await key("Escape");
    check("Escape there closes the popover alone", !shown(dlgMenu) && dlg.matches(":modal") && model("help") === "false" && model("confirm") === "true", how());
    await key("Escape");
    check("and the next Escape the modal", !dlg.open && model("confirm") === "false", how());
    const sheet = byId("fsheet");
    const shBtn = byId("shBtn");
    const shMenu = byId("sh");
    await into(byId("fframe"));
    await press(byId("openSh"));
    await press(shBtn);
    check("in a lifted sheet it opens in the flow", shown(sheet) && inFlow(shMenu) && model("noted") === "true", how());
    check("below its button", ...hangs(box(shBtn), box(shMenu), 0, false, false));
    await key("Escape");
    check("Escape there closes the popover alone", !shown(shMenu) && shown(sheet) && model("noted") === "false" && model("marked") === "true", how());
    await key("Escape");
    check("and the next Escape the sheet", !shown(sheet) && model("marked") === "false", how());
    // The root clips what is in it: at the root's foot, with room in the
    // window below, it opens above its button. It has no width of its own,
    // so where it lands it wraps narrower and taller than where it was
    // shown, and keeps its gap.
    const footBtn = byId("footBtn");
    const foot = byId("foot");
    await into(footBtn);
    await press(footBtn);
    const rootFoot = document.getElementById("app").getBoundingClientRect().bottom;
    const b = box(footBtn);
    const m = box(foot);
    check("at the root's foot it opens above its button", inFlow(foot) && rootFoot < innerHeight - m.height && hangs(b, m, 0, false, true)[0], where(b, m) + " root foot " + rootFoot + " of " + innerHeight);
    check("an auto-width one at the width it takes where it lands", m.width <= 121, where(b, m));
    await press(footBtn);
    check("and closes", !shown(foot) && model("on") === "false", how());
    window.scrollTo(0, 0);
    await wait();
    // 100 opens and closes leave no listener and no record behind.
    const before = await counters();
    const tablesBefore = tables();
    let bad = 0;
    for (let i = 0; i < 100; i++) {
      await press(flowBtn);
      if (!inFlow(menu)) bad++;
      await key("Escape");
      if (shown(menu)) bad++;
    }
    const after = await counters();
    same("100 opens and closes, each as asked", bad, 0);
    same("leave no listener behind", after.listeners, before.listeners);
    same("nor anything in the membrane's tables", tables(), tablesBefore);
  }
  // A page with no hint attaches none of the hints' listeners (the rollout's kill
  // switch).
  if (scene === "menu" && variant === undefined) {
    check("a page with no hint listens for none of a hint's events", $mHintListening === false && $mHints.size === 0, String($mHintListening));
  }
  // Hints: the membrane shows and hides
  // them on hover and focus, and the app hears nothing of it.
  if (scene === "hint") {
    const fallback = variant === "fallback";
    const btn = byId("hbtn");
    const tip = byId("hbtnTip");
    const menu = byId("hmenu");
    const arch = byId("arch");
    const archTip = byId("archTip");
    const icon = byId("icon");
    const iconTip = byId("iconTip");
    const send = byId("send");
    const sendTip = byId("sendTip");
    const help = byId("help");
    const helpTip = byId("helpTip");
    const dlg = byId("hdlg");
    const edgeAbove = byId("edgeAbove");
    const edgeAboveTip = byId("edgeAboveTip");
    const edgeTop = byId("edgeTop");
    const edgeTopTip = byId("edgeTopTip");
    const edgeRight = byId("edgeRight");
    const edgeRightTip = byId("edgeRightTip");
    const edgeFoot = byId("edgeFoot");
    const edgePop = byId("edgePop");
    const tips = [tip, archTip, iconTip, sendTip, helpTip, edgeAboveTip, edgeTopTip, edgeRightTip, byId("edgeTallTip")];
    const up = (el) => shown(el) && (fallback ? !el.hasAttribute("hidden") : el.matches(":popover-open"));
    const ups = () => tips.filter(up).map((el) => el.id).join(" ");
    const menuOpen = () => (fallback ? !menu.hidden && shown(menu) : menu.matches(":popover-open"));
    const how = () => "shown [" + ups() + "] model " + S.names[String(state)] + " focus " + nameOf(active()) + " menu " + menuOpen();
    const box = (el) => el.getBoundingClientRect();
    const sleep = async (ms) => {
      await new Promise((resolve) => setTimeout(resolve, ms));
      settle();
    };
    // Waits up to `ms` for `ok()`, a frame at a time: the ms it took, or -1.
    const until = async (ok, ms) => {
      const start = performance.now();
      while (performance.now() - start < ms) {
        if (ok()) return performance.now() - start;
        await frame();
        settle();
      }
      return ok() ? performance.now() - start : -1;
    };
    // The pointer to a point, or to an element's centre: a mouse's, or a
    // pen's hover.
    const moveAt = async (x, y, how) => {
      await lscHost("move " + x.toFixed(1) + " " + y.toFixed(1) + (how === undefined ? "" : " " + how));
      await wait();
    };
    const move = async (el, how) => {
      const r = box(el);
      await moveAt(r.left + r.width / 2, r.top + r.height / 2, how);
    };
    // Off every trigger and hint, and long enough after a hint closed
    // that the next one waits its delay.
    const away = async () => {
      await moveAt(2, 2);
      await until(() => ups() === "", 1000);
      await sleep(400);
    };
    // The model's own change to the state whose name has `from` as `to`,
    // as an update the app made on its own would send.
    const modelSets = (from, to) => {
      const want = S.names[String(state)].replace(from, to);
      const next = Object.keys(S.names).find((k) => S.names[k] === want);
      const list = next === undefined ? undefined : S.lists[state + ">" + next];
      if (list === undefined) return "no list from " + S.names[String(state)] + " to " + want;
      const out = patch(list);
      state = Number(next);
      return out;
    };
    // Edge flipping ("Edge
    // flipping"): a hint above its trigger as another app's is, one that flips
    // below at the window's top, one that slides left at its right edge,
    // a popover that flips up at its foot, and a hint that follows its
    // trigger as the page scrolls. `shots` takes the screenshots.
    const near = (a, b) => Math.abs(a - b) <= 1;
    const edges = async (shots) => {
      const shot = async (name) => {
        if (shots) await lscHost("shot " + name);
      };
      // A page rule's `position-area`, even with `!important`, moves no
      // hint the membrane places.
      const sheet = document.styleSheets[0];
      const ruleAt = sheet.insertRule("#lsc-app-edgeAboveTip { position-area: bottom !important; }", sheet.cssRules.length);
      await away();
      await move(edgeAbove);
      await until(() => up(edgeAboveTip), 3000);
      let b = box(edgeAbove);
      let t = box(edgeAboveTip);
      const mid = (r) => (r.left + r.right) / 2;
      check("a centred hint whose side is top sits above its trigger, 6px away, centred on it, as another app's does", up(edgeAboveTip) && near(t.bottom, b.top - 6) && near(mid(t), mid(b)), JSON.stringify([b.top, mid(b), t.bottom, mid(t)]));
      await shot("hint-above-its-trigger");
      sheet.deleteRule(ruleAt);
      // The page scrolls the trigger to the window's top: the root clips
      // what is fixed in it (its `contain: paint`).
      await away();
      window.scrollBy(0, box(edgeTop).top);
      await wait();
      await move(edgeTop);
      await until(() => up(edgeTopTip), 3000);
      b = box(edgeTop);
      t = box(edgeTopTip);
      check("at the window's top, a hint whose side is top flips below, 6px away", up(edgeTopTip) && Math.abs(b.top) < 1 && near(t.top, b.bottom + 6), JSON.stringify([b.top, b.bottom, t.top]));
      await shot("hint-flipped-below-at-the-top");
      window.scrollTo(0, 0);
      await wait();
      await away();
      await move(edgeRight);
      await until(() => up(edgeRightTip), 3000);
      b = box(edgeRight);
      t = box(edgeRightTip);
      const vw = document.documentElement.clientWidth;
      check("at the window's right edge, a centred hint slides left to stay in it, still below its trigger", up(edgeRightTip) && near(t.right, vw) && mid(t) < mid(b) - 1 && near(t.top, b.bottom + 4), JSON.stringify([vw, mid(b), b.bottom, t.left, t.right, t.top]));
      await shot("hint-slid-left-at-the-right-edge");
      await away();
      // Scrolling while a hint shows places it again, by its trigger.
      document.getElementById("outside").focus();
      await key("Tab");
      const before = box(tip).top;
      window.scrollTo(0, 60);
      await wait();
      b = box(btn);
      t = box(tip);
      check("a hint shown as the page scrolls stays 4px below its trigger", active() === btn && up(tip) && near(t.top, b.bottom + 4) && t.top < before - 30, JSON.stringify([before, b.bottom, t.top]));
      window.scrollTo(0, 0);
      await wait();
      if (active() !== null) active().blur();
      await away();
      // A popover at the window's foot opens above its button.
      window.scrollBy(0, box(edgeFoot).bottom - innerHeight);
      await wait();
      await press(edgeFoot);
      b = box(edgeFoot);
      const m = box(edgePop);
      check("at the window's foot, a popover anchored below its button flips above it", model("foot_pop") === "true" && shown(edgePop) && near(b.bottom, innerHeight) && near(m.bottom, b.top - 4) && m.top >= 0, JSON.stringify([innerHeight, b.top, b.bottom, m.top, m.bottom]) + " " + how());
      await shot("popover-flipped-up-at-the-foot");
      await press(edgeFoot);
      check("and closes", model("foot_pop") === "false" && !shown(edgePop), how());
      // An open popover whose side moves from bottom to top goes above its
      // button, measured, with none of the CSS path's anchor or flip left
      // on it, and back below when it moves back.
      window.scrollBy(0, box(edgeFoot).top - 200);
      await wait();
      await press(edgeFoot);
      const popId = $mInfo(edgePop).id;
      b = box(edgeFoot);
      check("the foot popover, with room below, opens below its button", model("foot_pop") === "true" && near(box(edgePop).top, b.bottom + 4), JSON.stringify([b.bottom, box(edgePop).top]));
      const toTop = patch([["attr", popId, 0, 0, "anchor", "edgeFoot start 4 top"]]);
      await wait();
      const st = edgePop.style;
      check("moved to the top side while open, it sits above its button, with no CSS anchor or flip left on it", toTop === null && shown(edgePop) && near(box(edgePop).bottom, b.top - 4) && near(box(edgePop).left, b.left) && st.getPropertyValue("position-anchor") === "" && st.getPropertyValue("position-try-fallbacks") === "", JSON.stringify([toTop, b.top, box(edgePop).bottom, st.getPropertyValue("position-anchor"), st.getPropertyValue("position-try-fallbacks")]));
      const toBottom = patch([["attr", popId, 0, 0, "anchor", "edgeFoot start 4"]]);
      await wait();
      check("and moved back, below it again", toBottom === null && near(box(edgePop).top, b.bottom + 4), JSON.stringify([toBottom, b.bottom, box(edgePop).top]));
      await press(edgeFoot);
      check("and closes", model("foot_pop") === "false" && !shown(edgePop), how());
      window.scrollTo(0, 0);
      await wait();
      window.scrollTo(0, 0);
      await wait();
      // A menu above its button, at the window's top, flips below; it is
      // measured, as a hint is.
      const topBtn = byId("topMenuBtn");
      const topMenu = byId("topMenu");
      window.scrollBy(0, box(topBtn).top);
      await wait();
      await press(topBtn);
      b = box(topBtn);
      let mb = box(topMenu);
      check("a menu whose side is top, at the window's top, flips below its button, 4px away", model("top_menu") === "true" && shown(topMenu) && Math.abs(b.top) < 1 && near(mb.top, b.bottom + 4), JSON.stringify([b.top, b.bottom, mb.top]) + " " + how());
      await press(topBtn);
      check("and closes", model("top_menu") === "false" && !shown(topMenu), how());
      // A centred menu at the window's right edge slides left to stay in it.
      const rightBtn = byId("rightMenuBtn");
      const rightMenu = byId("rightMenu");
      window.scrollBy(0, box(rightBtn).top - 100);
      await wait();
      await press(rightBtn);
      b = box(rightBtn);
      mb = box(rightMenu);
      check("a centred menu at the window's right edge slides left, its right edge at the window's", model("right_menu") === "true" && near(mb.right, vw) && mid(mb) < mid(b) - 1 && near(mb.top, b.bottom + 4), JSON.stringify([vw, mid(b), mb.right, mid(mb)]) + " " + how());
      await press(rightBtn);
      check("and closes", model("right_menu") === "false" && !shown(rightMenu), how());
      // A hint taller than the room on either side goes to the side with
      // more: below, though its side is top.
      const tall = byId("edgeTall");
      const tallTip = byId("edgeTallTip");
      window.scrollBy(0, box(tall).top - 120);
      await wait();
      await away();
      await move(tall);
      await until(() => up(tallTip), 3000);
      b = box(tall);
      t = box(tallTip);
      check("a hint with room on neither side goes to the side with more, below", up(tallTip) && near(b.top, 120) && near(t.top, b.bottom + 4) && t.height > innerHeight - b.bottom, JSON.stringify([b.top, b.bottom, t.top, t.height, innerHeight]));
      await away();
      // Popovers in the flow, above their buttons: centred, and one with
      // room on neither side keeps its side.
      for (const [id, field, centred] of [["flowTop", "flow_top", true], ["flowTall", "flow_tall", false]]) {
        const fb = byId(id + "Btn");
        const fm = byId(id);
        window.scrollBy(0, box(fb).top - 200);
        await wait();
        await press(fb);
        b = box(fb);
        mb = box(fm);
        const placed = near(mb.bottom, b.top - 4) && (!centred || near(mid(mb), mid(b)));
        check("a flow popover whose side is top sits above its button" + (centred ? ", centred" : ", taller than the root, keeping its side"), model(field) === "true" && shown(fm) && placed, JSON.stringify([b.top, mid(b), mb.top, mb.bottom, mid(mb)]) + " " + how());
        await press(fb);
        check("and closes", model(field) === "false" && !shown(fm), how());
      }
      window.scrollTo(0, 0);
      await wait();
      // Sticky "partial": a hint whose trigger has gone past the window's
      // left edge stays beside it, at its far edge, not inside the window.
      document.body.style.width = "3000px";
      document.getElementById("outside").focus();
      await key("Tab");
      window.scrollTo(box(btn).right + 10, 0);
      await wait();
      b = box(btn);
      t = box(tip);
      check("a hint whose trigger has left the window stays at the trigger's far edge", active() === btn && up(tip) && b.right < 0 && near(t.left, b.right), JSON.stringify([b.left, b.right, t.left]));
      window.scrollTo(0, 0);
      document.body.style.width = "";
      if (active() !== null) active().blur();
      await wait();
    };
    const pointerKinds = [];
    document.addEventListener("pointerdown", (e) => pointerKinds.push(e.pointerType), true);

    check(
      "each hint is closed at first, a tooltip, and a manual popover where the page has the Popover API",
      ups() === "" && tips.every((el) => el.getAttribute("role") === "tooltip" && (fallback ? !el.hasAttribute("popover") && el.hidden : el.getAttribute("popover") === "manual")),
      tips.map((el) => el.outerHTML.slice(0, 120)).join(" | "),
    );
    check("a page with a hint listens for them", $mHintListening === true && $mHints.size === 9, String($mHints.size));
    // Without CSS anchor positioning the membrane measures every placed
    // popover: edge flipping there.
    if (variant === "noanchor") {
      await edges(false);
      return lines;
    }

    // Keyboard focus, which the user moves with Tab, shows a hint at once.
    document.getElementById("outside").focus();
    await key("Tab");
    check("Tab to a trigger shows its hint at once", active() === btn && up(tip), how());
    await key("Tab");
    const blurred = await until(() => !up(tip), 1000);
    check("Tab on to the next trigger shows its hint, and the first hides once focus has left", active() === icon && up(iconTip) && blurred >= 0, how());
    await key("Tab");
    check("an aria-disabled button's hint shows on focus", active() === send && up(sendTip), how());
    const taken = records.length;
    await key("Escape");
    check("Escape closes the hint alone, focus stays, and the app hears nothing", !up(sendTip) && active() === send && records.length === taken, how());
    await sleep(700);
    check("and it stays closed while focus stays", !up(sendTip), how());

    if (fallback) {
      // Without the Popover API the membrane shows it itself, in place.
      await key("Tab", "shift");
      check("without the Popover API a hint shows by its hidden attribute", active() === icon && up(iconTip) && !iconTip.hidden, how());
      await key("Escape");
      await away();
      await move(btn);
      const shownIn = await until(() => up(tip), 3000);
      check("and on a mouse's hover, after its delay", shownIn >= 0, how());
      await away();
      return lines;
    }

    // Enter or Space on a focused trigger is a press: its hint hides, and
    // stays hidden while focus stays.
    document.getElementById("outside").focus();
    await key("Tab");
    await key("Tab");
    check("Tab twice reaches the icon button and shows its hint", active() === icon && up(iconTip), how());
    await key("Enter");
    check("Enter on a focused trigger hides its hint", active() === icon && !up(iconTip), how());
    await sleep(700);
    check("and it stays hidden while focus stays", active() === icon && !up(iconTip), how());
    await key("Tab");
    check("Tab on to the next trigger shows its hint", active() === send && up(sendTip), how());
    await key("Space");
    check("Space on a focused trigger hides its hint", active() === send && !up(sendTip), how());
    await sleep(700);
    check("and it stays hidden while focus stays", active() === send && !up(sendTip), how());

    // A mouse's hover shows a hint after its delay, below its trigger.
    if (active() !== null) active().blur();
    await away();
    const before = records.length;
    await move(btn);
    const early = up(tip);
    const at = performance.now();
    const after = await until(() => up(tip), 3000);
    const waited = after < 0 ? -1 : performance.now() - at + 50;
    check("a mouse's hover shows the hint after its delay, not at once", !early && after >= 0 && waited >= 400, "after " + waited + " ms; " + how());
    const b = box(btn);
    const t = box(tip);
    check("placed below its trigger, 4px away, at its start edge", Math.abs(t.top - b.bottom - 4) <= 1 && Math.abs(t.left - b.left) <= 1, JSON.stringify([b.bottom, b.left, t.top, t.left]));
    a11yCheck("a hint on a button");
    await lscHost("shot hint-below-its-button");
    await move(tip);
    await sleep(300);
    check("the pointer can rest on the hint, which stays", up(tip), how());
    await moveAt(2, 2);
    const left = await until(() => !up(tip), 1000);
    check("it hides once the pointer has left the trigger and the hint", left >= 0, how());
    await move(icon);
    check("another trigger's hint, within 300 ms of one closing, shows at once", up(iconTip), how());
    check("hovering across the triggers sends the app nothing", records.length === before, records.length - before + " records");
    await away();

    // A pen's hover counts, on a button that says it is unavailable.
    await move(send, "pen");
    const pen = await until(() => up(sendTip), 3000);
    check("a pen's hover shows the hint of an aria-disabled button", pen >= 0, how());
    await away();

    // A press on a menu's button hides its hint, and the menu opens with
    // none, though the pointer stays on the button.
    await move(btn);
    await until(() => up(tip), 3000);
    await press(btn);
    check("a press on the menu's button closes its hint, and the menu opens", !up(tip) && menuOpen() && model("open") === "true", how());
    await sleep(800);
    check("and the menu stays open with no hint over it", ups() === "" && menuOpen(), how());

    // Escape while a hint shows over an open menu closes the hint alone.
    await move(arch);
    const overItem = await until(() => up(archTip), 3000);
    check("a hint on an item of the open menu shows", overItem >= 0 && menuOpen(), how());
    await lscHost("shot hint-over-the-open-menu");
    await key("Escape");
    check("Escape closes only the hint: the menu stays open", !up(archTip) && menuOpen() && model("open") === "true", how());
    await key("Escape");
    check("and the next Escape closes the menu", !menuOpen() && model("open") === "false", how());

    // The model closes the menu while a hint on its item shows: the hint
    // goes in the same frame.
    await away();
    const reopened = modelSets("open=false", "open=true");
    await wait();
    await move(arch);
    await until(() => up(archTip), 3000);
    check("a hint on the item shows again once the menu is open", reopened === null && up(archTip) && menuOpen(), how());
    const closed = modelSets("open=true", "open=false");
    check("the model closes the menu under it: the hint is gone in the same frame", closed === null && !menuOpen() && !up(archTip), how());
    await wait();

    // Focus the membrane moves, into a menu as it opens and back to its
    // button as it closes, shows no hint.
    await away();
    document.getElementById("outside").focus();
    await key("Tab");
    check("Tab to the menu's button shows its hint", active() === btn && up(tip), how());
    const opened = modelSets("open=false", "open=true");
    await until(() => !up(tip), 1000);
    check("the model opens the menu: focus goes in, and its item shows no hint", opened === null && menuOpen() && active() === arch && !up(archTip), how());
    await key("Escape");
    await sleep(700);
    check("Escape closes the menu: focus goes back to its button, which shows no hint", !menuOpen() && active() === btn && ups() === "", how());

    // A hint in an open modal shows, and the pointer can rest on it.
    await press(byId("hopen"));
    check("the settings dialog opens, and focus going into it shows no hint", dlg.matches(":modal") && ups() === "", how());
    await move(help);
    const inModal = await until(() => up(helpTip), 3000);
    await move(helpTip);
    await sleep(300);
    const h = box(helpTip);
    const hit = document.elementFromPoint(h.left + h.width / 2, h.top + h.height / 2);
    check("a hint in an open modal shows, and the pointer can rest on it", inModal >= 0 && up(helpTip) && helpTip.contains(hit), how() + " hit " + nameOf(hit));
    await lscHost("shot hint-in-the-open-modal");
    await press(byId("hdone"));
    check("closing the dialog takes its hint with it", !dlg.open && ups() === "", how());

    await edges(true);

    // A shown hint hides in the list that sets `disabled` on its trigger
    // (by hand: `ui.check` refuses a view that does), and in the list that
    // removes its trigger, below.
    await away();
    await move(icon);
    await until(() => up(iconTip), 3000);
    const iconId = $mInfo(icon).id;
    const disabled = patch([["attr", iconId, 0, 0, "disabled", ""]]);
    check("a list that disables a shown hint's trigger hides the hint at once", up(iconTip) === false && disabled === null, disabled + "; " + how());
    patch([["clear", iconId, 0, 0, "disabled", ""]]);

    // A touch shows nothing: a tap is a press, and its focus is no
    // keyboard's.
    await away();
    const r = box(send);
    await lscHost("touch " + (r.left + r.width / 2).toFixed(1) + " " + (r.top + r.height / 2).toFixed(1));
    await wait();
    await sleep(800);
    check("a touch reaches the page and shows no hint", pointerKinds.includes("touch") && ups() === "", "pointers " + pointerKinds.join(",") + "; " + how());

    // Last, as it leaves the page's tree apart from the scene's: a list
    // that removes a shown hint's trigger hides the hint at once.
    await away();
    await move(btn);
    await until(() => up(tip), 3000);
    const removed = patch([["remove", $mInfo(btn).id, 0, 0, "", ""]]);
    check("a list that removes a shown hint's trigger hides the hint at once", removed === null && !btn.isConnected && !up(tip), removed + "; " + how());
  }
  // `ui.drag`, with trusted touch and mouse input over DevTools: a sheet
  // whose panel drags up and down and holds a text field and a swipe row
  // of its own, and a swipe row on the page.
  if (scene === "drag") {
    const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    const until = async (f, ms) => {
      const t0 = performance.now();
      for (;;) {
        await frame();
        settle();
        if (f()) return true;
        if (performance.now() - t0 > ms) return false;
      }
    };
    const panel = byId("dpanel");
    const frameEl = byId("dframe");
    const orow = byId("orow");
    const irow = byId("irow");
    const field = byId("dfield");
    const box = (el) => el.getBoundingClientRect();
    // The panel's top within its frame, which scrolling does not move.
    const top = () => box(panel).top - box(frameEl).top;
    const near = (a, b, d) => Math.abs(a - b) <= d;
    const mine = () => records.filter((r) => r.type.startsWith("lsc-"));
    const types = (list) => list.map((r) => r.type).join(",");
    const rest = () => until(() => panel.getAnimations().length === 0, 2000);
    const f1 = (n) => n.toFixed(1);
    const how = () => "model " + S.names[String(state)] + " panel top " + top().toFixed(1) + " records " + types(mine());
    const touchDrag = (x0, y0, x1, y1, steps, ms) => lscHost("touchdrag " + [x0, y0, x1, y1].map(f1).join(" ") + " " + steps + " " + ms);
    const mouseDrag = (x0, y0, x1, y1, steps, ms) => lscHost("mousedrag " + [x0, y0, x1, y1].map(f1).join(" ") + " " + steps + " " + ms);
    // A press on the panel's own padding, not on its field or row.
    const grip = () => {
      const r = box(panel);
      return [r.right - 40, r.top + 20];
    };
    const openIt = async () => {
      if (model("dat") === "1") await press(byId("dopen"));
      await rest();
    };
    const closedTopOf = (openTop) => openTop + box(panel).height;

    // First paint: from `data-lsc-at` with no script, and no move at mount.
    check("first paint: a closed sheet is placed by data-lsc-at alone, below its frame", paint0.at === "1" && paint0.style === null && paint0.top >= paint0.frameBottom - 2, JSON.stringify(paint0));
    const mounted = box(panel).top;
    await wait();
    check("first paint: the mount does not move it, and starts no transition", near(box(panel).top, paint0.top, 0.5) && panel.getAnimations().length === 0, mounted + " vs " + paint0.top + " animations " + panel.getAnimations().length);
    check("the membrane sets touch-action, which the panel's axis leaves to the browser", panel.style.touchAction === "pan-x" && orow.style.touchAction === "pan-y", panel.style.touchAction + " " + orow.style.touchAction);

    // Listeners: one island with a drag has the root's seven, and the
    // island with none has none; adding then removing puts the count back.
    const withDrags = await counters();
    check("listeners: the island holds its drag's flag", $gOn === true && $gCount === 5, $gOn + " " + $gCount);
    await press(byId("dtoggle"));
    const without = await counters();
    check("listeners: an island with no drag has none of the new ones", $gOn === false && $gCount === 0 && without.listeners === withDrags.listeners - 7, "with " + withDrags.listeners + " without " + without.listeners + " (the root's seven) " + how());
    check("listeners: and its nodes lose what the membrane set", panel.getAttribute("data-lsc-at") === null && panel.style.touchAction === "" && panel.style.getPropertyValue("--lsc-drag") === "", panel.getAttribute("style"));
    await press(byId("dtoggle"));
    const again = await counters();
    check("listeners: adding a drag back puts the count back", $gOn === true && $gCount === 5 && again.listeners === withDrags.listeners && model("drags") === "true", "with " + withDrags.listeners + " again " + again.listeners);
    await openIt();
    const openTop = top();
    const closedTop = closedTopOf(openTop);
    check("a click on the sheet's button opens it", openTop < closedTop - 100 && model("dat") === "0" && panel.getAttribute("data-lsc-at") === "0", how());
    a11yCheck("a draggable sheet");

    // Commit: a drag past halfway, released, settles at the far snap and
    // the app hears it once, after the settle.
    {
      // For a reviewer (written only where LSC_LAYERS_SHOTS is set): the
      // sheet open, before the drag that shuts it.
      await lscHost("shot drag-sheet-open");
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 140, 8, 400);
      const atRelease = top();
      check("commit: at release the box is on its way and no record has come", mine().length === 0 && atRelease < closedTop - 5 && atRelease > openTop + 20, how());
      const got = await until(() => mine().length > 0, 2000);
      const atRecord = top();
      await rest();
      await sleep(300);
      await wait();
      check("commit: one snap record, the far snap's", got && types(mine()) === "lsc-snap-1", how());
      check("commit: it came once the box had settled, which rests closed", atRecord >= closedTop - 40 && near(top(), closedTop, 1) && model("dat") === "1" && panel.getAttribute("data-lsc-at") === "1", "at record " + atRecord + "; " + how());
      records.length = 0;
    }
    await openIt();

    // Fling: a short quick drag commits.
    {
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 60, 6, 60);
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      check("fling: a short quick drag commits the far snap", got && types(mine()) === "lsc-snap-1" && near(top(), closedTop, 1), how());
      records.length = 0;
    }
    await openIt();

    // Fling on a busy page: each move's handler starts 40 ms late, so the
    // moves are handled over about 240 ms though they happened over 60 ms.
    // The drag reads each move's time from its event (`timeStamp`, here the
    // time the drag carries), so it still commits; read from when its
    // handler ran, it would see a quarter of the speed and settle back.
    {
      const busy = () => {
        const until = performance.now() + 40;
        while (performance.now() < until) {}
      };
      document.addEventListener("pointermove", busy, true);
      records.length = 0;
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 60, 6, 60);
      const got = await until(() => mine().length > 0, 2000);
      document.removeEventListener("pointermove", busy, true);
      await rest();
      check("fling on a busy page: the moves' own times give its speed, so it commits", got && types(mine()) === "lsc-snap-1" && near(top(), closedTop, 1), how());
      records.length = 0;
    }
    await openIt();

    // Cancel: a short slow drag goes back, with the cancel record.
    {
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 40, 8, 800);
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      check("cancel: a short slow drag settles back and sends the cancel", got && types(mine()) === "lsc-drag" && near(top(), openTop, 1) && model("dat") === "0", how());
      records.length = 0;
    }

    // Bounce: an app that ignores the snap message gets its node back at
    // the render after it.
    {
      await press(byId("dignore"));
      records.length = 0;
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 140, 8, 400);
      const got = await until(() => mine().length > 0, 2000);
      const atRecord = top();
      await rest();
      await wait();
      check("bounce: the node stood at the snap until the app answered, then goes back to at", got && types(mine()) === "lsc-snap-1" && atRecord >= closedTop - 40 && near(top(), openTop, 1) && panel.getAttribute("data-lsc-at") === "0" && model("dat") === "0", "at record " + atRecord + "; " + how());
      await press(byId("dignore"));
      records.length = 0;
    }

    // Touch from a child: a touch that starts on the panel's heading (a
    // child), where the browser captures the touch to that child, still
    // drags the panel, and is not cancelled by the capture.
    {
      records.length = 0;
      const h = box(panel.querySelector("h2"));
      const [x, y] = [h.left + h.width / 2, h.top + h.height / 2];
      await touchDrag(x, y, x, y + 140, 8, 400);
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      check("touch from a child: a drag that starts on the panel's heading commits, one snap record", got && types(mine()) === "lsc-snap-1" && near(top(), closedTop, 1), how());
      records.length = 0;
      await openIt();
    }

    // The panel's lower part is below the window's foot; scroll it up.
    window.scrollTo(0, 150);
    await wait();
    // Re-grab during a settle: a press on the panel while it is still
    // travelling takes it from the snap it was heading to, and the first
    // drag's message never comes.
    {
      records.length = 0;
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 140, 8, 400);
      // Low in the panel, below its row: the panel keeps travelling down.
      const gx = box(panel).right - 40;
      const gy = Math.min(box(panel).top + 90, box(frameEl).bottom - 12);
      const moving = top();
      const seen = [];
      const watch = (e) => seen.push(e.type + ":" + (e.target.id || e.target.localName));
      for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]) document.addEventListener(t, watch, true);
      await lscHost("touchhold " + f1(gx) + " " + f1(gy));
      await lscHost("touchto " + f1(gx) + " " + f1(gy - 30));
      await lscHost("touchto " + f1(gx) + " " + f1(gy - 60));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "140px", 500);
      check("re-grab: a drag that takes the panel mid-settle starts from the snap it was heading to", panel.style.getPropertyValue("--lsc-drag") === "140px" && moving < closedTop - 2 && mine().length === 0, "drag " + panel.style.getPropertyValue("--lsc-drag") + " moving at " + moving + " finger " + gy + " panel " + box(panel).top + " seen " + seen.join(" ") + "; " + how());
      for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]) document.removeEventListener(t, watch, true);
      await lscHost("touchup");
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await sleep(300);
      await wait();
      check("re-grab: it is then its own drag, and the first one's snap record never comes", got && types(mine()) === "lsc-drag" && near(top(), openTop, 1) && model("dat") === "0", how());
      records.length = 0;
    }

    // Re-grab during a settle that is then cancelled (pointercancel): the
    // node goes back to the snap the re-grab started from, the one the
    // first drag chose, and that snap's record comes, once: the app never
    // heard of it before.
    {
      records.length = 0;
      const [x, y] = grip();
      await touchDrag(x, y, x, y + 140, 8, 400);
      const gx = box(panel).right - 40;
      const gy = Math.min(box(panel).top + 90, box(frameEl).bottom - 12);
      await lscHost("touchhold " + f1(gx) + " " + f1(gy));
      await lscHost("touchto " + f1(gx) + " " + f1(gy - 30));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "170px", 500);
      await lscHost("touchcancel");
      await until(() => types(mine()) === "lsc-snap-1", 2000);
      await rest();
      await wait();
      check("re-grab then cancel: the node is back at the snap the re-grab started from, and that snap's record came", types(mine()) === "lsc-snap-1" && near(top(), closedTop, 1), how());
      records.length = 0;
      await openIt();
    }

    window.scrollTo(0, 0);
    await wait();
    // Field: a drag that starts in a text field does not move the panel
    // (a touch's, and a mouse's, which selects text).
    {
      const f = box(field);
      const [fx, fy] = [f.left + f.width / 2, f.top + f.height / 2];
      await touchDrag(fx, fy, fx, fy + 100, 5, 200);
      await mouseDrag(fx - 20, fy, fx - 20, fy + 100, 5, 200);
      await sleep(300);
      await wait();
      check("field: a touch or a mouse drag from the text field does not move the panel", mine().length === 0 && near(top(), openTop, 0.5) && panel.style.getPropertyValue("--lsc-drag") === "0px", how());
    }

    // Nesting: a row in the panel moves only itself, and the panel's
    // progress stays.
    {
      records.length = 0;
      // The row is low in the panel, below the window's foot: scroll to it.
      window.scrollTo(0, 150);
      await wait();
      const r = box(irow);
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      const before = box(irow).left;
      const seen = [];
      const watch = (e) => seen.push(e.type + ":" + (e.target.id || e.target.localName));
      for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]) document.addEventListener(t, watch, true);
      await lscHost("touchhold " + f1(x) + " " + f1(y));
      await lscHost("touchto " + f1(x - 30) + " " + f1(y));
      await lscHost("touchto " + f1(x - 60) + " " + f1(y));
      await until(() => irow.style.getPropertyValue("--lsc-drag") === "-60px", 500);
      await lscHost("shot drag-row-mid-swipe-in-sheet");
      check("nesting: mid-drag the row follows the finger and the panel stays", irow.style.getPropertyValue("--lsc-drag") === "-60px" && panel.style.getPropertyValue("--lsc-drag") === "0px" && panel.style.getPropertyValue("--lsc-drag-progress") === "0" && near(top(), openTop, 0.5), irow.style.getPropertyValue("--lsc-drag") + " panel " + panel.style.cssText + " finger " + f1(x) + "," + f1(y) + " row " + JSON.stringify(box(irow)) + " scrollY " + window.scrollY + " inner " + window.innerHeight + " seen " + seen.join(" "));
      for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]) document.removeEventListener(t, watch, true);
      await lscHost("touchup");
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      await until(() => irow.getAnimations().length === 0, 1000);
      check("nesting: the row's own snap record, and the panel never moved", got && types(mine()) === "lsc-snap-1" && near(box(irow).left, before - 80, 1) && near(top(), openTop, 0.5) && model("dat") === "0" && model("iat") === "1", how() + " row left " + box(irow).left + " from " + before);
      records.length = 0;
      window.scrollTo(0, 0);
      await wait();
    }

    // A scroller in the panel: pulled down at its top, a touch drags the
    // panel; scrolled to the middle, the same pull scrolls the list.
    {
      const list = byId("dlist");
      const seen = [];
      const watch = (e) => seen.push(e.type + ":" + (e.target.id || e.target.localName));
      const spy = ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"];
      records.length = 0;
      window.scrollTo(0, 200);
      list.scrollTop = 0;
      await wait();
      const y0 = window.scrollY;
      const l = box(list);
      for (const t of spy) document.addEventListener(t, watch, true);
      await touchDrag(l.left + 40, l.top + 15, l.left + 40, l.top + 15 + 140, 8, 400);
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      for (const t of spy) document.removeEventListener(t, watch, true);
      check("scroller: a pull down from the list at its top drags the panel: one snap record, the page not scrolled", got && types(mine()) === "lsc-snap-1" && near(top(), closedTop, 1) && window.scrollY === y0 && list.scrollTop === 0, how() + " openTop " + openTop + " closedTop " + closedTop + " list rect " + JSON.stringify(l) + " scrollY " + y0 + " -> " + window.scrollY + " list scrollTop " + list.scrollTop + " seen " + seen.join(" "));
      records.length = 0;
      window.scrollTo(0, 0);
      await wait();
      await openIt();
      window.scrollTo(0, 200);
      list.scrollTop = 40;
      await wait();
      const m0 = list.scrollTop;
      const l2 = box(list);
      seen.length = 0;
      for (const t of spy) document.addEventListener(t, watch, true);
      await touchDrag(l2.left + 40, l2.top + 10, l2.left + 40, l2.top + 10 + 30, 6, 300);
      await sleep(300);
      await wait();
      for (const t of spy) document.removeEventListener(t, watch, true);
      check("scroller: the same pull from the middle scrolls the list, not the panel", list.scrollTop < m0 && near(top(), openTop, 0.5) && mine().length === 0, how() + " frame scrollTop " + frameEl.scrollTop + " openTop " + openTop + " list scrollTop " + m0 + " -> " + list.scrollTop + " seen " + seen.join(" "));
      window.scrollTo(0, 0);
      await wait();
    }

    // Render mid-drag: one that leaves the spec leaves the drag, and one
    // that changes `at` ends it with no record.
    {
      records.length = 0;
      const [x, y] = grip();
      await lscHost("touchhold " + f1(x) + " " + f1(y));
      await lscHost("touchto " + f1(x) + " " + f1(y + 30));
      await lscHost("touchto " + f1(x) + " " + f1(y + 60));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "60px", 500);
      byId("dmark").click();
      await wait();
      check("render mid-drag: a render that leaves the spec is applied", model("marked") === "true" && byId("dstate").textContent === "Marked", how());
      await lscHost("touchto " + f1(x) + " " + f1(y + 90));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "90px", 500);
      check("render mid-drag: and the drag goes on from there, transitions held off", panel.style.getPropertyValue("--lsc-drag") === "90px" && panel.style.getPropertyValue("transition-property") === "none" && near(top(), openTop + 90, 2), how() + " drag " + panel.style.getPropertyValue("--lsc-drag") + " transition-property " + JSON.stringify(panel.style.getPropertyValue("transition-property")));
      await lscHost("touchto " + f1(x) + " " + f1(y + 40));
      await lscHost("touchup");
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      check("render mid-drag: it ends as any drag does, here a cancel", got && types(mine()) === "lsc-drag" && near(top(), openTop, 1), how());
      await press(byId("dmark"));
      records.length = 0;
      await lscHost("touchhold " + f1(x) + " " + f1(y));
      await lscHost("touchto " + f1(x) + " " + f1(y + 40));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "40px", 500);
      byId("dshut").click();
      await wait();
      await rest();
      check("render mid-drag: a render that changes at ends the drag, the node goes to the new snap", model("dat") === "1" && near(top(), closedTop, 1) && panel.style.getPropertyValue("--lsc-drag") === "100%" && panel.style.getPropertyValue("transition-property") === "", how() + " drag " + panel.style.getPropertyValue("--lsc-drag"));
      await lscHost("touchup");
      await sleep(400);
      await wait();
      check("render mid-drag: and no record comes of it", mine().length === 0, how());
      await openIt();
    }

    // No claim: a tap fires the row's click and no drag record; a
    // vertical swipe on the row scrolls the page and sends nothing.
    {
      window.scrollTo(0, 0);
      await wait();
      records.length = 0;
      const r = box(orow);
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      await lscHost("touch " + f1(x) + " " + f1(y));
      await wait();
      check("no claim: a tap on the swipe row fires its on_click and sends no drag record", model("tapped") === "true" && mine().length === 0 && records.some((r) => r.type === "click"), how());
      await lscHost("touch " + f1(x) + " " + f1(y));
      await wait();
      records.length = 0;
      await touchDrag(x, y, x, y - 100, 6, 150);
      await sleep(300);
      await wait();
      check("no claim: a vertical swipe on the row scrolls the page and sends nothing", window.scrollY > 10 && mine().length === 0 && orow.style.getPropertyValue("--lsc-drag") === "0px", "scrollY " + window.scrollY + "; " + how());
      window.scrollTo(0, 0);
      await wait();
    }

    // Claim: a horizontal drag on the row does not scroll the page, and
    // the click after it is swallowed.
    {
      window.scrollTo(0, 0);
      records.length = 0;
      const r = box(orow);
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      const tappedBefore = model("tapped");
      await touchDrag(x + 60, y + 8, x - 60, y - 8, 6, 200);
      const got = await until(() => mine().length > 0, 2000);
      await rest();
      await lscHost("shot drag-row-revealed");
      check("claim: a horizontal drag on the row does not scroll the page, and its snap record comes", got && window.scrollY === 0 && types(mine()) === "lsc-snap-1" && model("oat") === "1", "scrollY " + window.scrollY + "; " + how());
      records.length = 0;
      const r2 = box(orow);
      await mouseDrag(r2.left + r2.width / 2 + 40, r2.top + r2.height / 2, r2.left + r2.width / 2 - 40, r2.top + r2.height / 2, 6, 200);
      await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      check("claim: the click after a real drag is swallowed", !records.some((r) => r.type === "click") && model("tapped") === tappedBefore, how() + " records " + records.map((r) => r.type).join(","));
      records.length = 0;
      const back = box(orow);
      await touchDrag(back.left + back.width / 2, back.top + back.height / 2, back.left + back.width / 2 + 100, back.top + back.height / 2, 5, 100);
      await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      check("claim: a drag back to the first snap sends that snap's record", types(mine()) === "lsc-snap-0" && model("oat") === "0" && near(box(orow).left, back.left + 80, 2), how());
      records.length = 0;
    }
    {
      // A drag's swallow expires: a touch's drag is followed by no click,
      // and a click that is not the drag's, a key's, comes later.
      const r = box(orow);
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      await touchDrag(x - 40, y, x + 40, y, 5, 100);
      await until(() => mine().length > 0, 2000);
      await rest();
      await sleep(600);
      records.length = 0;
      byId("dignore").focus();
      await key("Enter");
      check("claim: the swallow expires, so a click 600 ms after a drag is not its own", model("ignore") === "true" && records.some((r) => r.type === "click"), how());
      await key("Enter");
      records.length = 0;
    }
    {
      // A press, once nothing is being dragged, clicks again.
      const r = box(orow);
      await pressAt(r.left + 10, r.top + r.height / 2);
      check("claim: and the next press is a click again", records.some((r) => r.type === "click") && mine().length === 0, how());
    }
    // A layer's sheet: its panel's progress goes to the sheet, a row deeper
    // in it writes only its own, and a panel that goes while the sheet
    // stays open takes the sheet's progress with it. Last, since it
    // removes a node of the view.
    {
      const lopen = byId("lopen");
      const lsheet = byId("lsheet");
      const lpanel = byId("lpanel");
      const lrow = byId("lrow");
      lopen.scrollIntoView({ block: "center" });
      await wait();
      await press(lopen);
      await rest();
      const prog = (el) => el.style.getPropertyValue("--lsc-drag-progress");
      check("layer: the sheet opens, its panel at the first snap", model("lopen") === "true" && shown(lsheet) && lpanel.getAttribute("data-lsc-at") === "0", how());
      records.length = 0;
      const p = box(lpanel);
      const [px, py] = [p.right - 40, p.top + 20];
      await lscHost("touchhold " + f1(px) + " " + f1(py));
      await lscHost("touchto " + f1(px) + " " + f1(py + 50));
      await lscHost("touchto " + f1(px) + " " + f1(py + 100));
      await until(() => prog(lsheet) === "0.5", 500);
      check("layer: the panel, the sheet's direct child, gives the sheet its progress", prog(lsheet) === "0.5" && prog(lpanel) === "0.5", "sheet " + prog(lsheet) + " panel " + prog(lpanel));
      await lscHost("touchto " + f1(px) + " " + f1(py + 20));
      await lscHost("touchup");
      await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      records.length = 0;
      const r = box(lrow);
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      await lscHost("touchhold " + f1(x) + " " + f1(y));
      await lscHost("touchto " + f1(x - 30) + " " + f1(y));
      await lscHost("touchto " + f1(x - 60) + " " + f1(y));
      await until(() => prog(lrow) === "0.75", 500);
      check("layer: a row deeper in the sheet writes only its own progress", prog(lrow) === "0.75" && prog(lsheet) === "0" && prog(lpanel) === "0", "row " + prog(lrow) + " sheet " + prog(lsheet) + " panel " + prog(lpanel));
      await lscHost("touchup");
      await until(() => mine().length > 0, 2000);
      await rest();
      await wait();
      records.length = 0;
      const q = box(lpanel);
      const [qx, qy] = [q.right - 40, q.top + 20];
      await lscHost("touchhold " + f1(qx) + " " + f1(qy));
      await lscHost("touchto " + f1(qx) + " " + f1(qy + 50));
      await lscHost("touchto " + f1(qx) + " " + f1(qy + 100));
      await until(() => prog(lsheet) === "0.5", 500);
      const gone = patch([["remove", $mInfo(lpanel).id, 0, 0, "", ""]]);
      await wait();
      check("layer: a panel removed while its sheet stays open clears the sheet's progress", gone === null && !lpanel.isConnected && model("lopen") === "true" && prog(lsheet) === "" && $gCount === 3, gone + "; sheet " + JSON.stringify(prog(lsheet)) + " drags " + $gCount);
      await lscHost("touchup");
      await sleep(300);
      await wait();
      check("layer: and nothing is sent for it", mine().length === 0, how());
    }
  }
  // A toast: a manual popover (`ui.popover(manual: true)`), fixed to
  // the window's foot from a root far taller than the window, whose
  // `contain: paint` would hold a `position: fixed` box anywhere else.
  // Only the view opens and closes it, but a note, a manual popover inside
  // the menu, closes with the menu and says so. Without the Popover API
  // (`-fallback`) it is drawn in place, so only what closes it is checked.
  if (scene === "toast") {
    const fallback = variant === "fallback";
    if (!fallback) {
      await lscHost("viewport 390 844");
      await wait();
    }
    const app = document.getElementById("app");
    const toast = byId("toast");
    const show = byId("showToast");
    const hide = byId("hideToast");
    const more = byId("more");
    const undo = byId("undo");
    const menuBtn = byId("tmenuBtn");
    const menu = byId("tmenu");
    const note = byId("note");
    const noteBtn = byId("noteBtn");
    const isOpen = (el) => (fallback ? !el.hasAttribute("hidden") && shown(el) : el.matches(":popover-open"));
    // In view first: without the Popover API the toast sits at the root's
    // foot, far below the window.
    const tap = async (el) => {
      el.scrollIntoView({ block: "nearest" });
      await wait();
      await press(el);
    };
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " toast " + isOpen(toast) + " menu " + isOpen(menu) + " note " + isOpen(note);
    if (!fallback) {
      const rootBox = app.getBoundingClientRect();
      check("the window is 844 px tall and the root far taller, with contain: paint", innerHeight === 844 && rootBox.height > 2 * innerHeight && getComputedStyle(app).contain.includes("paint"), JSON.stringify([innerHeight, rootBox.height, getComputedStyle(app).contain]));
      same("it is written popover=\"manual\"", toast.getAttribute("popover"), "manual");
    }
    await tap(show);
    check("the view opens it, and focus stays on the button pressed", isOpen(toast) && model("toast") === "true" && active() === show, how());
    if (!fallback) {
      const t = toast.getBoundingClientRect();
      check("it sits at the window's foot, not the root's", Math.abs(t.bottom - innerHeight) <= 1 && t.bottom < app.getBoundingClientRect().bottom - innerHeight, JSON.stringify([t.top, t.bottom, innerHeight, app.getBoundingClientRect().bottom]));
      // The faults' box along the window's top: the toast covers its foot.
      globalThis.lscA11yBoxTop = true;
      a11yCheck("a toast open at the window's foot");
      globalThis.lscA11yBoxTop = false;
      await key("Escape");
      check("Escape leaves it open", isOpen(toast) && model("toast") === "true", how());
    }
    await tap(outsideBtn);
    check("a press outside it leaves it open", isOpen(toast) && model("toast") === "true", how());
    await tap(more);
    check("focus can enter it", active() === more && isOpen(toast), how());
    await tap(show);
    check("focus leaving it for the root leaves it open", active() === show && isOpen(toast) && model("toast") === "true", how());
    await tap(more);
    await tap(outsideBtn);
    check("focus leaving it for the page leaves it open", isOpen(toast) && model("toast") === "true", how());
    if (!fallback) {
      await tap(menuBtn);
      check("an auto popover opens beside it, and it stays open", isOpen(menu) && model("tmenu") === "true" && isOpen(toast), how());
      await tap(noteBtn);
      check("a note opens inside the menu, and the menu stays open", isOpen(note) && model("note") === "true" && isOpen(menu), how());
      await key("Escape");
      check("Escape closes the menu and the note in it, which says so, not the toast", !isOpen(menu) && !isOpen(note) && model("tmenu") === "false" && model("note") === "false" && isOpen(toast) && model("toast") === "true", how());
      window.scrollTo(0, 1500);
      await wait();
      const s2 = toast.getBoundingClientRect();
      check("scrolled, it still sits at the window's foot", scrollY > 0 && Math.abs(s2.bottom - innerHeight) <= 1, JSON.stringify([scrollY, s2.bottom, innerHeight]));
      window.scrollTo(0, 0);
      await wait();
    }
    await tap(hide);
    check("the view closes it, and focus stays on the button pressed", !isOpen(toast) && model("toast") === "false" && active() === hide, how());
    await tap(show);
    await tap(undo);
    check("Undo in it closes it, and focus goes back to Save, its opener", !isOpen(toast) && model("toast") === "false" && active() === show, how());
    // Closed with focus on the page (a timer's or a server's close, here the
    // page's `x`): focus stays on the page and the page does not scroll to
    // Save.
    await tap(show);
    window.scrollTo(0, 1200);
    document.activeElement.blur();
    await wait();
    const y = scrollY;
    await key("x");
    check("closed with focus on the page, it leaves focus and the scroll where they are", !isOpen(toast) && model("toast") === "false" && active() === document.body && scrollY === y && y > 0, how() + " scroll " + y + " then " + scrollY);
    window.scrollTo(0, 0);
    await wait();
  }
  return lines;
})().then(
  (lines) => lscHost("done " + lscHex(lines.concat(lscTaken.map((r) => "record " + r)).join("\n"))),
  (e) => lscHost("done " + lscHex("driver: FAIL " + (e && e.stack ? e.stack : String(e)))),
);
