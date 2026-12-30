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
//   rclick <x> <y>                a right press and release at a point
//   move <x> <y> [pen]            the pointer moves to a point, a mouse
//                                 or, with `pen`, a pen hovering
//   touch <x> <y>                 a touch's tap at a point
//   touchdrag <x0> <y0> <x1> <y1> <steps> <ms>
//                                 a touch down at the first point, <steps>
//                                 moves to the second over <ms>, then up
//   mousedrag <x0> <y0> <x1> <y1> <steps> <ms>
//                                 the same with a mouse's left button
//   touchhold <x> <y>             a touch goes down and stays; the answer is
//                                 its time, seconds since 1970
//   touchto <x> <y> [<at>]        the held touch moves to a point, at <at>
//                                 seconds since 1970 where that is given
//   touchup [<at>]                the held touch goes up, at <at> if given
//   touchcancel [<at>]            the held touch is cancelled (pointercancel)
//   twohold <x0> <y0> <x1> <y1>   two touches go down at once, at two points
//   twoto <x0> <y0> <x1> <y1>     both held touches move, in one touch event
//   twoup                         both held touches go up
//   mousehold <x> <y>             the mouse moves to a point and its left
//                                 button goes down there and stays
//   mouseto <x> <y>               the mouse moves to a point, its button held
//   mouseup <x> <y>               the held button is released at a point
//   shot <name>                   a screenshot of the page, which the test
//                                 writes to $LSC_LAYERS_SHOTS/<name>.png
//                                 where that is set
//   counters                      after a GC: documents, nodes and
//                                 listeners (`Memory.getDOMCounters`)
//   viewport <width> <height>     the window's size in CSS pixels
//                                 (`Emulation.setDeviceMetricsOverride`)
//   wheel <x> <y> <dy>            a mouse wheel's turn at a point, dy down
//   axtree                        Chrome's accessibility tree, whole
//                                 (`Accessibility.getFullAXTree`), as JSON
//   backend <id>                  the `backendNodeId` of the element whose
//                                 id is <id>
//   done <hex>                    the report, then nothing more
//
// A drag reads its speed from its events' own times, so a check that
// depends on it gives each move its time, as the first re-grab check
// does; one left to its round trips gets whatever gaps a loaded host
// makes.
//
// `globalThis.lscTestMode` is the scene ("menu", "modal", "nested", "locked", "lockedsheet", "sheet", "drag",
// "popup", "moves", "switch", "keys", "flow", "hint", "tip", "toast", "anim", "scroll", "scrollheld", "carousel", "observe", "unobserve", "pointer", "pagesheet", "splitpopup", "lockscroll", "manualdrop"), then "-fallback"
// where the page has no Popover API,
// "-nomove" where it has no `moveBefore`, "-mac" or "-safari" where it
// is macOS's, as Chrome or as Safari reports the platform, "-win"
// where it is Windows', "-ios" where `userAgentData` says iOS, and
// "-escape" or "-escape2" for the split Escape checks of the tip scene,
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
  const patchOf = (from, to) => S.lists[S.v[from] + ">" + S.v[to]];
  let state = 0;
  const records = [];
  // The app's loop: each waiting record through the model's edges.
  let settling = false;
  const settle = () => {
    if (settling) return;
    settling = true;
    try {
      for (let r = lscDomTake(); r !== null; r = lscDomTake()) {
        records.push(r);
        lscTaken.push(JSON.stringify(r));
        const edges = S.edges[String(state)] || {};
        // An end anchor's state is its record's value, "<pinned>,<count>".
        const to = edges[r.type + " " + r.id + " " + (r.type === "placed" || r.type === "lsc-anchor" || r.type === "lsc-length" || r.type === "lsc-childat" || r.type === "lsc-landed" ? r.value : r.key) + " " + r.checked];
        if (to === undefined) continue;
        const list = patchOf(state, to);
        const out = patch(list);
        if (out !== null) check("render " + state + ">" + to, false, out);
        state = to;
      }
    } finally {
      settling = false;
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
  const mountOut = patch(S.mount);
  same("mount", mountOut, null);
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
    if (scene === "pointer") {
      const pDown = (el, init) => el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "mouse", pointerId: 91, isPrimary: true, ...init }));
      const ctxPrevented = (el) => !el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      pDown(byId("pmenu"), { button: 0, buttons: 1, ctrlKey: true });
      check("on a Mac a Ctrl+primary press's contextmenu is prevented", ctxPrevented(byId("pmenu")) === true, "");
      check("and the next contextmenu, with no press before it, is not", ctxPrevented(byId("pmenu")) === false, "");
      pDown(byId("pplain"), { button: 0, buttons: 1, ctrlKey: true });
      check("a Ctrl+primary press on an element that does not opt in notes nothing", ctxPrevented(byId("pplain")) === false, "");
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
    if (fallback) check("and focus is on nothing: only a popover in the flow with no anchor gives it back", active() === document.body, nameOf(active()));
    await step(8, "reopen", () => press(btn), true);
    await step(9, "a click on the page's button outside the root closes it", () => press(outsideBtn), false);
    same("and focus lands on the outside button", active(), outsideBtn);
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
    if (fallback) {
      // A popover with an anchor gets no trigger exclusion: a press on a `popovertarget` button naming it closes it at the press, as ever.
      await press(btn);
      check("the menu opens again", isOpen(), how());
      await press(byId("actsTgt"));
      check("a press on a popovertarget button naming it closes it", !isOpen() && model("open") === "false", how());
    }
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
      // A return target inside the closing layer is passed over. The view
      // doesn't own this popover, so nothing holds it hidden once closed,
      // and this page's CSS still draws it: only the membrane's check that
      // the target is outside the layer keeps focus off its button. (Focus
      // the browser left in it stays: the membrane doesn't move it.)
      const tipIn = byId("tipIn");
      await press(tipBtn);
      check("it opens again, focus inside it", tip.matches(":popover-open") && inside(tip, active()), how());
      // Focus on the popover itself, not on its return target, so that
      // only a give-back into it would land there.
      tip.focus();
      tipBtn.style.setProperty("display", "none");
      await key("Escape");
      check("Escape closes it, its button hidden", !tip.matches(":popover-open"), how());
      check("the page still draws it closed", tip.checkVisibility({ visibilityProperty: true }) && tipIn.checkVisibility({ visibilityProperty: true }), getComputedStyle(tip).display);
      check("its return target inside it is passed over", active() !== tipIn, nameOf(active()));
      tipBtn.style.removeProperty("display");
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
      // Without the Popover API the menu opens unplaced, in the flow:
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

    if (!fallback && variant === undefined) {
      // Trusted-input repro for native light-dismiss closing an auto-popover
      // before `focusout` moves focus to an outside focusable element while
      // `document.activeElement === document.body`.
      // An outside `<label for="outside">` whose `mousedown` prevents default
      // keeps focus inside the open popover until native light-dismiss closes
      // the popover (`:popover-open` flips false before async `toggle` runs),
      // and native `<label>` click activation then fires `focusout` toward
      // `outsideBtn`. This reproduces on both click-based and pointerup-based
      // native light-dismiss browsers.
      const lbl = document.createElement("label");
      lbl.id = "outside-label";
      lbl.htmlFor = "outside";
      lbl.textContent = "Outside label";
      lbl.style.position = "fixed";
      lbl.style.right = "20px";
      lbl.style.top = "20px";
      lbl.style.padding = "8px";
      lbl.addEventListener("mousedown", (e) => e.preventDefault());
      document.body.appendChild(lbl);

      const divTab = document.createElement("div");
      divTab.id = "outside-div";
      divTab.tabIndex = 0;
      divTab.style.position = "fixed";
      divTab.style.right = "20px";
      divTab.style.top = "80px";
      divTab.style.padding = "12px";
      const divSpan = document.createElement("span");
      divSpan.id = "outside-span";
      divSpan.textContent = "Outside focusable container";
      divTab.appendChild(divSpan);
      document.body.appendChild(divTab);

      const rootId = $mInfo(btn.parentElement).id;
      same("anchored summary popover mounts", patch([
        ["create", 980, 0, 0, "details", ""],
        ["attr", 980, 0, 0, "open", ""],
        ["create", 981, 0, 0, "summary", ""],
        ["attr", 981, 0, 0, "id", "sum-trig"],
        ["createText", 982, 0, 0, "", "Sections"],
        ["insert", 982, 981, 0, "", ""],
        ["insert", 981, 980, 0, "", ""],
        ["create", 983, 0, 0, "div", ""],
        ["attr", 983, 0, 0, "id", "sum-panel"],
        ["attr", 983, 0, 0, "popover", "auto"],
        ["attr", 983, 0, 0, "anchor", "sum-trig"],
        ["listen", 983, 0, 0, "toggle", ""],
        ["create", 984, 0, 0, "a", ""],
        ["attr", 984, 0, 0, "id", "sum-link"],
        ["attr", 984, 0, 0, "href", "#orders"],
        ["createText", 985, 0, 0, "", "Orders"],
        ["insert", 985, 984, 0, "", ""],
        ["insert", 984, 983, 0, "", ""],
        ["insert", 983, 980, 0, "", ""],
        ["insert", 980, rootId, 0, "", ""],
      ]), null);
      await wait();
      const sumTrig = byId("sum-trig");
      const sumPanel = byId("sum-panel");
      const sumLink = byId("sum-link");
      const openAnchored = async () => {
        sumTrig.focus();
        same("anchored summary popover opens", patch([["showPopover", 983, 0, 0, "", ""]]), null);
        await wait();
        check("focus enters the anchored popover", sumPanel.matches(":popover-open") && active() === sumLink, nameOf(active()));
      };
      const tap = async (el) => {
        const r = el.getBoundingClientRect();
        await lscHost("touch " + (r.left + r.width / 2).toFixed(1) + " " + (r.top + r.height / 2).toFixed(1));
        await wait();
      };

      // 1. General menu auto-popover: trusted click on outside label that moves
      // focus after native light-dismiss must not steal focus back to `btn`.
      await press(btn);
      check("menu opens before outside label click", isOpen() && inside(menu, active()), how());
      await press(lbl);
      check("outside label click closes menu and keeps focus on outside button", !isOpen() && model("open") === "false" && active() === outsideBtn, how());

      // 2. Anchored `<details><summary>` auto-popover: same trusted input must
      // not steal focus back to `<summary>`.
      await openAnchored();
      await press(lbl);
      check("outside label click closes anchored popover and keeps focus on outside button", !sumPanel.matches(":popover-open") && active() === outsideBtn, "open=" + sumPanel.matches(":popover-open") + " focus=" + nameOf(active()));

      // 3. Trusted touch taps on outside focusable elements (menu -> button,
      // anchored summary popover -> child inside `[tabindex="0"]` container).
      await press(btn);
      check("menu opens before outside touch tap", isOpen() && inside(menu, active()), how());
      await tap(outsideBtn);
      check("outside touch tap closes menu and keeps focus on outside button", !isOpen() && model("open") === "false" && active() === outsideBtn, how());

      await openAnchored();
      await tap(divSpan);
      check("outside touch tap closes anchored popover and keeps focus on outside container", !sumPanel.matches(":popover-open") && active() === divTab, "open=" + sumPanel.matches(":popover-open") + " focus=" + nameOf(active()));

      same("anchored summary popover removed", patch([["remove", 980, 0, 0, "", ""]]), null);
      lbl.remove();
      divTab.remove();
      await wait();
      same("tables stay clean after trusted focusout checks", tables(), tablesBefore);

      // Native Tab / Shift+Tab / Escape from focusable anchors inside a popover
      // whose anchor or popupOf owner is a container holding a search input:
      // passing the container itself as showPopover({ source }) makes the browser
      // resume forward Tab at the container's first child (the input) instead of
      // advancing outside the container, and makes backward Shift+Tab skip the input.
      const runTabChecks = async (label, placementAttr, placementVal, insideWrap, isPopup) => {
        const mountOps = [
          ["create", 960, 0, 0, "div", ""],
          ["create", 961, 0, 0, "header", ""],
          ["create", 962, 0, 0, "div", ""],
          ["attr", 962, 0, 0, "id", "search-wrap"],
          ["create", 963, 0, 0, "input", ""],
          ["attr", 963, 0, 0, "id", "shell-search"],
          ["attr", 963, 0, 0, "type", "search"],
          ["insert", 963, 962, 0, "", ""],
          ["create", 964, 0, 0, "div", ""],
          ["attr", 964, 0, 0, "id", "search-pop"],
          ["attr", 964, 0, 0, "popover", "auto"],
          ["listen", 964, 0, 0, "close", ""],
          ["create", 965, 0, 0, "a", ""],
          ["attr", 965, 0, 0, "id", "hit-one"],
          ["attr", 965, 0, 0, "href", "#one"],
          ["createText", 966, 0, 0, "", "Hit one"],
          ["insert", 966, 965, 0, "", ""],
          ["create", 967, 0, 0, "a", ""],
          ["attr", 967, 0, 0, "id", "hit-two"],
          ["attr", 967, 0, 0, "href", "#two"],
          ["createText", 968, 0, 0, "", "Hit two"],
          ["insert", 968, 967, 0, "", ""],
          ["insert", 965, 964, 0, "", ""],
          ["insert", 967, 964, 0, "", ""],
          ["insert", 962, 961, 0, "", ""],
          ["insert", 964, insideWrap ? 962 : 961, 0, "", ""],
          ["insert", 961, 960, 0, "", ""],
          ["create", 969, 0, 0, "button", ""],
          ["attr", 969, 0, 0, "id", "outside-act"],
          ["attr", 969, 0, 0, "type", "button"],
          ["createText", 970, 0, 0, "", "Outside action"],
          ["insert", 970, 969, 0, "", ""],
          ["insert", 969, 960, 0, "", ""],
          ["insert", 960, rootId, 0, "", ""],
        ];
        if (placementAttr) mountOps.splice(11, 0, ["attr", 964, 0, 0, placementAttr, placementVal]);
        same(label + " mounts", patch(mountOps), null);
        await wait();
        const searchIn = byId("shell-search");
        const searchPop = byId("search-pop");
        const hitOne = byId("hit-one");
        const hitTwo = byId("hit-two");
        const outsideAct = byId("outside-act");
        const openAt = async (targetId, targetEl) => {
          await press(searchIn);
          same(label + " opens", patch([["showPopover", 964, 0, 0, "", ""]]), null);
          await wait();
          same(label + " focuses hit-one", patch([["focus", 965, 0, 0, "", ""]]), null);
          await wait();
          if (targetId !== 965) {
            same(label + " focuses hit-two", patch([["focus", targetId, 0, 0, "", ""]]), null);
            await wait();
          }
          check(label + " ready on target", searchPop.matches(":popover-open") && active() === targetEl, "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()));
        };

        // 1. Native Tab from last item inside popover closes popover and advances to outside button.
        await openAt(967, hitTwo);
        let recsBefore = records.length;
        await key("Tab");
        let gotClose = records.slice(recsBefore).some((r) => r.type === "close" && r.id === 964);
        if (gotClose) patch([["hidePopover", 964, 0, 0, "", ""]]);
        await wait();
        check(
          label + " native Tab closes popover and moves focus to outside button",
          !searchPop.matches(":popover-open") && gotClose && active() === outsideAct,
          "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
        );

        // 2. Native Shift+Tab from first item inside popover moves focus back to search input.
        await openAt(965, hitOne);
        recsBefore = records.length;
        await key("Tab", "shift");
        gotClose = records.slice(recsBefore).some((r) => r.type === "close" && r.id === 964);
        if (gotClose) patch([["hidePopover", 964, 0, 0, "", ""]]);
        await wait();
        if (isPopup) {
          check(
            label + " native Shift+Tab returns to search input keeping popup open",
            searchPop.matches(":popover-open") && !gotClose && active() === searchIn,
            "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
          );
          patch([["hidePopover", 964, 0, 0, "", ""]]);
          await wait();
        } else {
          check(
            label + " native Shift+Tab closes popover and moves focus to search input",
            !searchPop.matches(":popover-open") && gotClose && active() === searchIn,
            "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
          );
        }

        // 3. Native Escape from inside popover closes popover and returns focus to search input.
        await openAt(967, hitTwo);
        recsBefore = records.length;
        await key("Escape");
        gotClose = records.slice(recsBefore).some((r) => r.type === "close" && r.id === 964);
        if (gotClose) patch([["hidePopover", 964, 0, 0, "", ""]]);
        await wait();
        check(
          label + " Escape closes popover and returns focus to search input",
          !searchPop.matches(":popover-open") && gotClose && active() === searchIn,
          "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
        );

        if (isPopup) {
          // 4. Stale-redraw reopen after native Tab dismissal: an intervening
          // redraw that sends showPopover while focus is on the outside button
          // followed by the app's hidePopover dismiss must not steal focus back
          // to the popup's owner.
          await openAt(967, hitTwo);
          recsBefore = records.length;
          await key("Tab");
          gotClose = records.slice(recsBefore).some((r) => r.type === "close" && r.id === 964);
          check(
            label + " native Tab dismisses popup before stale redraw",
            !searchPop.matches(":popover-open") && gotClose && active() === outsideAct,
            "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
          );
          same(label + " stale redraw reopens popup while focus is outside", patch([["showPopover", 964, 0, 0, "", ""]]), null);
          await wait();
          check(
            label + " stale redraw keeps focus on outside button",
            searchPop.matches(":popover-open") && active() === outsideAct,
            "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
          );
          same(label + " view dismiss closes reopened popup", patch([["hidePopover", 964, 0, 0, "", ""]]), null);
          await wait();
          check(
            label + " view dismiss after stale redraw keeps focus on outside button",
            !searchPop.matches(":popover-open") && active() === outsideAct,
            "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
          );

          // 5. Direct open while focus is on an outside button, then view close
          // without focus ever entering the popup, leaves focus on outsideAct.
          await press(outsideAct);
          same(label + " direct open while outside", patch([["showPopover", 964, 0, 0, "", ""]]), null);
          await wait();
          check(
            label + " direct open while outside keeps focus on outside button",
            searchPop.matches(":popover-open") && active() === outsideAct,
            "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
          );
          same(label + " direct view close while outside", patch([["hidePopover", 964, 0, 0, "", ""]]), null);
          await wait();
          check(
            label + " direct view close while outside keeps focus on outside button",
            !searchPop.matches(":popover-open") && active() === outsideAct,
            "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
          );

          // 6. When focus enters a popup that opened while outside, both view
          // close and Escape return focus to a focusable owner.
          if (placementVal === "shell-search") {
            await press(outsideAct);
            same(label + " open while outside before focus enters", patch([["showPopover", 964, 0, 0, "", ""]]), null);
            await wait();
            same(label + " move focus into popup", patch([["focus", 965, 0, 0, "", ""]]), null);
            await wait();
            check(label + " focus entered popup", searchPop.matches(":popover-open") && active() === hitOne, "focus=" + nameOf(active()));
            same(label + " view close after focus entered popup", patch([["hidePopover", 964, 0, 0, "", ""]]), null);
            await wait();
            check(
              label + " view close after focus entered popup returns focus to owner",
              !searchPop.matches(":popover-open") && active() === searchIn,
              "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
            );

            await press(outsideAct);
            same(label + " reopen while outside before Escape", patch([["showPopover", 964, 0, 0, "", ""]]), null);
            await wait();
            same(label + " move focus into popup before Escape", patch([["focus", 965, 0, 0, "", ""]]), null);
            await wait();
            recsBefore = records.length;
            await key("Escape");
            gotClose = records.slice(recsBefore).some((r) => r.type === "close" && r.id === 964);
            if (gotClose) patch([["hidePopover", 964, 0, 0, "", ""]]);
            await wait();
            check(
              label + " Escape after focus entered popup returns focus to owner",
              !searchPop.matches(":popover-open") && gotClose && active() === searchIn,
              "open=" + searchPop.matches(":popover-open") + " gotClose=" + gotClose + " focus=" + nameOf(active()),
            );
          }

          // 7. Normal open while focus is in searchIn, move into popup, view close
          // returns focus to searchIn.
          await openAt(967, hitTwo);
          same(label + " view close from normal open", patch([["hidePopover", 964, 0, 0, "", ""]]), null);
          await wait();
          check(
            label + " view close from normal open returns focus to search input",
            !searchPop.matches(":popover-open") && active() === searchIn,
            "open=" + searchPop.matches(":popover-open") + " focus=" + nameOf(active()),
          );
        }

        same(label + " removed", patch([["remove", 960, 0, 0, "", ""]]), null);
        await wait();
      };
      await runTabChecks("plain popover", null, null, true, false);
      await runTabChecks("anchor input popover", "anchor", "shell-search", true, false);
      await runTabChecks("anchor wrap popover (child)", "anchor", "search-wrap", true, false);
      await runTabChecks("anchor wrap popover (sibling)", "anchor", "search-wrap", false, false);
      await runTabChecks("popupOf input popover", "popupof", "shell-search", true, true);
      await runTabChecks("popupOf wrap popover (child)", "popupof", "search-wrap", true, true);
      await runTabChecks("popupOf wrap popover (sibling)", "popupof", "search-wrap", false, true);
      same("tables stay clean after popover Tab checks", tables(), tablesBefore);
    }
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
    // Tab goes round a modal: never the page behind it, and never off the
    // page, as the browser's own Tab would from its last element.
    const seen = [];
    for (const how2 of [undefined, "shift"]) {
      for (let i = 0; i < 8; i++) {
        await key("Tab", how2);
        const a = active();
        seen.push(nameOf(a));
        if (!inside(dlg, a)) check("Tab stays in the modal", false, seen.join(" "));
      }
    }
    check("Tab moves in the modal and nowhere else", seen.includes("lsc-app-done") && seen.includes("lsc-app-ask"), seen.join(" "));
    // Its last stop is a radio group, one stop as the browser has it, with
    // its middle radio checked.
    byId("done").focus();
    await key("Tab");
    same("Tab from Done goes into the radio group, to its checked radio", active(), byId("sizeM"));
    await key("Tab");
    same("Tab from the group, the modal's last stop, goes to its first", active(), more);
    await key("Tab", "shift");
    same("and Shift+Tab from its first to the group's checked radio", active(), byId("sizeM"));
    await key("Tab", "shift");
    same("Shift+Tab from the group goes back to Done", active(), byId("done"));
    // A consuming binding (`ui.onKey("Escape", msg, consume: true)`) on an element in the modal keeps Escape from closing it, while focus is inside the element.
    const rowEdit = byId("rowedit");
    rowEdit.focus();
    const recordsBefore = records.length;
    await key("Escape");
    check("Escape in a consuming element reaches the app and leaves the modal open", modal(dlg) && model("open") === "true" && records.slice(recordsBefore).some((r) => r.type === "keydown" && r.key === "Consume+Escape"), how());
    await key("Escape");
    check("a second Escape there is consumed too", modal(dlg) && model("open") === "true", how());
    // A consuming paste listener inserts nothing and still tells the app the clipboard's text; one that does not consume lets the browser insert it.
    const taken = byId("pastetake");
    taken.focus();
    const pastesBefore = records.length;
    await lscHost("paste taken-text");
    await wait();
    same("a consumed paste inserts nothing", taken.value, "");
    check("a consumed paste reaches the app with the text", records.slice(pastesBefore).some((r) => r.type === "paste" && r.value === "taken-text"), how());
    check("a consumed paste leaves the modal open", modal(dlg) && model("open") === "true", how());
    const let1 = byId("pastelet");
    let1.focus();
    const letBefore = records.length;
    await lscHost("paste let-text");
    await wait();
    same("an unconsumed paste inserts the text", let1.value, "let-text");
    check("an unconsumed paste reaches the app with the text", records.slice(letBefore).some((r) => r.type === "paste" && r.value === "let-text"), how());
    // `ui.onPasteOnly(msg, accept: [.url])`, with trusted pastes: ordinary text is the browser's (it
    // replaces the selection, gives one input and native undo takes it back), and a link is the
    // app's once, inserting nothing. Not covered here: file bytes, which the runtime never reads
    // (a files paste is the membrane driver's synthetic case), and IME composition, which it does
    // not handle specially.
    const only = byId("pasteonly");
    only.value = "hello world";
    only.focus();
    only.setSelectionRange(0, 5);
    const onlyBefore = records.length;
    await lscHost("paste abc");
    await wait();
    same("a text paste replaces the selection", only.value, "abc world");
    const typed = records.slice(onlyBefore);
    same("it gives one input and no paste record", typed.filter((r) => r.type === "input").length + "," + typed.filter((r) => r.type === "paste").length, "1,0");
    await lscHost("undo");
    await wait();
    same("native undo restores the text", only.value, "hello world");
    same("and the selection", only.selectionStart + "," + only.selectionEnd, "0,5");
    const linkBefore = records.length;
    await lscHost("paste https://example.com/a");
    await wait();
    same("an accepted link inserts nothing", only.value, "hello world");
    const took = records.slice(linkBefore);
    same("it is the app's once, with no input", took.filter((r) => r.type === "paste").length + "," + took.filter((r) => r.type === "input").length, "1,0");
    check("its record holds the link", took.some((r) => r.type === "paste" && r.value === "https://example.com/a"), how());
    // Typing around a refused paste, all trusted: the browser's undo takes back the typing
    // after the paste, then the paste, then the typing before it, one step each, and the app hears
    // each step as an input with the field's text. An accepted link in between adds no undo step:
    // the app takes it and the browser inserts nothing.
    only.value = "";
    only.focus();
    const lastInput = (from) => {
      const inputs = records.slice(from).filter((r) => r.type === "input");
      return inputs.length === 0 ? null : inputs[inputs.length - 1].value;
    };
    const runBefore = records.length;
    for (const k of ["h", "i"]) await key(k);
    same("typed text goes in", only.value, "hi");
    same("and reaches the app", lastInput(runBefore), "hi");
    const refusedBefore = records.length;
    await lscHost("paste abc");
    await wait();
    same("a refused paste goes in at the caret, after the typing", only.value, "hiabc");
    const refused = records.slice(refusedBefore);
    same("as one input with the field's text and no paste record", refused.filter((r) => r.type === "input").map((r) => r.value).join("|") + "," + refused.filter((r) => r.type === "paste").length, "hiabc,0");
    const midLinkBefore = records.length;
    await lscHost("paste https://example.com/d");
    await wait();
    same("an accepted link between the typing inserts nothing", only.value, "hiabc");
    const midLink = records.slice(midLinkBefore);
    same("and is the app's once, with no input", midLink.filter((r) => r.type === "paste").length + "," + midLink.filter((r) => r.type === "input").length, "1,0");
    for (const k of ["x", "y"]) await key(k);
    same("typing after the paste goes in after it", only.value, "hiabcxy");
    same("the run gives one paste record, the link's", records.slice(runBefore).filter((r) => r.type === "paste").map((r) => r.value).join("|"), "https://example.com/d");
    for (const [n, want, what] of [
      [1, "hiabc", "the typing after the paste"],
      [2, "hi", "the refused paste, whole"],
      [3, "", "the typing before it"],
    ]) {
      const undoBefore = records.length;
      await lscHost("undo");
      await wait();
      same("undo " + n + " takes back " + what, only.value, want);
      same("and the app hears the field's text", lastInput(undoBefore), want);
    }
    const ro = byId("pasteonlyro");
    ro.value = "keep";
    ro.focus();
    ro.select();
    const roBefore = records.length;
    await lscHost("paste abc");
    await wait();
    same("a read-only field stays native: a text paste inserts nothing", ro.value, "keep");
    same("and dispatches nothing", records.slice(roBefore).length, 0);
    // An accepted link is the runtime's read-only case: the runtime leaves any paste into a readonly
    // field to the browser, so the link is not taken either.
    const roLinkBefore = records.length;
    await lscHost("paste https://example.com/c");
    await wait();
    same("a link pasted into a read-only field inserts nothing", ro.value, "keep");
    same("and is not the app's: nothing dispatches", records.slice(roLinkBefore).length, 0);
    const off = byId("pasteonlyoff");
    document.activeElement.blur();
    off.focus();
    // A trusted paste cannot target a disabled field, so refusing focus is the whole guarantee.
    same("a disabled field takes no focus", document.activeElement === off, false);
    const offBefore = records.length;
    await lscHost("paste https://example.com/b");
    await wait();
    same("so a trusted paste reaches no field and dispatches nothing", records.slice(offBefore).length, 0);
    more.focus();
    await key("Escape");
    check("Escape outside the consuming element closes it", !dlg.open && model("open") === "false", how());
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
      if (!inside(confirm, a)) check("Tab stays in the inner modal", false, nameOf(a));
    }
    byId("yes").focus();
    await key("Tab", "shift");
    same("Shift+Tab from the inner modal's first goes to its last", active(), byId("no"));
    await key("Tab");
    same("and Tab back round to its first", active(), byId("yes"));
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

  if (scene === "locked") {
    // `dismissible: false` on the outer modal; the confirm inside it is dismissible.
    const openBtn = byId("open");
    const dlg = byId("dlg");
    const ask = byId("ask");
    const confirm = byId("confirm");
    const modal = (d) => d.open && d.matches(":modal");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " records " + records.length;
    await press(openBtn);
    check("a click opens the locked modal", modal(dlg) && inside(dlg, active()), how());
    a11yCheck("an open locked modal");
    const k = records.length;
    await key("Escape");
    await key("Escape");
    check("Escape leaves it open, twice, and sends no close", modal(dlg) && model("open") === "true" && records.length === k, how());
    const d = dlg.getBoundingClientRect();
    await pressAt(d.left + 2, d.top + 2);
    await pressAt(4, 4);
    check("a press on its backdrop leaves it open and sends no close", modal(dlg) && model("open") === "true" && records.length === k, how());
    for (let i = 0; i < 6; i++) {
      await key("Tab");
      const a = active();
      if (!(a === null || a === document.body || inside(dlg, a))) check("Tab stays in the locked modal", false, nameOf(a));
    }
    // The browser's own close request is refused too, where it has one.
    if (typeof dlg.requestClose === "function") {
      dlg.requestClose();
      await wait();
      check("the browser's own close request leaves it open", modal(dlg) && records.length === k, how());
    }
    // A dismissible modal over it: Escape closes that one only, then nothing.
    await press(ask);
    check("a dismissible modal opens over the locked one", modal(confirm) && inside(confirm, active()), how());
    await key("Escape");
    check("Escape closes the top one only", !confirm.open && modal(dlg) && model("confirm") === "false" && active() === ask, how());
    await key("Escape");
    check("the next Escape leaves the locked one open", modal(dlg) && model("open") === "true", how());
    // The view closes it, and focus goes back.
    await press(byId("done"));
    check("the view closes it, focus back on its opener", !dlg.open && model("open") === "false" && active() === openBtn, how());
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

  if (scene === "lockedsheet") {
    // A sheet with `ui.dismissible(false)`: only the view closes it.
    const openSheet = byId("openSheet");
    const sheet = byId("sheet");
    const shut = byId("shut");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " records " + records.length;
    await press(openSheet);
    check("a click opens the locked sheet, focus inside it", shown(sheet) && inside(sheet, active()), how());
    a11yCheck("an open locked sheet");
    const k = records.length;
    await key("Escape");
    await key("Escape");
    check("Escape leaves it open, twice, and sends no close", shown(sheet) && model("open") === "true" && records.length === k, how());
    const s = sheet.getBoundingClientRect();
    await pressAt(s.left + 6, s.top + 6);
    check("a press on its scrim leaves it open and sends no close", shown(sheet) && model("open") === "true" && records.length === k, how());
    for (let i = 0; i < 4; i++) {
      await key("Tab");
      if (!inside(sheet, active())) check("Tab stays in the locked sheet", false, nameOf(active()));
    }
    await press(shut);
    check("the view closes it, focus back on its opener", !shown(sheet) && model("open") === "false" && active() === openSheet, how());
  }

  if (scene === "sheet") {
    const openSheet = byId("openSheet");
    if (variant === "novis") {
      // The membrane captured it as it loaded, so this page judges without it.
      check("this engine has no checkVisibility", typeof Element.prototype.checkVisibility !== "function", typeof Element.prototype.checkVisibility);
    }
    const sheet = byId("sheet");
    const nav = byId("nav");
    const main = byId("main");
    const mark = byId("mark");
    const shut = byId("shut");
    const unmark = byId("unmark");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active());
    check("a closed sheet is hidden, page CSS or not", sheet.hidden && !shown(sheet), getComputedStyle(sheet).display);
    // A sheet takes focus without scrolling what holds it, as AppShell's
    // contained sheet must while it slides in from off the edge: here its
    // frame scrolls, and the sheet is drawn past the frame's right edge, so
    // its first control is out of view as focus goes in.
    const frame = byId("frame");
    frame.style.setProperty("overflow", "auto");
    sheet.style.setProperty("translate", "150% 0");
    window.scrollTo(0, 0);
    await press(openSheet);
    check("a sheet out of view takes focus", inside(sheet, active()), how());
    same("and opening it scrolls neither its frame nor the page", [frame.scrollLeft, frame.scrollTop, document.scrollingElement.scrollLeft, document.scrollingElement.scrollTop].join(), "0,0,0,0");
    sheet.style.removeProperty("translate");
    frame.style.removeProperty("overflow");
    await key("Escape");
    check("Escape closes it again", !shown(sheet) && model("open") === "false", how());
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
    // A last tabbable the page does not draw is not the last stop: Tab
    // from the one before it wraps to the first, where the browser's own
    // Tab would leave the sheet (the page outside its frame is not inert).
    // Without `checkVisibility` this holds only if the membrane reads
    // boxes and computed visibility itself.
    const second = byId("second");
    for (const [prop, value] of [["visibility", "hidden"], ["display", "none"]]) {
      shut.style.setProperty(prop, value);
      second.focus();
      await key("Tab");
      same("Tab past a last element with " + prop + ": " + value + " wraps to the first", active(), mark);
      shut.style.removeProperty(prop);
    }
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
    // An opener the page stops drawing while the sheet is open, as a
    // breakpoint hides AppShell's menu button: focus goes, without
    // scrolling, to the sheet's `ui.returnFocusTo` element (Inbox); with
    // that hidden too, to the nearest drawn ancestor of the opener that
    // takes focus; with none, it stays where the browser put it. The frame
    // is a short scroller here, its folders padded down so that Inbox and
    // #main sit out of its view: a focus that scrolled would move it.
    const inbox = byId("inbox");
    const retIn = byId("retIn");
    const scrolls = () => [frame.scrollTop, document.scrollingElement.scrollLeft, document.scrollingElement.scrollTop].join();
    const away = () => {
      frame.style.setProperty("overflow", "auto");
      frame.style.setProperty("height", "120px");
      nav.style.setProperty("padding-top", "3000px");
      frame.scrollTop = 0;
      window.scrollTo(0, 0);
    };
    const near = () => {
      frame.style.removeProperty("overflow");
      frame.style.removeProperty("height");
      nav.style.removeProperty("padding-top");
    };
    // The opener hidden, closed by Escape.
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    away();
    check("Inbox is out of the frame's view", inbox.getBoundingClientRect().top > frame.getBoundingClientRect().bottom, JSON.stringify([inbox.getBoundingClientRect().top, frame.getBoundingClientRect().bottom]));
    await key("Escape");
    check("a sheet whose opener is hidden closes on Escape", !shown(sheet) && model("open") === "false", how());
    same("focus goes to its returnFocusTo element", active(), inbox);
    same("without scrolling the frame or the page", scrolls(), "0,0,0");
    near();
    // The opener kept in the layout but not drawn (`visibility: hidden`):
    // passed over the same way.
    openSheet.style.removeProperty("display");
    await press(openSheet);
    openSheet.style.setProperty("visibility", "hidden");
    await key("Escape");
    check("a sheet whose opener is visibility: hidden closes on Escape", !shown(sheet) && model("open") === "false", how());
    same("focus goes to its returnFocusTo element past it", active(), inbox);
    openSheet.style.removeProperty("visibility");
    // The opener hidden, closed by the view (its Close button), as
    // AppShell's controlled sheet closes at a breakpoint.
    openSheet.style.removeProperty("display");
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    away();
    shut.focus({ preventScroll: true });
    await key("Enter");
    check("the view closes it with its opener hidden", !shown(sheet) && model("open") === "false", how());
    same("focus goes to its returnFocusTo element there too", active(), inbox);
    same("without scrolling", scrolls(), "0,0,0");
    near();
    // That one hidden too: the opener's nearest drawn ancestor that takes focus.
    openSheet.style.removeProperty("display");
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    inbox.style.setProperty("display", "none");
    main.setAttribute("tabindex", "-1");
    away();
    await key("Escape");
    same("with that hidden too, the opener's nearest drawn ancestor that takes focus", active(), main);
    same("without scrolling", scrolls(), "0,0,0");
    near();
    // Neither: focus stays where the browser put it.
    openSheet.style.removeProperty("display");
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    main.removeAttribute("tabindex");
    await key("Escape");
    check("with none, focus stays where the browser put it", !shown(sheet) && (active() === null || active() === document.body), how());
    openSheet.style.removeProperty("display");
    inbox.style.removeProperty("display");
    // A return target inside the sheet itself is passed over. The sheet is
    // hidden by then, so the drawn check alone passes it over here; the
    // menu scene's page-owned popover tests the layer check itself.
    await press(retIn);
    check("the view names Mark folders, inside the sheet", model("retin") === "true", how());
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    main.setAttribute("tabindex", "-1");
    await key("Escape");
    same("a return target inside the closing sheet is passed over for the ancestor", active(), main);
    openSheet.style.removeProperty("display");
    await press(retIn);
    check("and the view names Inbox again", model("retin") === "false", how());
    // An element outside the root with the return target's page id, first
    // in the document: passed over too.
    await press(openSheet);
    openSheet.style.setProperty("display", "none");
    const decoy = document.createElement("button");
    decoy.id = inbox.id;
    decoy.textContent = "Not the app's";
    document.body.prepend(decoy);
    await key("Escape");
    same("a return target id outside the root is passed over for the ancestor", active(), main);
    decoy.remove();
    openSheet.style.removeProperty("display");
    main.removeAttribute("tabindex");
    // A disabled, an inert and a removed opener give way too.
    await press(openSheet);
    openSheet.disabled = true;
    await key("Escape");
    same("a disabled opener gives way to the return target", active(), inbox);
    openSheet.disabled = false;
    await press(openSheet);
    openSheet.setAttribute("inert", "");
    await key("Escape");
    same("an inert opener gives way to it", active(), inbox);
    openSheet.removeAttribute("inert");
    const openerParent = openSheet.parentNode;
    const openerNext = openSheet.nextSibling;
    await press(openSheet);
    openSheet.remove();
    await key("Escape");
    same("a removed opener gives way to it", active(), inbox);
    openerParent.insertBefore(openSheet, openerNext);
    await press(openSheet);
    await key("Escape");
    same("and a drawn opener takes focus back as ever", active(), openSheet);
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
    await press(q);
    await key("ArrowDown");
    await press(outsideText);
    check("a press on page text outside closes it and gives no focus back to the field", !isOpen() && active() === document.body && model("open") === "false", how());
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
      lastList = patchOf(from, state) || [];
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
    const inFlow0 = (el) => shown(el) && !el.hidden && !el.hasAttribute("popover") && !el.matches(":popover-open");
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
    check("and focus is on nothing: only a popover in the flow with no anchor gives it back", active() === document.body, nameOf(active()));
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
    // A panel with no `ui.anchor`: its own CSS places it, the membrane only
    // opens and closes it, and its `ui.popoverTarget` trigger is not outside.
    const freeBtn = byId("freeBtn");
    const free = byId("free");
    const freeItem = byId("freeItem");
    const otherBtn = byId("freeOther");
    const unplaced = (el) => {
      const st = el.style;
      return getComputedStyle(el).position === "static" && st.position === "" && st.inset === "" && st.top === "" && st.left === "" && st.margin === "" && st.getPropertyValue("position-area") === "";
    };
    const expanded = () => freeBtn.getAttribute("aria-expanded");
    check("an unanchored flow popover is closed and held hidden", !shown(free) && free.hidden && !free.hasAttribute("popover") && expanded() === "false", how());
    await press(freeBtn);
    check("its trigger opens it in the flow, placed by the page's CSS alone", inFlow0(free) && model("free") === "true" && unplaced(free) && free.parentElement === freeBtn.parentElement, how() + " " + free.getAttribute("style"));
    check("the trigger's aria-expanded (the view's) follows it", expanded() === "true", expanded());
    a11yCheck("an unanchored flow popover");
    await press(free, 0.5, 0.5);
    check("a press inside it keeps it open", shown(free) && model("free") === "true", how());
    await press(freeBtn);
    check("its trigger's second press closes it once, with no reopen", !shown(free) && model("free") === "false" && expanded() === "false", how());
    await press(freeBtn);
    check("and a third opens it again", shown(free) && model("free") === "true", how());
    await press(freeBtn);
    await wait();
    check("and a fourth closes it, still", !shown(free) && model("free") === "false", how());
    await press(freeBtn);
    freeItem.focus();
    await key("Escape");
    check("Escape with focus in the panel closes it", !shown(free) && model("free") === "false", how());
    same("and focus goes back to its trigger", active(), freeBtn);
    await press(freeBtn);
    freeBtn.focus();
    await key("Escape");
    check("Escape with focus on the trigger closes it", !shown(free) && model("free") === "false", how());
    same("and focus stays on the trigger", active(), freeBtn);
    await press(freeBtn);
    freeItem.focus();
    await key("Tab");
    check("Tab out of the panel closes it", !shown(free) && model("free") === "false", how());
    check("and focus stays where Tab put it, not pulled back by returnFocusTo", active() !== freeBtn && !inside(free, active()) && active() !== document.body, how());
    await press(freeBtn);
    freeItem.focus();
    await key("Tab", "shift");
    check("Shift+Tab out of the panel onto its trigger closes it", !shown(free) && model("free") === "false", how());
    same("with focus on the trigger", active(), freeBtn);
    await press(freeBtn);
    await press(outsideText);
    check("a press on the page's text outside the root closes it", !shown(free) && model("free") === "false", how());
    same("and a press that lands on nothing that takes focus returns it to the trigger", active(), freeBtn);
    await press(freeBtn);
    await press(otherBtn);
    check("the press that closes it is not swallowed: a control outside it still acts", !shown(free) && model("free") === "false" && model("other") === "true", how());
    same("and focus is on the control that was pressed, not pulled back", active(), otherBtn);
    await press(otherBtn);
    check("and acts again on the next press", model("other") === "false", how());
    window.scrollTo(0, 0);
    await wait();
  }
  // A page with no hint attaches none of the hints' listeners (their kill switch).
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
      const list = next === undefined ? undefined : patchOf(state, Number(next));
      if (list === undefined) return "no list from " + S.names[String(state)] + " to " + want;
      const out = patch(list);
      state = Number(next);
      return out;
    };
    // Edge flipping: a hint above its trigger as another app's is, one that flips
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
      // Popovers bounded by a box of the view (`boundary:`): centred above a
      // button at the box's top right corner, one flips below the button and slides
      // left to stay in the box, though the window has room above and right; later
      // a right turn to left, a slide right at the left edge and a left turn to right. Its
      // `data-side` and its `ui.onPlaced` record say the side it took.
      const bndBtn = byId("bndBtn");
      const bndBox = byId("bnd");
      const bndPop = byId("bndPop");
      window.scrollBy(0, box(bndBox).top - 200);
      await wait();
      const placedBefore = records.length;
      await press(bndBtn);
      b = box(bndBtn);
      mb = box(bndPop);
      const bx = box(bndBox);
      check("a popover bounded by a box flips below its button, which has no room above it in the box, 4px away", model("bnd_pop") === "true" && shown(bndPop) && b.top - bx.top < mb.height + 4 && b.top > mb.height + 4 && near(mb.top, b.bottom + 4), JSON.stringify([bx.top, b.top, b.bottom, mb.top, mb.height]) + " " + how());
      check("and slides left to stay in the box, its right edge at the box's, though the window has room", near(mb.right, bx.right) && bx.right + mb.width / 2 < vw, JSON.stringify([vw, bx.right, b.right, mb.right]) + " " + how());
      check("it writes the side it took as data-side, bottom", bndPop.getAttribute("data-side") === "bottom", String(bndPop.getAttribute("data-side")));
      check("and sent placed records, each with that side, which the model holds", model("bnd_side") === "bottom" && records.slice(placedBefore).filter((r) => r.type === "placed").length >= 1 && records.slice(placedBefore).filter((r) => r.type === "placed").every((r) => r.value === "bottom"), JSON.stringify(records.slice(placedBefore).filter((r) => r.type === "placed").map((r) => r.value)) + " " + how());
      // A render that drops the boundary takes its data-side with it, and the
      // popover, now placed by the window, goes back above its button.
      await press(byId("bndFree"));
      await wait();
      check("a render that drops the boundary removes data-side and places the popover by the window, above its button", model("bnd_free") === "true" && model("bnd_pop") === "true" && !bndPop.hasAttribute("data-side") && shown(bndPop) && near(box(bndPop).bottom, box(bndBtn).top - 4) && model("bnd_side") === "top", String(bndPop.getAttribute("data-side")) + " " + JSON.stringify([model("bnd_side"), box(bndPop).bottom, box(bndBtn).top]) + " " + how());
      await press(bndBtn);
      check("and closes", model("bnd_pop") === "false" && model("bnd_side") === "" && !shown(bndPop), how());
      // A popover asked to sit right of a button at the box's right edge turns left,
      // inside the box, though the window has room on the right.
      const bndRBtn = byId("bndRBtn");
      await press(bndRBtn);
      b = box(bndRBtn);
      mb = box(bndPop);
      check("a bounded popover asked for the right of a button at the box's right edge turns left inside the box, 4px away", model("bnd_pop") === "true" && shown(bndPop) && near(mb.right, b.left - 4) && mb.left >= bx.left - 1 && bndPop.getAttribute("data-side") === "left" && model("bnd_side") === "left", JSON.stringify([bx.left, b.left, mb.left, mb.right]) + " " + String(bndPop.getAttribute("data-side")) + " " + how());
      await press(bndRBtn);
      check("and closes", model("bnd_pop") === "false" && model("bnd_side") === "" && !shown(bndPop), how());
      // Centred above a button at the box's left edge, it slides right to the box's left edge.
      const bndLBtn = byId("bndLBtn");
      await press(bndLBtn);
      b = box(bndLBtn);
      mb = box(bndPop);
      check("a bounded popover centred above a button at the box's left edge slides right to the box's left edge, though the window has room", model("bnd_pop") === "true" && shown(bndPop) && near(mb.left, bx.left) && near(mb.bottom, b.top - 4) && bx.left > mb.width / 2 && bndPop.getAttribute("data-side") === "top" && model("bnd_side") === "top", JSON.stringify([bx.left, b.left, b.top, mb.left, mb.bottom]) + " " + String(bndPop.getAttribute("data-side")) + " " + how());
      await press(bndLBtn);
      check("and closes", model("bnd_pop") === "false" && model("bnd_side") === "" && !shown(bndPop), how());
      // Asked for the left of a button at the box's left edge, it turns right, inside the box.
      const bndWBtn = byId("bndWBtn");
      await press(bndWBtn);
      b = box(bndWBtn);
      mb = box(bndPop);
      check("a bounded popover asked for the left of a button at the box's left edge turns right inside the box, 4px away, though the window has room left", model("bnd_pop") === "true" && shown(bndPop) && near(mb.left, b.right + 4) && mb.left > b.right && bx.left > mb.width + 8 && bndPop.getAttribute("data-side") === "right" && model("bnd_side") === "right", JSON.stringify([bx.left, b.left, b.right, mb.left, mb.right]) + " " + String(bndPop.getAttribute("data-side")) + " " + how());
      await press(bndWBtn);
      check("and closes", model("bnd_pop") === "false" && model("bnd_side") === "" && !shown(bndPop), how());
      // A bounded hint asked for the top of a trigger at the box's top, where only the window has room, flips below, says its side, and carries data-side.
      const bndHBtn = byId("bndHBtn");
      const bndHTip = byId("bndHTip");
      await away();
      await move(bndHBtn);
      await until(() => up(bndHTip) && model("bnd_side") !== "", 3000);
      b = box(bndHBtn);
      t = box(bndHTip);
      check("a hint bounded by a box, asking for the top of a trigger at the box's top (the window has room above, the box has not), flips below it, writes data-side bottom and sends the side", up(bndHTip) && near(t.top, b.bottom + 4) && bndHTip.getAttribute("data-side") === "bottom" && model("bnd_hint") === "true" && model("bnd_side") === "bottom", JSON.stringify([b.top, b.bottom, t.top]) + " " + String(bndHTip.getAttribute("data-side")) + " " + how());
      await away();
      await until(() => !up(bndHTip) && model("bnd_hint") === "false", 3000);
      check("and goes when the pointer does", !up(bndHTip) && model("bnd_hint") === "false" && model("bnd_side") === "", how());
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
    check("a page with a hint listens for them", $mHintListening === true && $mHints.size === 10, String($mHints.size));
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
    check("a mouse's hover shows the hint after its delay, not at once", !early && after >= 0 && waited >= 250, "after " + waited + " ms; " + how());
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
    // The trigger's aria-describedby names an element the page holds while its
    // hint is closed too, once: the first paint's hidden span is gone with the
    // paint, the hint the membrane drew has the id.
    const said = btn.getAttribute("aria-describedby");
    const named = document.querySelectorAll('[id="' + said + '"]');
    check(
      "a trigger's aria-describedby resolves to its one hint, with its text, after the hint has opened and closed",
      named.length === 1 && named[0] === tip && !up(tip) && tip.textContent === "Open the menu",
      said + " x" + named.length,
    );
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

    // A dismissed trigger that leaves the page holds no dismissal: Escape on a
    // shown hint, then the list removes its trigger.
    await away();
    send.scrollIntoView({ block: "center" });
    await frame();
    await move(send);
    const sendUp = await until(() => up(sendTip), 3000);
    await key("Escape");
    check("Escape closes the hint and dismisses its trigger", sendUp >= 0 && !up(sendTip) && $mHintAway === send, how());
    const sendGone = patch([["remove", $mInfo(send).id, 0, 0, "", ""]]);
    check("the dismissed trigger removed from the page leaves no dismissal behind", sendGone === null && !send.isConnected && $mHintAway === null, sendGone + "; " + how());

    // Last, as it leaves the page's tree apart from the scene's: a list
    // that removes a shown hint's trigger hides the hint at once.
    await away();
    await move(btn);
    await until(() => up(tip), 3000);
    const removed = patch([["remove", $mInfo(btn).id, 0, 0, "", ""]]);
    check("a list that removes a shown hint's trigger hides the hint at once", removed === null && !btn.isConnected && !up(tip), removed + "; " + how());
  }
  // The tooltip runtime (`ui.hintFor`'s `delay`, the four `side`s, flipping
  // and clamping, `data-side`, and `open` with `ui.onOpenChange`), in real
  // Chrome with a trusted mouse and keyboard.
  if (scene === "tip") {
    const names = ["tdef", "tslow", "tquick", "tleft", "tright", "tabove", "tbelow", "tledge", "tredge", "tclamp", "tctl", "tfix", "tdo", "tlate"];
    const tipOf = (name) => byId(name + "Tip");
    const up = (el) => shown(el) && el.matches(":popover-open");
    const ups = () => names.filter((n) => up(tipOf(n))).join(" ");
    const how = () => "shown [" + ups() + "] model " + S.names[String(state)] + " focus " + nameOf(active());
    const box = (el) => el.getBoundingClientRect();
    const near = (a, b) => Math.abs(a - b) <= 1.5;
    const sleep = async (ms) => {
      await new Promise((resolve) => setTimeout(resolve, ms));
      settle();
    };
    const until = async (ok, ms) => {
      const start = performance.now();
      while (performance.now() - start < ms) {
        if (ok()) return performance.now() - start;
        await frame();
        settle();
      }
      return ok() ? performance.now() - start : -1;
    };
    const moveAt = async (x, y) => {
      await lscHost("move " + x.toFixed(1) + " " + y.toFixed(1));
      await wait();
    };
    // When the pointer's last `pointerover` came, to time the delay from.
    let overAt = 0;
    document.addEventListener("pointerover", () => (overAt = performance.now()), true);
    const move = async (el, keep) => {
      if (keep !== true) {
        el.scrollIntoView({ block: "center" });
        await frame();
      }
      const r = box(el);
      await moveAt(r.left + r.width / 2, r.top + r.height / 2);
    };
    const away = async () => {
      await moveAt(2, 2);
      await until(() => ups() === "", 1000);
      await sleep(400);
    };
    // Hovers the trigger and says how long its hint took, from the
    // pointer's arrival, or -1.
    const hover = async (name, ms, keep) => {
      await away();
      await move(byId(name), keep);
      const early = up(tipOf(name));
      const got = await until(() => up(tipOf(name)), ms);
      return { early, took: got < 0 ? -1 : performance.now() - overAt - 8 };
    };
    const side = (name) => tipOf(name).getAttribute("data-side");
    const asked = (id, checked) => records.filter((r) => r.type === "openchange" && r.id === id && r.checked === checked).length;

    if (variant === undefined) {
    // Open at first: `default_open` shows once, with no pointer.
    check("default_open shows its hint at first, with no pointer", up(tipOf("tdo")), how());
    check("a controlled hint that says closed is closed at first", !up(tipOf("tfix")) && !up(tipOf("tctl")), how());

    // Delay. The hint open at first goes first, so no hint shows when the
    // pointer arrives.
    await key("Escape");
    await until(() => ups() === "", 1000);
    let r = await hover("tdef", 3000);
    check("the default delay is 300 ms: not at once, and well before the old 500", !r.early && r.took >= 250 && r.took < 450, JSON.stringify(r));
    r = await hover("tslow", 4000);
    check("a delay of 1200 ms holds the hint back that long", !r.early && r.took >= 1100, JSON.stringify(r));
    r = await hover("tquick", 1000);
    check("a delay of 0 shows it at the next frame", r.took >= 0 && r.took < 150, JSON.stringify(r));

    // Focus opens at once, whatever the delay.
    await away();
    document.getElementById("outside").focus();
    await key("Tab");
    await key("Tab");
    check("Tab to a trigger shows its hint at once, though its delay is 1200 ms", active() === byId("tslow") && up(tipOf("tslow")), how());
    active().blur();
    await away();

    // The four sides, and the side each used.
    {
      await hover("tleft", 3000);
      let b = box(byId("tleft"));
      let t = box(tipOf("tleft"));
      check("side left: the hint sits 6px left of its trigger, centred on it, data-side left", side("tleft") === "left" && near(t.right, b.left - 6) && near((t.top + t.bottom) / 2, (b.top + b.bottom) / 2), JSON.stringify([b.left, b.top, b.bottom, t.right, t.top, t.bottom, side("tleft")]));
      await hover("tright", 3000);
      b = box(byId("tright"));
      t = box(tipOf("tright"));
      check("side right: the hint sits 6px right of its trigger, centred on it, data-side right", side("tright") === "right" && near(t.left, b.right + 6) && near((t.top + t.bottom) / 2, (b.top + b.bottom) / 2), JSON.stringify([b.right, b.top, b.bottom, t.left, t.top, t.bottom, side("tright")]));
      await hover("tabove", 3000);
      b = box(byId("tabove"));
      t = box(tipOf("tabove"));
      check("side top: above its trigger, data-side top", side("tabove") === "top" && near(t.bottom, b.top - 6), JSON.stringify([b.top, t.bottom, side("tabove")]));
      await hover("tbelow", 3000);
      b = box(byId("tbelow"));
      t = box(tipOf("tbelow"));
      check("side bottom: below its trigger, data-side bottom", side("tbelow") === "bottom" && near(t.top, b.bottom + 6), JSON.stringify([b.bottom, t.top, side("tbelow")]));
    }

    // Flip at each horizontal edge.
    {
      await hover("tledge", 3000);
      let b = box(byId("tledge"));
      let t = box(tipOf("tledge"));
      check("at the window's left edge a left hint flips right, 6px away, data-side right", side("tledge") === "right" && near(t.left, b.right + 6) && t.left > b.right, JSON.stringify([b.left, b.right, t.left, side("tledge")]));
      await hover("tredge", 3000);
      b = box(byId("tredge"));
      t = box(tipOf("tredge"));
      check("at the window's right edge a right hint flips left, 6px away, data-side left", side("tredge") === "left" && near(t.right, b.left - 6) && t.right < b.left, JSON.stringify([b.left, b.right, t.right, side("tredge")]));
    }

    // Clamp: a tall hint beside a trigger at the window's top slides down
    // to stay in the window, and keeps its side.
    {
      window.scrollBy(0, box(byId("tclamp")).top);
      await wait();
      await hover("tclamp", 3000, true);
      const b = box(byId("tclamp"));
      const t = box(tipOf("tclamp"));
      check("a tall hint beside a trigger at the window's top is clamped into the window, and keeps its side", side("tclamp") === "left" && t.top >= -0.5 && t.top <= 1.5 && t.height > b.height + 50 && near(t.right, b.left - 6), JSON.stringify([b.top, b.bottom, t.top, t.bottom, t.right, b.left, side("tclamp")]));
      window.scrollTo(0, 0);
      await wait();
    }

    // The model sets a field by playing the list from its state to the next.
    let modelSets = null;
    // Controlled open. The hint asks, and shows only once the model says so.
    {
      const id = $mInfo(tipOf("tctl")).id;
      const before = records.length;
      const res = await hover("tctl", 3000);
      check("a controlled hint asks to open, and the model's open shows it", res.took >= 250 && asked(id, true) >= 1 && model("tip_open") === "true" && up(tipOf("tctl")), JSON.stringify(res) + " " + how());
      await away();
      await until(() => !up(tipOf("tctl")) && model("tip_open") === "false", 2000);
      check("pointer away asks to close, and the model's open hides it", asked(id, false) >= 1 && model("tip_open") === "false" && !up(tipOf("tctl")), how());
      check("the asks came as on_open_change records, one each way at least", records.slice(before).filter((x) => x.type === "openchange" && x.id === id).length >= 2, JSON.stringify(records.slice(before).map((x) => x.type + x.checked)));
    }

    // A controlled hint whose model ignores the ask stays as it was.
    {
      const id = $mInfo(tipOf("tfix")).id;
      await away();
      await move(byId("tfix"));
      await sleep(900);
      check("a controlled hint never shows itself: the ask goes out and it stays closed", asked(id, true) >= 1 && !up(tipOf("tfix")), how());
      document.getElementById("outside").focus();
      await key("Tab");
      await sleep(200);
    }

    // The model sets a field by playing the list from its state to the next.
    modelSets = (from, to) => {
      const want = S.names[String(state)].replace(from, to);
      const next = Object.keys(S.names).find((k) => S.names[k] === want);
      const list = next === undefined ? undefined : patchOf(state, Number(next));
      if (list === undefined) return "no list from " + S.names[String(state)] + " to " + want;
      const out = patch(list);
      state = Number(next);
      return out;
    };

    // A hint the model ignored an ask for, and later opens by itself, is the
    // model's: no close ask comes with no pointer or focus on it. The ask is
    // taken with no list after it, as the app takes a record it ignores, and
    // a later record is taken before the model opens the hint.
    {
      const id = $mInfo(tipOf("tfix")).id;
      active().blur();
      await away();
      const mark = records.length;
      const rawTo = async (name) => {
        byId(name).scrollIntoView({ block: "center" });
        await frame();
        const r = box(byId(name));
        await lscHost("move " + (r.left + r.width / 2).toFixed(1) + " " + (r.top + r.height / 2).toFixed(1));
        await new Promise((resolve) => setTimeout(resolve, 500));
      };
      await rawTo("tfix");
      await rawTo("tctl");
      await lscHost("move 2 2");
      await new Promise((resolve) => setTimeout(resolve, 300));
      const queued = records.length;
      let taken = 0;
      for (let r = lscDomTake(); r !== null; r = lscDomTake()) {
        taken++;
        records.push(r);
        lscTaken.push(JSON.stringify(r));
      }
      const out = modelSets("tip_fix=false", "tip_fix=true");
      await wait();
      await sleep(500);
      const closes = records.slice(mark).filter((x) => x.type === "openchange" && x.id === id && x.checked === false).length;
      check("a hint the model opens by itself after it ignored an ask is left to the model", taken >= 2 && out === null && up(tipOf("tfix")) && closes === 0, "taken " + taken + " " + out + " " + how() + " closes " + closes);
      const back = modelSets("tip_fix=true", "tip_fix=false");
      await wait();
      check("and the model's clearing open hides it", back === null && !up(tipOf("tfix")), back + " " + how());
    }

    // The model's own open shows and hides it, with no user.
    {
      active().blur();
      await away();
      const mark = records.length;
      const out = modelSets("tip_open=false", "tip_open=true");
      await wait();
      check("the model sets open: the hint shows with no pointer", out === null && up(tipOf("tctl")), out + " " + how() + " records " + JSON.stringify(records.slice(mark).map((x) => x.type + " " + x.id + " " + x.checked)) + " top " + box(byId("tctl")).top);
      a11yCheck("a controlled hint the model holds open");
      const back = modelSets("tip_open=true", "tip_open=false");
      await wait();
      check("the model clears open: the hint hides", back === null && !up(tipOf("tctl")), back + " " + how());
    }

    // One hint shows at a time: the one the model holds open is not taken
    // over. Another trigger's hint asks it closed, once, and shows when the
    // model has closed it.
    {
      const id = $mInfo(tipOf("tctl")).id;
      active().blur();
      await away();
      const out = modelSets("tip_open=false", "tip_open=true");
      await wait();
      const mark = records.length;
      const closes = () => records.slice(mark).filter((x) => x.type === "openchange" && x.id === id && x.checked === false).length;
      await move(byId("tdef"));
      check("the model holds a hint open before another trigger is tried", out === null, String(out));
      const shown = await until(() => up(tipOf("tdef")), 2000);
      check("another trigger's hint (at once, as a hint was shown) asks the held one closed once, and shows when the model has closed it", shown >= 0 && !up(tipOf("tctl")) && closes() === 1 && model("tip_open") === "false", closes() + " " + how());
      await away();
    }

    // Escape while the model still holds a hint open and the pointer is on another trigger whose
    // hint waits for it: the waiting hint does not open when the model closes the held one.
    {
      await away();
      const tgt = byId("tdef");
      tgt.scrollIntoView({ block: "center" });
      await frame();
      const out = modelSets("tip_open=false", "tip_open=true");
      await wait();
      const r = box(tgt);
      await lscHost("move " + (r.left + r.width / 2).toFixed(1) + " " + (r.top + r.height / 2).toFixed(1));
      await lscHost("key Escape");
      await wait();
      await sleep(500);
      check("[escape] a hint waiting for the held one to close does not open after Escape, 450 ms", out === null && !up(tipOf("tdef")) && !up(tipOf("tctl")), out + " " + how());
      // The dismissed held hint's trigger never had the pointer: no leave would clear a hold on it.
      check("[escape] Escape on a model-held hint whose trigger has neither pointer nor focus holds that trigger no further", $mHintAway === null, how());
      $mHintStill = null;
      await away();
    }

    // A controlled hint whose ask comes back late: the pointer has left by
    // then, and nobody sends a close, so the hint asks for one itself.
    {
      const id = $mInfo(tipOf("tctl")).id;
      await away();
      const mark = records.length;
      const rect = box(byId("tctl"));
      byId("tctl").scrollIntoView({ block: "center" });
      await frame();
      const r2 = box(byId("tctl"));
      // The model hears nothing until `settle` runs: raw moves, raw waits.
      await lscHost("move " + (r2.left + r2.width / 2).toFixed(1) + " " + (r2.top + r2.height / 2).toFixed(1));
      await new Promise((resolve) => setTimeout(resolve, 700));
      await lscHost("move 2 2");
      await new Promise((resolve) => setTimeout(resolve, 100));
      settle();
      const closed = await until(() => !up(tipOf("tctl")) && model("tip_open") === "false", 3000);
      const mine = records.slice(mark).filter((x) => x.type === "openchange" && x.id === id).map((x) => x.checked);
      check("a controlled hint the model opens after the pointer left asks to close, and goes", closed >= 0 && mine[0] === true && mine.includes(false), JSON.stringify(mine) + " " + how() + " " + rect.top);
    }

    // `default_open` shows once: after the lists above it stays shut.
    check("default_open shows only once: it is shut after later lists", !up(tipOf("tdo")), how());

    // A hint that binds after its trigger holds keyboard focus shows at once.
    {
      await away();
      document.getElementById("outside").focus();
      await key("Tab");
      let guard = 0;
      while (active() !== byId("tlate") && guard < 40) {
        await key("Tab");
        guard++;
      }
      check("keyboard focus is on the late trigger, whose hint is no hint yet", active() === byId("tlate") && !up(tipOf("tlate")), how());
      await key("x");
      await until(() => up(tipOf("tlate")), 1000);
      const li = $mInfo(tipOf("tlate"));
      const why = JSON.stringify({ hint: li.hint, fresh: li.hintFresh, anchor: li.anchor, away: $mHintAway === byId("tlate"), cur: $mHint === null ? null : $mHint.anchor, focused: $mHintFocused(byId("tlate")), blocked: $mHintBlocked(li, byId("tlate")) });
      check("a hint that binds after its trigger holds keyboard focus shows at once", up(tipOf("tlate")) && model("tip_late") === "true", why);
      // Its `default_open` is spent: once it hides, no later list shows it.
      active().blur();
      await away();
      await until(() => !up(tipOf("tlate")), 1000);
      const o1 = modelSets("tip_open=false", "tip_open=true");
      await wait();
      const o2 = modelSets("tip_open=true", "tip_open=false");
      await wait();
      await sleep(300);
      check("a default_open hint that showed for focus as it bound does not show again later", o1 === null && o2 === null && !up(tipOf("tlate")), o1 + " " + o2 + " " + how());
    }
    }

    // Escape closes a hint and keeps it closed while the pointer stays on its
    // trigger: the pointerover and pointerout the browser (or a page) fires
    // as the closing hint leaves the top layer clear no dismissal, only a
    // real pointerleave from the trigger or focus leaving it does.
    if (variant === "escape" || variant === "escape2") {
      await key("Escape");
      await until(() => ups() === "", 1000);
      const t = byId("tdef");
      const out = document.getElementById("outside");
      const fire = (type, el, rel) =>
        el.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: rel }));
      if (variant === "escape") {
      active().blur();
      let r = await hover("tdef", 3000);
      check("[escape] the pointer on a default-delay trigger opens its hint", r.took >= 0, JSON.stringify(r) + " " + how());
      await key("Escape");
      check("[escape] Escape closes the hint", !up(tipOf("tdef")) && $mHintAway === t, how());
      await sleep(450);
      check("[escape] it stays closed 450 ms with the pointer still on the trigger", !up(tipOf("tdef")), how());
      // Synthetic, bubbled events from within the trigger, from another element, and onto a second trigger.
      fire("pointerout", t, out);
      fire("pointerover", out, t);
      fire("pointerout", out, t);
      fire("pointerover", t, out);
      fire("pointerover", t.firstChild !== null && t.firstChild.nodeType === 1 ? t.firstChild : t, out);
      fire("pointerover", t, undefined);
      await sleep(100);
      check("[escape] a bubbled pointerover or pointerout in, out and within the trigger leaves it dismissed", !up(tipOf("tdef")) && $mHintAway === t, how());
      // A second trigger's synthetic hover (its own hint shows after its delay, as any
      // trigger's does) does not bring the dismissed one back.
      fire("pointerout", t, byId("tleft"));
      fire("pointerover", byId("tleft"), t);
      await sleep(450);
      check("[escape] a second trigger's synthetic hover does not bring the first back", !up(tipOf("tdef")) && $mHintAway === t, how());
      fire("pointerout", byId("tleft"), out);
      await until(() => ups() === "", 1000);

      // the native sequence, with trusted input only: hover a trigger until its hint shows,
      // move straight onto a second trigger (its hint shows at once), Escape, and the pointer
      // stays. The events after Escape are traced.
      {
        const t1 = byId("tdef");
        let t2 = null;
        let t2name = "";
        const trace = [];
        let since = performance.now();
        const idOf = (n) => (n === null || n === undefined ? "null" : n.id !== "" && n.id !== undefined ? n.id : n.nodeName);
        const note = (e) => trace.push(e.type + " " + idOf(e.target) + "<-" + idOf(e.relatedTarget) + (e.isTrusted ? " T" : " S") + " +" + Math.round(performance.now() - since));
        const kinds = ["pointerover", "pointerout", "pointerenter", "pointerleave"];
        for (const type of kinds) document.addEventListener(type, note, true);
        await away();
        t1.scrollIntoView({ block: "center" });
        await frame();
        await move(t1, true);
        const first = await until(() => up(tipOf("tdef")), 3000);
        // A second trigger that is on the page with the first and that no shown hint covers.
        const geo = [];
        for (const n of ["tslow", "tright", "tabove", "tbelow", "tleft"]) {
          const c = box(byId(n));
          const hit = document.elementFromPoint(c.left + c.width / 2, c.top + c.height / 2);
          geo.push(n + ":" + Math.round(c.left) + "," + Math.round(c.top) + " hit " + idOf(hit));
          if (t2 === null && c.top >= 0 && c.bottom <= window.innerHeight && c.left >= 0 && c.right <= window.innerWidth && hit === byId(n)) {
            t2 = byId(n);
            t2name = n;
          }
        }
        if (t2 === null) {
          check("[escape] a second trigger lies in view beside the first", false, geo.join(" "));
        } else {
          const t1box = box(t1);
          geo.push("t1:" + Math.round(t1box.left) + "," + Math.round(t1box.top) + " t2 " + t2name);
          await move(t2, true);
          const second = await until(() => up(tipOf(t2name)), 1500);
          check("[escape] a real move from one trigger straight onto another shows the second's hint at once", first >= 0 && second >= 0 && second < 250, first + " " + second + " " + geo.join(" ") + " " + how());
          trace.length = 0;
          since = performance.now();
          await key("Escape");
          check("[escape] Escape closes the second trigger's hint", !up(tipOf(t2name)) && $mHintAway === t2, how());
          await sleep(450);
          check("[escape] with the pointer still on it, the second trigger's hint stays closed 450 ms", !up(tipOf(t2name)) && $mHintAway === t2, how() + " trace " + trace.join("; "));
          // The pointer really leaves the dismissed trigger and comes back: it shows again.
          await moveAt(2, 2);
          check("[escape] the dismissal is gone once the pointer has really left", $mHintAway === null, how());
          await sleep(400);
          await move(t2, true);
          const again = await until(() => up(tipOf(t2name)), 3000);
          check("[escape] after the pointer really leaves the dismissed trigger and comes back, its hint shows again", again >= 0, again + " " + how());
          await away();
        }
        for (const type of kinds) document.removeEventListener(type, note, true);
      }
      }

      // the second sequence: hover trigger 1 until its hint shows, Escape (it stays
      // closed), a real move onto trigger 2, Escape again at any point of 2's delay or just after
      // its hint shows, and the pointer stays: the browser's pointerout and pointerover (no
      // pointermove) must not open 2's hint. `gap` is the time from the first Escape to the move,
      // `wait2` the time from the move to the second Escape: a hint pending in its delay, one just
      // shown, one shown at once within the skip delay.
      if (variant === "escape2") {
        const t1 = byId("tdef");
        let t2 = null;
        let t2name = "";
        const idOf = (n) => (n === null || n === undefined ? "null" : n.id !== "" && n.id !== undefined ? n.id : n.nodeName);
        await away();
        t1.scrollIntoView({ block: "center" });
        await frame();
        for (const n of ["tslow", "tright", "tabove", "tbelow", "tleft"]) {
          const c = box(byId(n));
          const hit = document.elementFromPoint(c.left + c.width / 2, c.top + c.height / 2);
          if (t2 === null && c.top >= 0 && c.bottom <= window.innerHeight && c.left >= 0 && c.right <= window.innerWidth && hit === byId(n)) {
            t2 = byId(n);
            t2name = n;
          }
        }
        if (t2 === null) {
          check("[escape2] a second trigger lies in view beside the first", false, "");
        } else {
          for (const [gap, wait2] of [[0, 0], [0, 60], [0, 200], [450, 0], [450, 100], [450, 250], [450, 400], [450, 700], [100, 30]]) {
            await away();
            await move(t1, true);
            const o1 = await until(() => up(tipOf("tdef")), 3000);
            await key("Escape");
            await sleep(gap);
            await move(t2, true);
            await sleep(wait2);
            const state2 = up(tipOf(t2name)) ? "shown" : $mHintNext !== null ? "pending" : "idle";
            await key("Escape");
            const closed2 = !up(tipOf(t2name)) && !up(tipOf("tdef"));
            // The browser's hit-test pointerout and pointerover under the still pointer.
            fire("pointerout", out, t2);
            fire("pointerover", t2, out);
            await sleep(1500);
            check("[escape2] gap " + gap + " wait " + wait2 + " (" + state2 + "): after the second Escape the second trigger's hint stays closed past its delay (1500 ms)", o1 >= 0 && closed2 && ups() === "", o1 + " " + closed2 + " " + how());
            if (gap === 450 && wait2 === 100) {
              // The hold is released by the pointer really leaving the trigger and coming back.
              await moveAt(2, 2);
              await sleep(400);
              await move(t2, true);
              const back2 = await until(() => up(tipOf(t2name)), 3000);
              check("[escape2] after a held pending hint, the pointer really leaves and returns: its hint shows again", back2 >= 0, back2 + " " + how());
            }
          }
          // A hint the user did not dismiss closes under a still pointer (a re-render, the view
          // shutting it), and Escape comes while nothing shows, within the skip delay or after it: the
          // Escape holds the trigger under the pointer, and the browser's hit-test pointerout and
          // pointerover (no pointermove) open nothing. `before` is the time from the close to Escape.
          for (const before of [0, 100, 250, 600]) {
            await away();
            await move(t2, true);
            const o2 = await until(() => up(tipOf(t2name)), 3000);
            $mHintHideNow();
            await sleep(before);
            const shownBefore = up(tipOf(t2name));
            await key("Escape");
            fire("pointerout", out, t2);
            fire("pointerover", t2, out);
            await sleep(1500);
            check("[escape2] hint closed by the view, " + before + " ms before Escape: Escape holds its trigger, the hint stays closed past its delay (1500 ms)", o2 >= 0 && !shownBefore && ups() === "", o2 + " " + shownBefore + " " + how());
            if (before === 0) {
              await moveAt(2, 2);
              await sleep(400);
              await move(t2, true);
              const back3 = await until(() => up(tipOf(t2name)), 3000);
              check("[escape2] after Escape held a just-closed hint, the pointer really leaves and returns: its hint shows again", back3 >= 0, back3 + " " + how());
            }
          }
          // Escapes that must not hold: with a modifier, composing, keyCode 229, or already prevented.
          {
            const cases = {
              shift: { shiftKey: true },
              ctrl: { ctrlKey: true },
              composing: { isComposing: true },
              keyCode229: { keyCode: 229 },
              prevented: {},
            };
            for (const name of Object.keys(cases)) {
              await away();
              await move(t2, true);
              const o3 = await until(() => up(tipOf(t2name)), 3000);
              $mHintHideNow();
              $mHintAway = null;
              $mHintStill = null;
              const pre = (e) => e.preventDefault();
              if (name === "prevented") window.addEventListener("keydown", pre, true);
              document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true, composed: true, ...cases[name] }));
              window.removeEventListener("keydown", pre, true);
              check("[escape2] an Escape with " + name + " holds nothing where none shows", o3 >= 0 && $mHintAway === null && $mHintStill === null, o3 + " " + how());
              $mHintAway = null;
              $mHintStill = null;
            }
          }
          // A trigger the pointer is not on (a synthetic pointerover, or a missed pointerout) is not held.
          {
            await away();
            t2.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, composed: true, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: document.body }));
            $mHintHideNow();
            $mHintAway = null;
            $mHintStill = null;
            document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true, composed: true }));
            check("[escape2] an Escape with the pointer off the last trigger holds nothing", $mHintAway === null && $mHintStill === null, how());
            await move(t2, true);
            await sleep(50);
            await away();
            await sleep(50);
            check("[escape2] a real leave clears the last trigger", $mHintLast === null, how());
          }
        }
        await away();
      }

      if (variant === "escape") {
      // a native trace (Chrome 153, trusted, no pointer movement): after Escape a trusted
      // pointerout (from an element with no id, onto the trigger) and a pointerover on the
      // trigger reopened the hint through the skip-delay path. However the dismissal was cleared
      // (a re-render, a leave within the page), nothing opens while the pointer has not moved;
      // only a leave out of the page clears the hold.
      {
        const variants = {
          "the dismissal cleared and the trigger's pointerover re-fired": () => {
            $mHintAway = null;
            fire("pointerout", out, t);
            fire("pointerover", t, out);
          },
          "the trigger taken out of the page, a list run, put back, its pointerover re-fired": () => {
            const parent = t.parentNode;
            const next = t.nextSibling;
            parent.removeChild(t);
            $mHintSync();
            parent.insertBefore(t, next);
            fire("pointerout", out, t);
            fire("pointerover", t, out);
          },
          "a pointerleave of the trigger onto a covering element, then its pointerover": () => {
            t.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: out }));
            fire("pointerover", t, out);
          },
          "a pointerleave of a child, pointerout and pointerover from a child of no id": () => {
            const kid = document.createElement("span");
            t.appendChild(kid);
            fire("pointerout", kid, t);
            kid.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: t }));
            fire("pointerover", t, kid);
            t.removeChild(kid);
          },
        };
        for (const name of Object.keys(variants)) {
          await away();
          t.scrollIntoView({ block: "center" });
          await frame();
          await sleep(400);
          const o = await hover("tdef", 3000);
          await key("Escape");
          const closed = !up(tipOf("tdef"));
          variants[name]();
          await sleep(500);
          check("[escape] still pointer, " + name + ": the hint stays closed 450 ms", o.took >= 0 && closed && !up(tipOf("tdef")), JSON.stringify(o) + " " + how());
        }
        // The press and Enter paths hold the same way: the first variant after each.
        {
          const redo = () => {
            $mHintAway = null;
            fire("pointerout", out, t);
            t.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: out }));
            fire("pointerover", t, out);
          };
          await away();
          t.scrollIntoView({ block: "center" });
          await frame();
          await sleep(400);
          const o = await hover("tdef", 3000);
          await press(t);
          const closed = !up(tipOf("tdef"));
          redo();
          await sleep(500);
          check("[escape] still pointer, after a press on the trigger, its dismissal cleared and pointerover re-fired: the hint stays closed 450 ms", o.took >= 0 && closed && !up(tipOf("tdef")), JSON.stringify(o) + " " + how());
          await away();
          out.focus();
          await key("Tab");
          let n = 0;
          while (active() !== t && n < 40) {
            await key("Tab");
            n++;
          }
          const shown = active() === t && up(tipOf("tdef"));
          await key("Enter");
          const shut = !up(tipOf("tdef"));
          redo();
          await sleep(500);
          check("[escape] still pointer, after Enter on the focused trigger, its dismissal cleared and pointerover re-fired: the hint stays closed 450 ms", shown && shut && !up(tipOf("tdef")), shown + " " + shut + " " + how());
          active().blur();
        }
        // A real move away and back reopens.
        await moveAt(2, 2);
        await sleep(400);
        await move(t, true);
        const back = await until(() => up(tipOf("tdef")), 3000);
        check("[escape] after a real pointer move away and back the hint shows again", back >= 0, back + " " + how());
        await away();
        // The pointer leaves the dismissed trigger with no pointermove reaching the page (it left
        // the window): the trigger's pointerleave clears the dismissal, so its next pointerover,
        // which comes before any pointermove, opens the hint.
        const dismissals = {
          Escape: async () => {
            await key("Escape");
          },
          press: async () => {
            await press(t);
          },
        };
        for (const name of Object.keys(dismissals)) {
          await away();
          t.scrollIntoView({ block: "center" });
          await frame();
          await sleep(400);
          const o = await hover("tdef", 3000);
          await dismissals[name]();
          const closed = !up(tipOf("tdef"));
          fire("pointerout", t, out);
          t.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: null }));
          await sleep(100);
          fire("pointerover", t, out);
          const again = await until(() => up(tipOf("tdef")), 3000);
          check("[escape] after " + name + ", the pointer leaves the trigger without a pointermove and re-enters: the hint shows again", o.took >= 0 && closed && again >= 0, JSON.stringify(o) + " " + again + " " + how());
        }
        await away();
      }

      // Keyboard focus: Escape keeps the hint closed until focus leaves and returns.
      const tabTo = async (el) => {
        out.focus();
        await key("Tab");
        let n = 0;
        while (active() !== el && n < 40) {
          await key("Tab");
          n++;
        }
      };
      await tabTo(t);
      check("[escape] Tab to the trigger shows its hint", active() === t && up(tipOf("tdef")), how());
      await key("Escape");
      check("[escape] Escape closes it, focus stays", active() === t && !up(tipOf("tdef")) && $mHintAway === t, how());
      fire("pointerover", t, out);
      await sleep(450);
      check("[escape] it stays closed 450 ms, focus still there", active() === t && !up(tipOf("tdef")), how());
      await tabTo(t);
      check("[escape] focus away and back shows it again", active() === t && up(tipOf("tdef")), how());
      active().blur();

      // A dismissed hint, a layer that comes and goes over the still pointer (the trigger's
      // pointerleave onto it, clearing the Escape hold's `$mHintAway`, then its pointerover turned
      // away), and then a real move of one pixel within the trigger: the move did not come with
      // that pointerover, so the hint stays closed, as on main.
      {
        const out2 = document.getElementById("outside");
        await away();
        t.scrollIntoView({ block: "center" });
        await frame();
        await sleep(400);
        const o = await hover("tdef", 3000);
        await key("Escape");
        const closed = !up(tipOf("tdef"));
        t.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: out2 }));
        // The layer's pointerover carries the still pointer's real position (the trigger's centre,
        // where hover() left it), as the browser's does, so only the position match turns the
        // move below away: a move of one pixel must not answer it.
        const c = box(t);
        t.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, composed: true, pointerType: "mouse", pointerId: 1, isPrimary: true, relatedTarget: out2, clientX: c.left + c.width / 2, clientY: c.top + c.height / 2 }));
        await moveAt(c.left + c.width / 2 + 1, c.top + c.height / 2);
        await sleep(500);
        check("[escape] after Escape, a layer over the still pointer and a real move of one pixel within the trigger: the hint stays closed 450 ms", o.took >= 0 && closed && !up(tipOf("tdef")), JSON.stringify(o) + " " + how());
        await away();
      }

      // A real app's tooltip and chat-stamp native checks: Escape on the focused trigger while the
      // pointer is elsewhere, Tab off it, then one trusted move straight onto the trigger. The
      // pointer was never on the trigger at the dismissal, so its first entry shows the hint.
      await away();
      t.scrollIntoView({ block: "center" });
      await frame();
      await tabTo(t);
      const kOpen = active() === t && up(tipOf("tdef"));
      await key("Escape");
      const kShut = !up(tipOf("tdef"));
      await key("Tab");
      await sleep(250);
      const kLeft = active() !== t && !up(tipOf("tdef"));
      await move(t, true);
      const kBack = await until(() => up(tipOf("tdef")), 3000);
      check("[escape] keyboard Escape with the pointer away, Tab off, one move onto the trigger: the hint shows", kOpen && kShut && kLeft && kBack >= 0, kOpen + " " + kShut + " " + kLeft + " " + kBack + " " + how());
      active().blur();
      await away();
      }
    }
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
      // The finger's moves are 20 ms apart, as a quick drag's are, whatever
      // the host's round trips between them: the release aims by that speed
      // (the last 100 ms of moves), and moves 100 ms apart or more have none,
      // which sets the panel back on the snap it was heading to and sends it.
      const t0 = Number(await lscHost("touchhold " + f1(gx) + " " + f1(gy)));
      await lscHost("touchto " + f1(gx) + " " + f1(gy - 30) + " " + (t0 + 0.02));
      await lscHost("touchto " + f1(gx) + " " + f1(gy - 60) + " " + (t0 + 0.04));
      await until(() => panel.style.getPropertyValue("--lsc-drag") === "140px", 500);
      check("re-grab: a drag that takes the panel mid-settle starts from the snap it was heading to", panel.style.getPropertyValue("--lsc-drag") === "140px" && moving < closedTop - 2 && mine().length === 0, "drag " + panel.style.getPropertyValue("--lsc-drag") + " moving at " + moving + " finger " + gy + " panel " + box(panel).top + " seen " + seen.join(" ") + "; " + how());
      for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"]) document.removeEventListener(t, watch, true);
      await lscHost("touchup " + (t0 + 0.05));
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
  // An element's own animation end (`ui.onAnimationEnd`): the card leaves in
  // the way its state says, and the app is sent exactly one end for it.
  // Not driven here: the harness's edge lists make and remove no node, so
  // an unmount mid-animation is not a scene; its guard is `info.dead` in
  // `$mAnimDone`, and reduced motion needs a media emulation this host has no
  // command for.
  if (scene === "anim") {
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const tap = async (id) => {
      await press(byId(id));
    };
    const how = () => "model " + S.names[String(state)];
    const reset = async () => {
      await tap("aReset");
      await wait();
    };
    check("it starts idle, with no end sent", model("an") === "idle" && model("ends") === "0", how());
    a11yCheck("a card with an animation end");
    await tap("aRun");
    await until(300);
    check("a running leave sends no end while it runs: not for another animation's end (sl-fade), nor a child's own sl-pop-away", model("an") === "run" && model("ends") === "0", how());
    await until(800);
    check("it sends one end when its own animation finishes", model("ends") === "1", how());
    await until(400);
    check("and no second one after", model("ends") === "1", how());
    await reset();
    await tap("aNone");
    await until(300);
    check("animation: none sends one end, on the next frame", model("an") === "none" && model("ends") === "1", how());
    await reset();
    await tap("aNokf");
    await until(300);
    check("a name with no @keyframes sends one end, on the next frame", model("an") === "nokf" && model("ends") === "1", how());
    await reset();
    await tap("aHid");
    await until(300);
    check("display: none sends one end, on the next frame", model("an") === "hid" && model("ends") === "1", how());
    await reset();
    await tap("aTrans");
    await until(300);
    check("a running transition (no CSSAnimation) and a name with no animation send one end, on the next frame", model("an") === "trans" && model("ends") === "1", how());
    await reset();
    await tap("aRun");
    await until(100);
    await tap("aStop");
    await until(900);
    check("taking the listener off mid-animation (a reopen) sends nothing", model("an") === "idle" && model("ends") === "0", how());
    await reset();
    await lscHost("motion reduce");
    await tap("aRun");
    await until(300);
    check("prefers-reduced-motion: reduce sends one end on the next frame, though the animation still runs", model("an") === "run" && model("ends") === "1", how());
    await until(900);
    check("and its own animation's end after that sends no second", model("ends") === "1", how());
    await lscHost("motion no-preference");
    await reset();
    // Last, as it leaves the scene's tree apart from the view's: a list
    // that removes the card mid-animation (by hand, as `ui.check` refuses
    // none of it) sends nothing, however long the animation runs.
    await tap("aRun");
    await until(100);
    const gone = patch([["remove", $mInfo(byId("card")).id, 0, 0, "", ""]]);
    await until(1000);
    check("an element removed mid-animation sends no end", gone === null && model("ends") === "0", gone + "; " + how());
  }
  // A layer's exit (`ui.exitMotion`, `ui.onExited`; jsgen-runtime-exit.js):
  // each layer closes at once (the model, the stack, focus, one toggle
  // false), then stays drawn, inert and `data-state="closed"` while its exit
  // plays, and hides as that ends, at its cap, or at once.
  if (scene === "exit") {
    // Match lsc/page's `$domWake = $pageWake` -> `$enqueue`
    // (jsgen-runtime-dom.js:1059, jsgen-runtime-tasks.js:346-358): drain
    // `$mQueue` in a posted `MessageChannel` task as soon as a record is
    // enqueued, rather than waiting for the CDP `lscReply` round-trip plus
    // `wait()`'s rAF. Together with `$xLater` waiting for `$mHead >= at` in
    // `jsgen-runtime-exit.js`, this ensures the driver exercises the same
    // wake path as real `lsc/page` apps.
    const wakeCh = new MessageChannel();
    let wakeQueued = false;
    wakeCh.port1.onmessage = () => {
      wakeQueued = false;
      settle();
    };
    $domWake = () => {
      if (wakeQueued) return;
      wakeQueued = true;
      wakeCh.port2.postMessage(0);
    };
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " stack " + tables();
    const drawn = (el) => getComputedStyle(el).display !== "none";
    const exiting = (el) => drawn(el) && el.hasAttribute("inert") && el.getAttribute("data-state") === "closed";
    const settled = (el) => !drawn(el) && !el.hasAttribute("inert") && el.getAttribute("data-state") === "closed";
    const untilSettled = async (el, ms = 1500) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
        if (settled(el)) {
          await frame();
          settle();
          return;
        }
      }
    };
    const look = (el) => " display " + getComputedStyle(el).display + " inert " + el.hasAttribute("inert") + " state " + el.getAttribute("data-state") + " open " + el.matches(":popover-open, [open]");
    const falses = (el) => records.filter((r) => r.type === "toggle" && r.id === $mInfo(el).id && r.checked === false).length;
    const exits = () => Number(model("xe"));
    // Without the Popover API ("-fallback") a popover is drawn in place and
    // hidden by `hidden`: only the menu's checks play there.
    const fallback = variant === "fallback";
    const up = (el) => (fallback ? !el.hidden && drawn(el) : el.matches(":popover-open"));
    const menu = byId("xmenu");
    const mBtn = byId("xmBtn");

    // The Menu: Escape.
    await press(mBtn);
    check("a press opens the menu: data-state open, not inert, focus in it", up(menu) && menu.getAttribute("data-state") === "open" && !menu.hasAttribute("inert") && inside(menu, active()), how() + look(menu));
    a11yCheck("a menu with an exit, open");
    let f0 = falses(menu);
    await key("Escape");
    check("Escape closes the menu at once: the model, the stack, focus back on its button, one toggle false", model("xm") === "false" && $mStack.n === 0 && active() === mBtn && falses(menu) === f0 + 1, how());
    check("and it plays its exit: drawn, still in the top layer (or not hidden), inert, data-state closed", exiting(menu) && up(menu), how() + look(menu));
    await untilSettled(menu);
    check("it hides as its animation ends", settled(menu) && !up(menu), how() + look(menu));
    check("ui.onExited came once, and no second toggle false", exits() === 1 && falses(menu) === f0 + 1, how());
    check("focus stayed on its button through the hide", active() === mBtn, how());

    // Reopened mid-exit.
    await press(mBtn);
    await key("Escape");
    check("a second close plays its exit", exiting(menu) && model("xm") === "false", how() + look(menu));
    await press(mBtn);
    check("a press mid-exit opens it again: shown, not inert, data-state open, focus in it", model("xm") === "true" && up(menu) && drawn(menu) && !menu.hasAttribute("inert") && menu.getAttribute("data-state") === "open" && inside(menu, active()), how() + look(menu));
    await until(700);
    check("the cancelled exit hides nothing and sends no ui.onExited", model("xm") === "true" && up(menu) && drawn(menu) && exits() === 1, how() + look(menu));
    await key("Escape");
    await untilSettled(menu);
    check("closing it again plays and ends one exit", settled(menu) && exits() === 2 && active() === mBtn, how() + look(menu));

    // Picked with Enter: the view closes it.
    await press(mBtn);
    f0 = falses(menu);
    await key("ArrowDown");
    await key("Enter");
    check("Enter on an item closes the menu at once, focus back on its button, while its exit plays", model("xm") === "false" && active() === mBtn && exiting(menu), how() + look(menu));
    await untilSettled(menu);
    check("it hides after its exit: one ui.onExited, and no toggle false (the view closed it)", settled(menu) && exits() === 3 && falses(menu) === f0 && active() === mBtn, how() + look(menu));

    if (!fallback) {
      // Tab out of a popover: focus stays where Tab took it.
      const pop = byId("xpop");
      await press(byId("xpBtn"));
      check("the popover opens with focus in it", pop.matches(":popover-open") && inside(pop, active()), how());
      f0 = falses(pop);
      await key("Tab");
      const tabbed = active();
      check("Tab out of it closes it once, and focus stays where Tab took it", model("xp") === "false" && falses(pop) === f0 + 1 && tabbed !== null && tabbed !== document.body && !inside(pop, tabbed), how());
      check("its exit plays", exiting(pop), how() + look(pop));
      await untilSettled(pop);
      check("its hide takes no focus back, and ui.exitMotion sends no message", settled(pop) && !pop.matches(":popover-open") && active() === tabbed && exits() === 3, how() + look(pop));

      // A press outside it: the browser's light dismiss.
      await press(byId("xpBtn"));
      f0 = falses(pop);
      await press(outsideBtn);
      const pressed = active();
      check("a press outside closes it once, focus where the press put it", model("xp") === "false" && falses(pop) === f0 + 1 && !inside(pop, pressed), how());
      await untilSettled(pop);
      check("and its exit's end takes no focus back", !drawn(pop) && !pop.hasAttribute("inert") && active() === pressed, how() + look(pop));

      // The dialog and the popover inside it.
      const dlg = byId("xdlg");
      const dBtn = byId("xdBtn");
      const inner = byId("xin");
      const innerBtn = byId("xinBtn");
      await press(dBtn);
      check("the dialog opens, modal, data-state open", dlg.matches(":modal") && dlg.getAttribute("data-state") === "open", how() + look(dlg));
      await press(innerBtn);
      check("its popover opens with focus in it", inner.matches(":popover-open") && inside(inner, active()), how());
      await key("Escape");
      check("Escape closes the inner popover alone: focus back on its button in the dialog at once, the dialog open and not inert", model("xn") === "false" && model("xd") === "true" && active() === innerBtn && exiting(inner) && dlg.matches(":modal") && !dlg.hasAttribute("inert"), how() + look(inner));
      await untilSettled(inner);
      check("the inner popover hides after its exit, focus still on its button", settled(inner) && active() === innerBtn && dlg.matches(":modal"), how() + look(inner));
      const e0 = exits();
      await key("Escape");
      check("Escape closes the dialog at once: no modal, the page usable, focus back on its opener", model("xd") === "false" && document.querySelector(":modal") === null && !dlg.matches("[open]") && active() === dBtn && dBtn.closest("[inert]") === null, how() + look(dlg));
      check("and its exit plays, drawn by its own display transition", exiting(dlg), how() + look(dlg));
      await untilSettled(dlg);
      check("the dialog hides after its exit, with one ui.onExited", settled(dlg) && exits() === e0 + 1 && active() === dBtn, how() + look(dlg));

      // A zero-duration exit hides at once.
      const zero = byId("xzero");
      await press(byId("xzBtn"));
      const e1 = exits();
      await key("Escape");
      check("a zero-duration exit hides at once", settled(zero) && !zero.matches(":popover-open") && active() === byId("xzBtn"), how() + look(zero));
      await until(100);
      check("and ui.onExited comes once, at the next frame", exits() === e1 + 1, how());

      // A paused animation never ends: the cap does.
      const cap = byId("xcap");
      await press(byId("xcBtn"));
      const e2 = exits();
      let closedAt = 0;
      const obs = new MutationObserver(() => {
        if (closedAt === 0 && cap.getAttribute("data-state") === "closed") {
          closedAt = performance.now();
        }
      });
      obs.observe(cap, { attributes: true, attributeFilter: ["data-state"] });
      await key("Escape");
      obs.disconnect();
      const t0 = closedAt || performance.now();
      check("a paused exit plays", exiting(cap), how() + look(cap));
      let took = -1;
      while (performance.now() - t0 < 2500) {
        await frame();
        settle();
        if (!drawn(cap)) {
          took = performance.now() - t0;
          break;
        }
      }
      check("its 1 s cap hides it", settled(cap) && took >= 900 && took < 1500, "took " + took + look(cap));
      check("with one ui.onExited", exits() === e2 + 1, how());

      // A sheet (no top layer): `hidden` hides it once its exit ends.
      const sheet = byId("xsheet");
      const sBtn = byId("xsBtn");
      sBtn.scrollIntoView({ block: "center" });
      await press(sBtn);
      check("a press opens the sheet: data-state open, not inert, focus in it, the rest of its frame inert", model("xs") === "true" && drawn(sheet) && !sheet.hidden && sheet.getAttribute("data-state") === "open" && !sheet.hasAttribute("inert") && inside(sheet, active()) && sBtn.inert, how() + look(sheet));
      const e4 = exits();
      await key("Escape");
      check("Escape closes the sheet at once: the model, its frame usable, focus back on its button", model("xs") === "false" && sBtn.closest("[inert]") === null && active() === sBtn, how() + look(sheet));
      check("and it plays its exit: drawn, not hidden, inert, data-state closed", exiting(sheet) && !sheet.hidden, how() + look(sheet));
      await untilSettled(sheet);
      check("it hides after its exit, by hidden, with one ui.onExited, focus still on its button", settled(sheet) && sheet.hidden && exits() === e4 + 1 && active() === sBtn, how() + look(sheet));
      // Reopened mid-exit, by a press on its button through the exit's pixels.
      await press(sBtn);
      await key("Escape");
      check("a second close of the sheet plays its exit", exiting(sheet) && model("xs") === "false", how() + look(sheet));
      await press(sBtn);
      check("a press on its button through the exiting sheet opens it again: not hidden, not inert, data-state open, focus in it", model("xs") === "true" && drawn(sheet) && !sheet.hidden && !sheet.hasAttribute("inert") && sheet.getAttribute("data-state") === "open" && inside(sheet, active()), how() + look(sheet));
      await until(700);
      check("the sheet's cancelled exit hides nothing and sends no ui.onExited", model("xs") === "true" && drawn(sheet) && !sheet.hidden && exits() === e4 + 1, how() + look(sheet));
      await key("Escape");
      await untilSettled(sheet);
      check("closing the sheet again plays and ends one exit", settled(sheet) && sheet.hidden && exits() === e4 + 2 && active() === sBtn, how() + look(sheet));

      // Reduced motion: no exit.
      await lscHost("motion reduce");
      await press(mBtn);
      const e3 = exits();
      await key("Escape");
      check("under prefers-reduced-motion: reduce the menu hides at once, focus back on its button", settled(menu) && !menu.matches(":popover-open") && active() === mBtn && model("xm") === "false", how() + look(menu));
      await until(100);
      check("and ui.onExited comes once", exits() === e3 + 1, how());
      await lscHost("motion no-preference");
    }
  }
  // The scroll seam (`ui.scrolled`, `ui.anchorEnd`, `ui.scrollTo`,
  // `ui.jumpToEnd`): a carousel and a turn log, the log's turns landing as
  // patches the driver makes, as streamed content does.
  if (scene === "scroll" || scene === "scrollheld") {
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const tap = async (id) => {
      await press(byId(id));
    };
    const how = () => "model " + S.names[String(state)];
    await until(300);
    const log = byId("log");
    if (log === null) throw new Error("no log: " + document.body.innerHTML.slice(0, 600));
    const logInfo = $mInfo(log);
    if (logInfo === null || logInfo === undefined) throw new Error("no info for the log: tables " + tables() + " copies " + document.querySelectorAll("[id=lsc-app-log]").length + " root " + $domRoot.outerHTML.slice(0, 300) + " mountout " + JSON.stringify(mountOut));;
    const logId = logInfo.id;
    const atEnd = () => Math.abs(log.scrollHeight - log.clientHeight - log.scrollTop) < 1.5;
    let nextId = 5000;
    // A turn lands in the log: one element, or with `kids` children in it.
    const land = (kids) => {
      const id = nextId++;
      const ops = [["create", id, 0, 0, "p", ""], ["attr", id, 0, 0, "class", "logrow"]];
      for (let i = 0; i < kids; i++) {
        const k = nextId++;
        ops.push(["create", k, 0, 0, "span", ""], ["insert", k, id, 0, "", ""]);
      }
      ops.push(["insert", id, logId, 0, "", ""]);
      return patch(ops);
    };
    // A turn that holds one text node, which later patches rewrite: the way
    // streamed text grows a turn with no element added.
    const landText = (text) => {
      const id = nextId++;
      const t = nextId++;
      const err = patch([["create", id, 0, 0, "p", ""], ["attr", id, 0, 0, "class", "logrow"], ["createText", t, 0, 0, "", text], ["insert", t, id, 0, "", ""], ["insert", id, logId, 0, "", ""]]);
      return { id, t, err };
    };
    const words = (n) => {
      let w = "";
      for (let i = 0; i < n; i++) w += "word" + i + " ";
      return w;
    };
    const anchors = () => records.filter((r) => r.type === "lsc-anchor").length;
    const scrolls = () => records.filter((r) => r.type === "scroll").length;
    if (scene === "scrollheld") {
      await until(300);
      a11yCheck("a held log");
      check("held start: the log opens at its top, unpinned", log.scrollTop === 0 && model("pin") === "false", how() + " top " + log.scrollTop);
      log.scrollTop = 30;
      await until(300);
      check("(30 px is 90 from the end, past the 40 threshold) and the held start is once: the intent does not run again", log.scrollTop === 30, "top " + log.scrollTop);
      same("a turn lands in the held log", land(0), null);
      await until(200);
      check("unpinned, it counts the turn and does not move", model("news") === "1" && model("pin") === "false" && log.scrollTop === 30, how() + " top " + log.scrollTop);
    } else {
      await until(300);
      a11yCheck("a carousel and a log that follows its end");
      check("first appear: the log opens at its end, pinned", atEnd() && model("pin") === "true" && model("news") === "0", how() + " top " + log.scrollTop + " of " + log.scrollHeight);
      same("three turns land while pinned", land(0) ?? land(0) ?? land(0), null);
      await until(300);
      check("pinned, it follows what lands to the end and counts nothing", atEnd() && model("pin") === "true" && model("news") === "0", how() + " top " + log.scrollTop + " of " + log.scrollHeight);
      const streamed = landText("a");
      same("a turn lands whose text then streams", streamed.err, null);
      await until(200);
      same("its text grows by a text patch alone", patch([["text", streamed.t, 0, 0, "", words(300)]]), null);
      await until(300);
      check("pinned, text that grows the last turn is followed to the end", atEnd() && model("pin") === "true" && model("news") === "0", how() + " top " + log.scrollTop + " of " + log.scrollHeight);
      log.scrollTop = 0;
      await until(200);
      check("scrolling above the threshold unpins", model("pin") === "false" && model("news") === "0", how());
      land(0);
      await until(100);
      land(0);
      await until(200);
      check("unpinned, each turn that lands is counted and nothing moves", model("news") === "2" && log.scrollTop === 0, how() + " top " + log.scrollTop);
      land(2);
      await until(200);
      check("a turn with children in it is one", model("news") === "3" && log.scrollTop === 0, how());
      const live = landText("b");
      same("a turn with text lands in the unpinned log", live.err, null);
      await until(200);
      check("a turn with text is counted", model("news") === "4" && log.scrollTop === 0, how());
      same("unpinned, its text grows by a text patch", patch([["text", live.t, 0, 0, "", words(300)]]), null);
      await until(300);
      check("unpinned, growing text moves nothing and counts nothing", model("news") === "4" && model("pin") === "false" && log.scrollTop === 0, how() + " top " + log.scrollTop);
      const inner = nextId++;
      same("an element lands inside a turn that is there", patch([["create", inner, 0, 0, "span", ""], ["insert", inner, live.id, 0, "", ""]]), null);
      await until(200);
      check("unpinned, an element added inside an existing turn is not counted", model("news") === "4" && log.scrollTop === 0, how());
      same("an existing turn moves to the top of the log", patch([["move", live.id, logId, $mInfo(log.firstElementChild).id, "", ""]]), null);
      await until(200);
      check("unpinned, a turn moved within the log is not counted", $mInfo(log.firstElementChild).id === live.id && model("news") === "4" && model("pin") === "false" && log.scrollTop === 0, how() + " top " + log.scrollTop);
      const before = anchors();
      log.scrollTop = 20;
      await until(200);
      check("a scroll that changes neither pinned nor the count sends no change", anchors() === before && model("news") === "4", how() + " " + before + " then " + anchors());
      log.scrollTop = log.scrollHeight;
      await until(200);
      check("reaching the end by hand pins it and clears the count", model("pin") === "true" && model("news") === "0", how());
      log.scrollTop = 0;
      await until(200);
      land(0);
      await until(200);
      check("unpinned again, a turn is counted", model("pin") === "false" && model("news") === "1", how());
      await tap("sSend");
      await until(1000);
      check("an own send's jumpToEnd scrolls to the end, pins it and clears the count", atEnd() && model("pin") === "true" && model("news") === "0" && model("jq") === "1", how() + " top " + log.scrollTop);
      await lscHost("motion reduce");
      log.scrollTop = 0;
      await until(200);
      land(0);
      await until(100);
      await tap("sSend");
      await until(100);
      check("under reduced motion jumpToEnd is instant", atEnd() && model("pin") === "true" && model("news") === "0" && model("jq") === "2", how() + " top " + log.scrollTop);
      await lscHost("motion no-preference");
      // Each case sends (jumpToEnd, smooth) and checks that the send ran, so
      // a missed tap cannot pass a case by doing nothing.
      let jqn = 2;
      const send = async (what) => {
        byId("sSend").scrollIntoView({ block: "nearest" });
        await until(30);
        await tap("sSend");
        jqn++;
        await until(20);
        check(what + ": the send ran", model("jq") === String(jqn), how() + " jq " + model("jq") + " want " + jqn);
      };
      // The reader interrupts a smooth jump to the end with PageUp: the
      // hold ends, the pin is the real distance, and a turn landing later
      // does not drag the reader back to the end.
      log.scrollTop = 0;
      await until(200);
      await send("PageUp case");
      await until(30);
      log.focus({ preventScroll: true });
      await key("PageUp");
      await until(1500);
      const stopped = log.scrollTop;
      check("PageUp during a smooth jump to the end leaves it unpinned once motion stops", !atEnd() && model("pin") === "false", how() + " top " + stopped + " of " + log.scrollHeight);
      land(0);
      await until(300);
      check("and a turn that lands after it is counted and does not move the log", model("news") === "1" && log.scrollTop === stopped, how() + " top " + log.scrollTop + " was " + stopped);
      // The reader scrolls back by hand during a jump (no key or wheel
      // event): the hold ends on the reversal alone, within a frame or two,
      // so a turn landing right after is counted, not followed.
      log.scrollTop = 0;
      await until(200);
      await send("scroll-back case");
      log.scrollTop = 0;
      await until(40);
      land(0);
      await until(300);
      check("scrolling back to the top during a smooth jump ends the hold at once: a turn landing two frames later is counted, unpinned, nothing moves", model("pin") === "false" && model("news") === "1" && log.scrollTop === 0, how() + " top " + log.scrollTop);
      // A cancelled jump that never moved back: the stall rule ends the
      // hold, so a turn landing after a dozen still frames is counted.
      log.scrollTop = 0;
      await until(200);
      await send("stall case");
      log.scrollTop = log.scrollTop;
      const held = log.scrollTop;
      await until(350);
      land(0);
      await until(300);
      check("a jump cancelled in place stops holding the pin: a turn landing after it is counted and the log stays", model("pin") === "false" && model("news") === "1" && log.scrollTop === held && !atEnd(), how() + " top " + log.scrollTop + " was " + held);
      // An uninterrupted smooth jump still holds the pin: a turn that
      // lands while it travels is followed to the end.
      await send("uninterrupted case");
      land(0);
      await until(1500);
      check("a turn landing mid-travel of an uninterrupted jump is followed: at the end, pinned, nothing counted", atEnd() && model("pin") === "true" && model("news") === "0", how() + " top " + log.scrollTop + " of " + log.scrollHeight);
      // The carousel.
      const car = byId("car");
      const n0 = scrolls();
      car.scrollLeft = 100;
      car.scrollLeft = 150;
      car.scrollLeft = 200;
      await until(250);
      const made = records.filter((r) => r.type === "scroll").slice(n0);
      const last = made.length > 0 ? made[made.length - 1].value.split(",") : [];
      check("scrolls in one frame report once, with the metrics", made.length === 1 && last.join(",") === "200,0,1200," + byId("car").clientHeight + ",300," + byId("car").clientHeight, JSON.stringify(made.map((r) => r.value)) + " " + how());
      log.scrollTop = 0;
      await until(200);
      await tap("sGo");
      await until(1000);
      check("scrollTo a card scrolls the carousel, and the log, whose request did not change, stays", car.scrollLeft === 300 && log.scrollTop === 0 && model("cq") === "1", how() + " left " + car.scrollLeft + " top " + log.scrollTop);
      await lscHost("motion reduce");
      await tap("sGo");
      await until(100);
      check("under reduced motion scrollTo is a cut", car.scrollLeft === 600 && model("cq") === "2", how() + " left " + car.scrollLeft);
      await lscHost("motion no-preference");
    }
  }
  // The observation seam (`ui.lengthOf`, `ui.landed`): a box whose computed
  // `--obs-unit` is reported, and whose `data-body` elements' new children are.
  // Taking the labels off lets go of both observations: no report after.
  if (scene === "unobserve") {
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const ob = byId("ob");
    await until(300);
    a11yCheck("a box that lets go of its observations");
    same("the first length is read", model("lenv"), "24");
    const b0 = $mInfo(byId("b0")).id;
    // A turn that moves in the same batch as a child appended to its body: the child is an item.
    const t0 = $mInfo(byId("t0")).id;
    const c0 = 5999;
    same("a turn moves and a child is appended to its body in one batch", patch([["move", t0, $mInfo(ob).id, 0, "", ""], ["create", c0, 0, 0, "p", ""], ["insert", c0, b0, 0, "", ""]]), null);
    await until(500);
    same("the child of a moved turn lands", model("lands"), "other;");
    const c1 = 6000;
    same("a child is appended", patch([["create", c1, 0, 0, "p", ""], ["insert", c1, b0, 0, "", ""]]), null);
    await until(300);
    same("it lands while the labels are on", model("lands"), "other;other;");
    byId("offb").click();
    await until(500);
    same("the labels are off", model("off"), "true");
    const taken = records.length;
    ob.style.setProperty("--obs-unit", "40px");
    const c2 = 6001;
    same("a child is appended after", patch([["create", c2, 0, 0, "p", ""], ["insert", c2, b0, 0, "", ""]]), null);
    ob.style.setProperty("--obs-unit", "50px");
    await until(1000);
    check("neither a length nor a landing is reported after they are let go", records.length === taken && model("lenv") === "24" && model("lands") === "other;other;", "records " + (records.length - taken) + " more, model " + S.names[String(state)]);
    return lines;
  }
  if (scene === "observe") {
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const how = () => "model " + S.names[String(state)];
    await until(300);
    a11yCheck("a box that reports a length and its landed items");
    const ob = byId("ob");
    const obId = $mInfo(ob).id;
    same("the first length is 1.5rem at the root's 16px", model("lenv"), "24");
    ob.classList.add("wide");
    await until(300);
    same("a class that changes the token is read: 40px", model("lenv"), "40");
    document.documentElement.style.fontSize = "20px";
    ob.classList.remove("wide");
    await until(300);
    same("back to 1.5rem against a 20px root", model("lenv"), "30");
    document.documentElement.style.fontSize = "";
    await until(300);
    same("the root's size back: 24", model("lenv"), "24");
    same("what was there at the start is not reported", model("lands"), "");
    let nextId = 6000;
    const mk = (tag, attrs, kids) => {
      const id = nextId++;
      const ops = [["create", id, 0, 0, tag, ""]];
      for (const [k, v] of attrs) ops.push(["attr", id, 0, 0, k, v]);
      for (const c of kids) ops.push(["insert", c.id, id, 0, "", ""]);
      return { id, ops: [...ops] };
    };
    // A second child appended to a body that is there.
    const b0 = $mInfo(byId("b0")).id;
    const c1 = nextId++;
    same("a second child is appended to an existing body", patch([["create", c1, 0, 0, "p", ""], ["insert", c1, b0, 0, "", ""]]), null);
    await until(200);
    same("it is one item, in its turn's voice", model("lands"), "other;");
    // A whole turn lands: an own turn whose body holds two children, and a
    // paragraph outside the body.
    const k1 = mk("p", [], []);
    const k2 = mk("p", [], []);
    const body = mk("div", [["data-body", ""]], [k1, k2]);
    const deco = mk("p", [], []);
    const turn = mk("div", [["data-voice", "own"]], [deco, body]);
    same("a whole turn lands", patch([...k1.ops, ...k2.ops, ...body.ops, ...deco.ops, ...turn.ops, ["insert", turn.id, obId, 0, "", ""]]), null);
    await until(200);
    same("two items of the own voice, the decoration not counted", model("lands"), "other;own,own;");
    // A move within the page lands nothing.
    same("an item moves to another body", patch([["move", c1, body.id, 0, "", ""]]), null);
    await until(200);
    same("a moved item is not new", model("lands"), "other;own,own;");
    // Text that grows lands nothing.
    byId("p0").firstChild.data = "first, and then much more";
    await until(200);
    same("text that grows is not an item", model("lands"), "other;own,own;");
    // A turn with no voice reads `-`.
    const k3 = mk("p", [], []);
    const body2 = mk("div", [["data-body", ""]], [k3]);
    same("a turn with no voice lands", patch([...k3.ops, ...body2.ops, ["insert", body2.id, obId, 0, "", ""]]), null);
    await until(200);
    same("a turn with no voice attribute names none", model("lands"), "other;own,own;;");
    const k4 = mk("p", [], []);
    const body3 = mk("div", [["data-body", ""]], [k4]);
    const turn3 = mk("div", [["data-voice", "a,b"]], [body3]);
    same("a turn whose voice holds a comma lands", patch([...k4.ops, ...body3.ops, ...turn3.ops, ["insert", turn3.id, obId, 0, "", ""]]), null);
    await until(200);
    same("its voice is none, not two voices", model("lands"), "other;own,own;;;");
    check("no batch was lost or doubled", model("lands").split(";").length === 5, how());
    let step = "start";
    try {
      // A voice that is no CSS identifier still lands, by its name.
      const k5 = mk("p", [], []);
      const body5 = mk("div", [["data-body", ""]], [k5]);
      const turn5 = mk("div", [["data-voice", "1voice"]], [body5]);
      same("a turn whose voice starts with a digit lands", patch([...k5.ops, ...body5.ops, ...turn5.ops, ["insert", turn5.id, obId, 0, "", ""]]), null);
      await until(1000);
      same("its voice is read, not lost", model("lands"), "other;own,own;;;1voice;");
      // An item inserted into a turn that a later change of the batch removes is not an item.
      step = "s1";
      const c9 = nextId++;
      const t0 = $mInfo(byId("t0")).id;
      same("an item is added to a body and its turn removed in one batch", patch([["create", c9, 0, 0, "p", ""], ["insert", c9, b0, 0, "", ""], ["remove", t0, 0, 0, "", ""]]), null);
      await until(1000);
      same("it is not counted", model("lands"), "other;own,own;;;1voice;");
      // A length that is no number in px, rem or em reports none; a huge one does not wrap; em reads the element's font.
      step = "s2";
      ob.style.setProperty("--obs-unit", "calc(1px + 2px)");
      await until(1000);
      same("an unresolved length is none", model("lenv"), "none");
      step = "s3";
      ob.style.setProperty("--obs-unit", "4294967300px");
      await until(1000);
      same("a huge length is none, not a wrapped number", model("lenv"), "none");
      step = "s4";
      ob.style.fontSize = "10px";
      ob.style.setProperty("--obs-unit", "2em");
      await until(1000);
      same("em is read against the element's own font: 20", model("lenv"), "20");
    } catch (e) {
      check("the added observe checks ran to the end", false, "threw after " + step + ": " + e.message);
    }
  }
  // The carousel scene (`ui.scrollToChild` with keep, `ui.onChildAt`): the
  // second of three cards is held at first paint, Next asks for the third,
  // a scroll to another card, set with no user event, is told to the app, a resize keeps the card aligned.
  if (scene === "carousel") {
    const until = async (ms) => {
      const end = performance.now() + ms;
      while (performance.now() < end) {
        await frame();
        settle();
      }
    };
    const how = () => "model " + S.names[String(state)];
    await until(400);
    const car = byId("car");
    if (car === null) throw new Error("no carousel: " + document.body.innerHTML.slice(0, 600));
    let told0 = 0;
    const told = () => records.filter((r) => r.type === "lsc-childat").length - told0;
    a11yCheck("a carousel held by child");
    check("first paint: the second card is aligned with no scroll event of the reader's", car.scrollLeft === 300 && model("ci") === "1" && model("ca") === "0", how() + " left " + car.scrollLeft);
    check("and the runtime's own alignment tells the app nothing", told() === 0, "told " + told());
    await lscHost("shot carousel-first-paint");
    // A scroller held at its first card (already at 0, so the alignment moves nothing): a scroll
    // the reader makes a few frames after first paint, with no gesture, is told to the app.
    const k0 = byId("k0");
    k0.scrollLeft = 300;
    await until(400);
    check("a scroll right after a first paint that moved nothing is told to the app", model("c2") === "1", how() + " left " + k0.scrollLeft);
    told0 = 1;
    await press(byId("cNext"));
    await until(400);
    check("Next aligns the third card, and the app is not told of its own alignment", car.scrollLeft === 600 && model("ci") === "2" && model("ca") === "0" && told() === 0, how() + " left " + car.scrollLeft + " told " + told());
    await lscHost("shot carousel-after-next");
    car.scrollLeft = 0;
    await until(400);
    check("a scroll to the first card, with no user event, is told to the app once, as that card's index", model("at") === "0" && model("ci") === "0" && model("ca") === "1" && told() === 1, how() + " left " + car.scrollLeft + " told " + told());
    check("and the held child follows the swipe without scrolling the carousel again", car.scrollLeft === 0, "left " + car.scrollLeft);
    car.scrollLeft = 300;
    await until(400);
    check("a swipe to the second card is told", model("at") === "1" && model("ca") === "2", how());
    const cards = [byId("c0"), byId("c1"), byId("c2")];
    await press(byId("cNext"));
    await frame();
    await frame();
    await frame();
    check("a smooth, kept Next is still on its way a few frames in, not cut short by the observer's first delivery", car.scrollLeft > 300 && car.scrollLeft < 600, "left " + car.scrollLeft);
    await until(400);
    check("Next after a swipe aligns the card after the swiped one", car.scrollLeft === 600 && model("ci") === "2", how() + " left " + car.scrollLeft);
    // A controlled owner that refuses a swipe: told once, and the scroller is put back.
    await press(byId("cRej"));
    car.scrollLeft = 0;
    await until(500);
    check("a swipe the app refuses is told, and the carousel is put back to the card the app holds", model("at") === "0" && model("ci") === "2" && model("ca") === "3" && car.scrollLeft === 600, how() + " left " + car.scrollLeft);
    await press(byId("cRej"));
    // Cards that change size while the reader is idle: the held card stays aligned.
    for (const c of cards) c.style.flexBasis = "320px";
    await until(300);
    check("a resize that moves the cards keeps the third aligned", car.scrollLeft === 640, "left " + car.scrollLeft);
    // A tap or a key in a card scrolls nothing: the card stays held through a resize.
    cards[2].dispatchEvent(new Event("pointerdown", { bubbles: true }));
    cards[2].dispatchEvent(new Event("keydown", { bubbles: true }));
    await until(800);
    for (const c of cards) c.style.flexBasis = "330px";
    await until(300);
    check("after a tap and a key in a card, a resize still keeps the third aligned", car.scrollLeft === 660, "left " + car.scrollLeft);
    // A tap, then a resize while the tap's gesture frames still run: the runtime's own alignment is not the reader's scroll, so keep stays on.
    cards[2].dispatchEvent(new Event("pointerdown", { bubbles: true }));
    for (const c of cards) c.style.flexBasis = "335px";
    await until(100);
    check("a resize right after a tap in a card aligns the third card", car.scrollLeft === 670, "left " + car.scrollLeft);
    await until(800);
    for (const c of cards) c.style.flexBasis = "330px";
    await until(300);
    check("and the tap's frames did not turn keep off: a later resize still keeps the third aligned", car.scrollLeft === 660, "left " + car.scrollLeft);
    // A scroll the reader makes with no gesture (a Tab focus, find-in-page) one frame after a resize: told, not taken as the layout's.
    await press(byId("cRej"));
    const toldLay = told();
    for (const c of cards) c.style.flexBasis = "340px";
    // The observer's alignment has just run (the third card is at its new place): the 3 resize frames are still going.
    for (let i = 0; i < 60 && car.scrollLeft !== 680; i++) await frame();
    car.scrollLeft = 100;
    await until(500);
    check("a scroll with no gesture right after a resize's alignment is told to the app", told() === toldLay + 1 && model("ci") === "2", how() + " left " + car.scrollLeft + " told " + told() + " before " + toldLay);
    await press(byId("cRej"));
    for (const c of cards) c.style.flexBasis = "330px";
    await until(300);
    check("and the third is aligned again", car.scrollLeft === 660, "left " + car.scrollLeft);
    // An alignment's aim is spent by the first scroll after it: after a swipe the owner accepts, a wheel scroll back to the exact place the alignment put the scroller is the reader's, and is told.
    const toldAim = told();
    for (const c of cards) c.style.flexBasis = "340px";
    await until(300);
    check("a resize aligns the third card at its exact place", car.scrollLeft === 680, "left " + car.scrollLeft);
    car.dispatchEvent(new Event("wheel"));
    car.scrollLeft = 340;
    await until(300);
    check("a wheel swipe to the second card is told and accepted", told() === toldAim + 1 && model("ci") === "1", how() + " told " + told() + " before " + toldAim);
    car.dispatchEvent(new Event("wheel"));
    car.scrollLeft = 680;
    await until(500);
    check("and a wheel scroll back to the exact place of the earlier alignment is told, not taken as the runtime's own", told() === toldAim + 2 && model("ci") === "2" && car.scrollLeft === 680, how() + " left " + car.scrollLeft + " told " + told() + " before " + toldAim);
    for (const c of cards) c.style.flexBasis = "330px";
    await until(300);
    check("and keep holds the third again after the owner answered", car.scrollLeft === 660, "left " + car.scrollLeft);
    // A box that holds two cards cannot reach the last at its start: the runtime's
    // own alignment ends short of it, and that is not told as a swipe.
    const toldBefore = told();
    const caBefore = model("ca");
    car.style.width = "700px";
    await until(500);
    check("an alignment that stops short of its card is not told to the app as a swipe", told() === toldBefore && model("ca") === caBefore && model("ci") === "2", how() + " left " + car.scrollLeft + " told " + told());
    // The box is at its end and the card cannot reach its start: a resize of the cards (their height, so the room stays the same) aligns again and moves
    // nothing, so a scroll the reader makes next, with no gesture, is told (the app refuses it here).
    await press(byId("cRej"));
    for (const c of cards) c.style.height = "41px";
    await until(500);
    car.scrollLeft = 100;
    await until(500);
    check("a clamped alignment that moved nothing does not swallow the reader's next scroll", told() === toldBefore + 1 && model("ci") === "2", how() + " left " + car.scrollLeft + " told " + told() + " before " + toldBefore);
    await press(byId("cRej"));
    for (const c of cards) c.style.height = "";
    car.style.width = "";
    await until(400);
    check("and the third is aligned again when the box is back", car.scrollLeft === 660, "left " + car.scrollLeft);
    // Once the reader scrolls by hand (a gesture, then a scroll), a resize leaves the scroller where it is.
    car.dispatchEvent(new Event("wheel"));
    car.scrollLeft = 659;
    await until(100);
    for (const c of cards) c.style.flexBasis = "340px";
    await until(300);
    check("after a wheel that scrolled, a resize leaves the scroller where it was", car.scrollLeft === 659, "left " + car.scrollLeft);
    // An owner that refuses a swipe and answers late, long after the view was put back:
    // the view follows the owner whenever it answers.
    await press(byId("cRej"));
    car.scrollLeft = 0;
    await until(500);
    check("a refused swipe is put back to the card the app holds", model("at") === "0" && model("ci") === "2" && car.scrollLeft > 600, how() + " left " + car.scrollLeft);
    await until(1000);
    await press(byId("cLate"));
    await until(500);
    check("an owner that accepts that swipe a second later is followed: the view and the app agree", model("ci") === "0" && car.scrollLeft === 0, how() + " left " + car.scrollLeft);
    await lscHost("shot carousel-after-late-accept");
    // After a swipe the owner accepts, the card is held again: a resize keeps it aligned.
    car.dispatchEvent(new Event("wheel"));
    car.scrollLeft = 340;
    await until(500);
    check("a swipe by wheel to the second card is accepted by the owner", model("ci") === "1" && model("at") === "1", how() + " left " + car.scrollLeft);
    for (const c of cards) c.style.flexBasis = "350px";
    await until(300);
    check("and after the owner answers, a resize keeps the second card aligned", car.scrollLeft === 350, "left " + car.scrollLeft);
    // An owner that answers a swipe with a new request: the smooth alignment it starts is not cut
    // short by the put-back that was waiting for an answer.
    await press(byId("cBump"));
    const ca0 = model("ca");
    car.scrollLeft = 0;
    for (let i = 0; i < 120 && model("ca") === ca0; i++) {
      await frame();
      settle();
    }
    for (let i = 0; i < 5; i++) {
      await frame();
      settle();
    }
    check("an owner that answers a swipe with a new request gets a smooth alignment, not a jump", model("ca") !== ca0 && car.scrollLeft > 0 && car.scrollLeft < 700, how() + " left " + car.scrollLeft);
    await until(500);
    await press(byId("cBump"));
    // Held with no child listener: the reader's own scroll is still told apart from a resize.
    const k1 = byId("k1");
    const k1cards = [byId("k1a"), byId("k1b"), byId("k1c")];
    check("a held scroller with no listener starts on its second card", k1.scrollLeft === 300, "left " + k1.scrollLeft);
    k1.dispatchEvent(new Event("wheel"));
    k1.scrollLeft = 100;
    await until(100);
    for (const c of k1cards) c.style.flexBasis = "320px";
    await until(300);
    check("after a wheel that scrolled it, a resize leaves a scroller with no listener where it was", k1.scrollLeft === 100, "left " + k1.scrollLeft);
  }
  // The pointer scene (`ui.onPointer`): a handle that captures, a pan-y row
  // that captures, a box that listens without capture, and a button that
  // takes the handle's capture off and puts it back. Each record's value is
  // "<phase> <id> <primary> <button> <buttons> <client x> <client y> <x> <y>
  // <width> <height>" and its key the pointer's kind (jsgen-runtime-pointer.js).
  if (scene === "pointer") {
    const how = () => "model " + S.names[String(state)];
    const handle = byId("phandle");
    const row = byId("prow");
    const free = byId("pfree");
    const parse = (r) => {
      const w = r.value.split(" ");
      return {
        type: r.type,
        node: r.id,
        kind: r.key,
        words: w.length,
        phase: w[0],
        id: Number(w[1]),
        primary: w[2] === "1",
        button: Number(w[3]),
        buttons: Number(w[4]),
        cx: Number(w[5]),
        cy: Number(w[6]),
        x: Number(w[7]),
        y: Number(w[8]),
        w: Number(w[9]),
        h: Number(w[10]),
      };
    };
    const near = (a, b) => Math.abs(a - b) <= 1;
    let seen = records.length;
    // The pointer records since the last call.
    const fresh = () => {
      const out = records.slice(seen).filter((r) => r.type.includes("pointer")).map(parse);
      seen = records.length;
      return out;
    };
    const show = (rs) => JSON.stringify(rs.map((r) => r.type + " " + r.node + " " + r.kind + " " + r.phase + " " + r.id + " " + r.button + "/" + r.buttons + " @" + r.cx + "," + r.cy + " in " + r.x + "," + r.y + " of " + r.w + "x" + r.h));
    const box = (el) => el.getBoundingClientRect();
    const at = (x, y) => x.toFixed(1) + " " + y.toFixed(1);
    const host = async (what) => {
      const answer = await lscHost(what);
      await wait();
      return answer;
    };
    const onNode = (rs, type, node) => rs.filter((r) => r.type === type && r.node === node);
    check("the handle's touch-action is the view's none, the row's pan-y", getComputedStyle(handle).touchAction === "none" && getComputedStyle(row).touchAction === "pan-y", getComputedStyle(handle).touchAction + " " + getComputedStyle(row).touchAction);

    // A pen hovering over the box that listens without capture.
    const fb = box(free);
    const [fx, fy] = [fb.left + 50, fb.top + 30];
    await host("move " + at(fx, fy) + " pen");
    let rs = fresh();
    const pen = rs.find((r) => r.type === "pointermove" && r.kind === "pen");
    check("a pen hovering over a box that listens sends a move of kind pen, with no button and its position", pen !== undefined && pen.words === 11 && pen.phase === "move" && pen.buttons === 0 && near(pen.cx, fx) && near(pen.cy, fy) && near(pen.x, 50) && near(pen.y, 30), show(rs));
    const freeId = pen === undefined ? -2 : pen.node;

    // A mouse's drag of the handle, out of it and over the box, and back up.
    const hb = box(handle);
    const [hx, hy] = [hb.left + 30, hb.top + 20];
    await host("mousehold " + at(hx, hy));
    rs = fresh();
    const down = rs.find((r) => r.type === "pointerdown");
    check(
      "a mouse's down on the handle: the pointer, its button, and its position in the viewport and in the handle's box",
      down !== undefined && down.kind === "mouse" && down.primary && down.button === 0 && down.buttons === 1 && near(down.cx, hx) && near(down.cy, hy) && near(down.x, 30) && near(down.y, 20) && Math.abs(down.w - hb.width) < 0.02 && Math.abs(down.h - hb.height) < 0.02,
      show(rs) + " box " + hb.width + "x" + hb.height,
    );
    const handleId = down === undefined ? -3 : down.node;
    const mouseId = down === undefined ? -1 : down.id;
    check("the down captured the mouse synchronously, in its own dispatch", handle.hasPointerCapture(mouseId) && model("pd") === "mouse", how());
    const classBefore = handle.className;
    await host("mouseto " + at(hx + 10, hy + 5));
    rs = fresh();
    const m1 = onNode(rs, "pointermove", handleId).pop();
    check("a move with the button held comes to the handle with its position", m1 !== undefined && m1.button === -1 && m1.buttons === 1 && near(m1.cx, hx + 10) && near(m1.cy, hy + 5) && near(m1.x, 40) && near(m1.y, 25), show(rs));
    check("the handle heard got for the mouse", model("pg") === "true" && records.some((r) => r.type === "gotpointercapture" && r.id === handleId), how());
    check(
      "the move re-rendered the captured handle (its class and text), which is the same node and still holds the pointer",
      model("pm") === "true" && handle.className === "phandle odd" && handle.className !== classBefore && handle.textContent === "Drag odd" && byId("phandle") === handle && handle.hasPointerCapture(mouseId),
      how() + " class " + handle.className,
    );
    const ox = hb.right + 250;
    await host("mouseto " + at(ox, hy));
    rs = fresh();
    const m2 = onNode(rs, "pointermove", handleId).pop();
    check("a captured move far outside the handle still comes to it, its x past the handle's width", m2 !== undefined && near(m2.cx, ox) && m2.x > m2.w && near(m2.x, ox - hb.left), show(rs));
    await host("mouseto " + at(fx, fy));
    rs = fresh();
    const m3 = onNode(rs, "pointermove", handleId).pop();
    check("a captured move over the box comes to the handle, below its box, and the box hears nothing", m3 !== undefined && near(m3.cx, fx) && near(m3.cy, fy) && m3.y > m3.h && onNode(rs, "pointermove", freeId).length === 0, show(rs));
    check("after three renders of the handle mid-drag, it still holds the pointer", model("pm") === "true" && handle.className === "phandle odd" && handle.hasPointerCapture(mouseId), how() + " class " + handle.className);
    a11yCheck("a handle that holds a pointer");
    await host("mouseup " + at(fx, fy));
    rs = fresh();
    const up = onNode(rs, "pointerup", handleId).pop();
    check("the release over the box comes to the handle: up, with the main button and none held", up !== undefined && up.id === mouseId && up.button === 0 && up.buttons === 0 && near(up.cx, fx) && near(up.cy, fy), show(rs));
    check("and the browser lets go: lost comes, and the drag ended on up", onNode(rs, "lostpointercapture", handleId).length === 1 && !handle.hasPointerCapture(mouseId) && model("pe") === "up" && model("pl") === "true" && model("pd") === "", show(rs) + " " + how());
    check("the box heard none of the captured drag", rs.every((r) => r.node !== freeId), show(rs));

    // A touch's drag of the handle out of it, then cancelled.
    const [tx, ty] = [hb.left + 60, hb.top + 24];
    await host("touchhold " + at(tx, ty));
    rs = fresh();
    const td = onNode(rs, "pointerdown", handleId).pop();
    check("a touch's down on the handle is kind touch and primary, with the main button", td !== undefined && td.kind === "touch" && td.primary && td.button === 0 && td.buttons === 1 && near(td.cx, tx) && near(td.cy, ty) && near(td.x, 60) && model("pd") === "touch", show(rs) + " " + how());
    const touchId = td === undefined ? -1 : td.id;
    check("and it is captured", handle.hasPointerCapture(touchId), "id " + touchId);
    await host("touchto " + at(ox, ty + 120));
    rs = fresh();
    const tm = onNode(rs, "pointermove", handleId).pop();
    check("a captured touch moved far outside the handle still comes to it, with no cancel", tm !== undefined && tm.kind === "touch" && near(tm.cx, ox) && near(tm.cy, ty + 120) && tm.y > tm.h && rs.every((r) => r.type !== "pointercancel"), show(rs));
    await host("touchcancel");
    rs = fresh();
    check(
      "a cancelled touch sends cancel and lost to the handle, which ends the drag and lets go",
      onNode(rs, "pointercancel", handleId).some((r) => r.id === touchId) && onNode(rs, "lostpointercapture", handleId).some((r) => r.id === touchId) && !handle.hasPointerCapture(touchId) && model("pe") === "cancel" && model("pl") === "true" && model("pd") === "",
      show(rs) + " " + how(),
    );

    // A render that takes the capture off in the middle of a drag lets go.
    await host("mousehold " + at(hx, hy));
    rs = fresh();
    check("the mouse holds the handle again", handle.hasPointerCapture(mouseId) && model("pd") === "mouse", show(rs) + " " + how());
    // The browser applies a capture at the pointer's next event, and only
    // a capture it applied sends `got` and, let go, `lost`.
    await host("mouseto " + at(hx + 4, hy + 2));
    rs = fresh();
    check("a move in the handle applies the capture: got comes, and the move", onNode(rs, "gotpointercapture", handleId).some((r) => r.id === mouseId) && onNode(rs, "pointermove", handleId).length > 0, show(rs));
    byId("pcap").focus();
    await key("Enter");
    check("a render whose ui.onPointer has no capture lets go of the held pointer", model("pc") === "false" && !handle.hasPointerCapture(mouseId), how());
    await host("mouseto " + at(ox, hy));
    rs = fresh();
    check("lost comes, and a move outside the handle no longer reaches it", onNode(rs, "lostpointercapture", handleId).length === 1 && onNode(rs, "pointermove", handleId).length === 0 && model("pl") === "true", show(rs));
    await host("mouseup " + at(ox, hy));
    fresh();
    await key("Enter");
    check("a second render puts the capture back", model("pc") === "true", how());
    await host("mousehold " + at(hx, hy));
    check("and the next down captures again", handle.hasPointerCapture(mouseId), how());
    await host("mouseup " + at(hx, hy));
    rs = fresh();
    check("a release on the handle ends that drag on up", model("pe") === "up" && model("pd") === "" && !handle.hasPointerCapture(mouseId), show(rs) + " " + how());

    // A sideways swipe on the pan-y row.
    const rb = box(row);
    await host("touchhold " + at(rb.left + 20, rb.top + 20));
    await host("touchto " + at(rb.left + 140, rb.top + 22));
    await host("touchup");
    rs = fresh();
    const rowId = rs.length > 0 ? rs[0].node : -4;
    const rowMove = onNode(rs, "pointermove", rowId).pop();
    check(
      "a sideways swipe on a pan-y row: down, a move and up of kind touch come to the row, positioned in its box",
      rowId !== handleId && onNode(rs, "pointerdown", rowId).length === 1 && rowMove !== undefined && rowMove.kind === "touch" && near(rowMove.x, 140) && near(rowMove.y, 22) && Math.abs(rowMove.w - rb.width) < 0.02 && onNode(rs, "pointerup", rowId).length === 1,
      show(rs),
    );
    // Two fingers on the handle, both moved in one touch event, so in one
    // frame: each finger's move comes, at its own position, and each
    // finger's moves come before its up.
    const h2 = box(handle);
    const fingers = [
      [h2.left + 20, h2.top + 15, 6, 3],
      [h2.left + 90, h2.top + 25, 9, 4],
    ];
    await host("twohold " + at(fingers[0][0], fingers[0][1]) + " " + at(fingers[1][0], fingers[1][1]));
    rs = fresh();
    const downs = onNode(rs, "pointerdown", handleId);
    const fingerOf = (r) => fingers.findIndex((f) => near(r.cx, f[0]) && near(r.cy, f[1]));
    check(
      "two fingers down on the handle: two touch downs, one primary, with two pointer ids, each at its own point",
      downs.length === 2 && downs.every((r) => r.kind === "touch") && downs[0].id !== downs[1].id && downs.filter((r) => r.primary).length === 1 && fingerOf(downs[0]) !== fingerOf(downs[1]) && downs.every((r) => fingerOf(r) >= 0),
      show(rs),
    );
    const idOf = (i) => {
      const d = downs.find((r) => fingerOf(r) === i);
      return d === undefined ? -10 - i : d.id;
    };
    await host("twoto " + fingers.map((f) => at(f[0] + f[2], f[1] + f[3])).join(" "));
    rs = fresh();
    const lastMove = (i) => onNode(rs, "pointermove", handleId).filter((r) => r.id === idOf(i)).pop();
    check(
      "both fingers moved in one frame: a move for each pointer id, each at its own new position",
      [0, 1].every((i) => {
        const m = lastMove(i);
        return m !== undefined && near(m.cx, fingers[i][0] + fingers[i][2]) && near(m.cy, fingers[i][1] + fingers[i][3]);
      }),
      show(rs),
    );
    // No wait between the move and the up, so the moves may still be
    // waiting for their frame when the ups come.
    await lscHost("twoto " + fingers.map((f) => at(f[0] + 2 * f[2], f[1] + 2 * f[3])).join(" "));
    await host("twoup");
    rs = fresh();
    check(
      "a second move of both, then both up: each finger's last move, at its own position, comes before its up",
      [0, 1].every((i) => {
        const mine = onNode(rs, "pointermove", handleId).concat(onNode(rs, "pointerup", handleId)).filter((r) => r.id === idOf(i));
        const order = rs.filter((r) => r.node === handleId && r.id === idOf(i) && (r.type === "pointermove" || r.type === "pointerup")).map((r) => r.type);
        const m = mine.filter((r) => r.type === "pointermove").pop();
        return m !== undefined && near(m.cx, fingers[i][0] + 2 * fingers[i][2]) && order.length >= 2 && order[order.length - 1] === "pointerup" && order.indexOf("pointerup") === order.length - 1;
      }),
      show(rs),
    );
    // The order alone: a move and then that pointer's up, cancel or lost,
    // dispatched in one task, so no frame can run between them and the move
    // is still waiting when the end comes. The waiting move must be queued
    // first, at its own position (jsgen-runtime-pointer.js, `$uFlush` before
    // each record that is not a move); without that flush the move would
    // come at the next frame, after the end. The runtime reads these
    // dispatched events as it reads the browser's own.
    const h3 = box(handle);
    const ends = [
      ["pointerup", 71],
      ["pointercancel", 72],
      ["lostpointercapture", 73],
    ];
    const endAt = (id) => [h3.left + 10 + (id - 70) * 7, h3.top + 12];
    for (const [type, id] of ends) {
      const [mx, my] = endAt(id);
      const init = { pointerId: id, pointerType: "mouse", isPrimary: false, clientX: mx, clientY: my, bubbles: true };
      handle.dispatchEvent(new PointerEvent("pointermove", init));
      handle.dispatchEvent(new PointerEvent(type, init));
    }
    await wait();
    rs = fresh();
    check(
      "a move, then in the same task its pointer's up, cancel or lost: the waiting move comes first, at its own position, and nothing after the end",
      ends.every(([type, id]) => {
        const mine = rs.filter((r) => r.node === handleId && r.id === id);
        const [mx, my] = endAt(id);
        return mine.map((r) => r.type).join(" ") === "pointermove " + type && near(mine[0].cx, mx) && near(mine[0].cy, my) && near(mine[1].cx, mx);
      }),
      show(rs),
    );
    // `consume_context_menu`: a right press on the opted-in box has its
    // `contextmenu` default prevented, the same press on a plain box does not,
    // and the app still hears the press (a `down` with button 2).
    const menuEvents = [];
    document.addEventListener("contextmenu", (e) => menuEvents.push({ id: e.target.id, prevented: e.defaultPrevented }));
    const mb = box(byId("pmenu"));
    const pb = box(byId("pplain"));
    fresh();
    await host("rclick " + at(mb.left + 20, mb.top + 15));
    rs = fresh();
    const mine = menuEvents.filter((e) => e.id === byId("pmenu").id);
    check("a right press on a consume_context_menu element: contextmenu comes and is prevented", mine.length === 1 && mine[0].prevented === true, JSON.stringify(menuEvents));
    check("the app hears that press as a down with button 2", rs.some((r) => r.type === "pointerdown" && r.button === 2 && near(r.cx, mb.left + 20)), show(rs));
    await host("rclick " + at(pb.left + 20, pb.top + 15));
    const plain = menuEvents.filter((e) => e.id === byId("pplain").id);
    check("the same press on a plain onPointer element: contextmenu comes and is not prevented", plain.length === 1 && plain[0].prevented === false, JSON.stringify(menuEvents));
    // No right press before it (the Menu key, Shift+F10 and a touch long press
    // come so): the node's contextmenu is not prevented.
    const lastMenu = () => menuEvents[menuEvents.length - 1];
    byId("pmenu").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    check("a contextmenu with no right press before it (as the Menu key's) is not prevented", lastMenu().id === byId("pmenu").id && lastMenu().prevented === false, JSON.stringify(menuEvents));
    // Windows sends the contextmenu at release, to what is under the pointer
    // then, which may be another element: the first contextmenu after the
    // right press is prevented wherever it lands, and ends the note. Then one
    // with no press before it (the Menu key's) is not prevented.
    const pDown = (el, init) => el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "mouse", pointerId: 91, isPrimary: true, ...init }));
    const ctxPrevented = (el) => !el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    pDown(byId("pmenu"), { button: 2, buttons: 2 });
    const landedElsewhere = ctxPrevented(byId("pplain"));
    const afterwards = ctxPrevented(byId("pmenu"));
    check("a right press's contextmenu is prevented where it lands (Windows: at release, elsewhere), and only the first", landedElsewhere === true && afterwards === false, landedElsewhere + " " + afterwards);
    // A right press whose contextmenu never comes leaves no note behind: the
    // next press anywhere ends it, so a later contextmenu is not prevented.
    pDown(byId("pmenu"), { button: 2, buttons: 2 });
    pDown(byId("pplain"), { button: 0, buttons: 1 });
    check("a press elsewhere ends a right press's note: the next contextmenu is not prevented", ctxPrevented(byId("pplain")) === false, "");
    // A Ctrl+primary press asks for a menu only on a Mac (elsewhere it is a
    // plain click that brings none), so off a Mac a later contextmenu is not
    // prevented.
    pDown(byId("pmenu"), { button: 0, buttons: 1, ctrlKey: true });
    check("a Ctrl+primary press off a Mac leaves a later contextmenu (the Menu key's) unprevented", ctxPrevented(byId("pmenu")) === false, "");
    // The model takes consume_context_menu off: the listener comes off.
    const tb = box(byId("pmtog"));
    await host("press " + at(tb.left + 10, tb.top + 8));
    const before = menuEvents.length;
    await host("rclick " + at(mb.left + 20, mb.top + 15));
    check("with consume_context_menu off by the model, a right press's contextmenu is not prevented", menuEvents.length === before + 1 && lastMenu().prevented === false && model("px") === "false", JSON.stringify(menuEvents.slice(before)) + " " + how());
    await host("press " + at(tb.left + 10, tb.top + 8));
    await host("rclick " + at(mb.left + 20, mb.top + 15));
    check("and on again, it is prevented again", lastMenu().prevented === true && model("px") === "true", JSON.stringify(menuEvents.slice(before)) + " " + how());
    check("every pointer record's value has its eleven words", records.filter((r) => r.type.includes("pointer")).every((r) => r.value.split(" ").length === 11), "");
  }
  // The page sheet scene (`ui.sheet(page: true)`): one kept element that is
  // a whole-window modal at 390 by 844 and a named complementary column at
  // 1440 by 900. The host page holds a bare text node in `body` beside the
  // root and an element it marked `inert` itself. The window's width
  // reaches the model as "width 0 wide false" and "width 0 narrow false",
  // as an app's media query would give it, after the window changes.
  if (scene === "pagesheet") {
    await lscHost("viewport 390 844");
    await wait();
    const app = document.getElementById("app");
    const side = byId("pside");
    const opener = byId("pOpen");
    const draft = byId("pdraft");
    const countBtn = byId("pcount");
    const lockBtn = byId("pLock");
    const shutBtn = byId("pShut");
    const heading = byId("ph");
    const mainEl = byId("pmain");
    const act = byId("pAct");
    const autoBtn = byId("pAuto");
    const header = byId("phead");
    const read = byId("pread");
    if (side === null || draft === null) {
      check("the scene's section and its input are drawn", false, "app " + app.innerHTML.slice(0, 400));
      return lines;
    }
    const hostText = document.createTextNode("host text");
    document.body.insertBefore(hostText, app);
    const hostInert = document.createElement("div");
    hostInert.id = "hostinert";
    hostInert.setAttribute("inert", "");
    const hostBtn = document.createElement("button");
    hostBtn.textContent = "host inert";
    hostInert.append(hostBtn);
    document.body.insertBefore(hostInert, app);
    let mainClicks = 0;
    let actClicks = 0;
    mainEl.addEventListener("click", () => mainClicks++);
    act.addEventListener("click", () => actClicks++);
    const inertNow = () => [...document.querySelectorAll("[inert]")].map((e) => e.id || e.localName).sort().join(",");
    const inertBefore = inertNow();
    const isOpen = () => side.matches(":popover-open");
    const closes = () => records.filter((r) => r.type === "close").length;
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " open " + isOpen() + " closes " + closes() + " inert " + inertNow();
    const overflowBefore = getComputedStyle(doc).overflow;
    const gutterBefore = getComputedStyle(doc).scrollbarGutter;
    const centre = (el) => {
      const r = el.getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    };
    const at = (x, y) => x.toFixed(1) + " " + y.toFixed(1);
    // A point outside the sheet's box at 390: the reading column's Act
    // button, which the sheet (260 px at the window's right) leaves bare.
    const outside = () => centre(act);
    const ax = async () => {
      const raw = await lscHost("axtree");
      const j = JSON.parse(raw);
      return (j.result || j).nodes || [];
    };
    const axProp = (n, name) => {
      const p = (n.properties || []).find((q) => q.name === name);
      return p === undefined || p.value === undefined ? undefined : p.value.value;
    };
    const axVal = (x) => (x === undefined || x === null ? "" : String(x.value));
    const sideBackend = Number(await lscHost("backend lsc-app-pside"));
    const draftBackend = Number(await lscHost("backend lsc-app-pdraft"));
    // Each width change: the window first, then the view, as an app's media
    // query hears it.
    const widthTo = async (w, h, which) => {
      await lscHost("viewport " + w + " " + h);
      const to = (S.edges[String(state)] || {})["width 0 " + which + " false"];
      if (to === undefined) {
        check("the model hears the window go " + which, false, how());
        return;
      }
      const out = patch(patchOf(state, to));
      if (out !== null) check("render to " + which, false, out);
      state = to;
    };
    const open = async () => {
      await press(opener);
      await wait();
    };

    // Closed at 390.
    check("a closed page sheet is hidden, with no popover and no aria-modal", !shown(side) && !side.hasAttribute("popover") && !side.hasAttribute("aria-modal"), how());
    const kidsBefore = [app.querySelectorAll("*").length, document.body.children.length].join();

    // Criteria 1, 2, 5, 6 and 11: open at 390.
    await open();
    check("a press on the opener opens it", isOpen() && model("open") === "true", how());
    same("aria-modal, written by the membrane", side.getAttribute("aria-modal"), "true");
    same("popover, the membrane's manual", side.getAttribute("popover"), "manual");
    same("focus on open is the first tabbable, the input", active(), draft);
    check("inert on the siblings along its path", header.inert && read.inert && document.getElementById("outside").inert && document.getElementById("outside-text").inert && hostInert.inert, how());
    check("and on no ancestor", side.closest("[inert]") === null && !mainEl.inert && !app.inert && !document.body.inert && !doc.inert, how());
    check("the membrane names the host's bare text on the console", (globalThis.lscConsole || []).some((l) => l.includes("bare text in <body")), JSON.stringify(globalThis.lscConsole));
    {
      const nodes = await ax();
      const me = nodes.find((n) => n.backendDOMNodeId === sideBackend);
      check("its AX node is a dialog named Notes, modal", me !== undefined && axVal(me.role) === "dialog" && axVal(me.name) === "Notes" && axProp(me, "modal") === true, me === undefined ? "no AX node" : JSON.stringify([me.role, me.name, me.properties]));
      const live = nodes.filter((n) => !n.ignored);
      const names = live.map((n) => axVal(n.name));
      const outsideNames = ["Open notes", "Heading first", "Act", "Reading", "A long reading column.", "The page's own text, outside the root.", "outside", "host inert", "Layers"];
      const leaked = outsideNames.filter((x) => names.includes(x));
      check("the AX tree holds nothing of the page outside the dialog", leaked.length === 0, leaked.join("|"));
      check("but the host's bare text, the named gap", names.some((x) => x.includes("host text")), "");
    }
    {
      const r = side.getBoundingClientRect();
      // Its right edge is the window's less the scrollbar gutter the scroll
      // lock keeps (`scrollbar-gutter: stable`), which Chrome leaves out of
      // a fixed box (375 of 390, while `clientWidth` still says 390).
      check("its box is the window's, not the root's", r.top === 0 && Math.abs(r.bottom - innerHeight) < 1 && r.right <= innerWidth && r.right >= innerWidth - 20, JSON.stringify([r.top, r.bottom, r.right, innerHeight, doc.clientWidth, innerWidth]));
      const [cx, cy] = centre(side);
      check("a hit at its centre and at its top edge is the sheet's, not the sticky header's", inside(side, document.elementFromPoint(cx, cy)) && inside(side, document.elementFromPoint(cx, 2)), nameOf(document.elementFromPoint(cx, 2)));
    }
    same("the page's scroll is locked", getComputedStyle(doc).overflow, "hidden");
    {
      const [x, y] = outside();
      const y0 = scrollY;
      await lscHost("wheel " + at(x, y) + " 400");
      await wait();
      same("a wheel over the page does not scroll it", scrollY, y0);
    }
    same("the scrim is the popover's ::backdrop", getComputedStyle(side, "::backdrop").backgroundColor, "rgba(0, 0, 0, 0.5)");
    same("and no scrim element", [app.querySelectorAll("*").length, document.body.children.length].join(), kidsBefore);

    // Criterion 3: the trap, both ways.
    shutBtn.focus();
    await key("Tab");
    same("Tab from its last goes to its first", active(), draft);
    await key("Tab", "shift");
    same("Shift+Tab from its first goes to its last", active(), shutBtn);
    draft.focus();
    {
      const out = [];
      for (let i = 0; i < 20; i++) {
        await key("Tab");
        if (!inside(side, active())) out.push(nameOf(active()));
      }
      for (let i = 0; i < 20; i++) {
        await key("Tab", "shift");
        if (!inside(side, active())) out.push(nameOf(active()));
      }
      check("twenty Tabs and twenty Shift+Tabs stay in the sheet", out.length === 0, out.join(" "));
    }

    // Criterion 11's presses that leave it open: focus stays, and `main`
    // hears no click.
    {
      draft.focus();
      const [ox, oy] = outside();
      const [sx, sy] = centre(countBtn);
      const m0 = mainClicks;
      const a0 = actClicks;
      const c0 = closes();
      await lscHost("mousedrag " + at(ox, oy) + " " + at(sx, sy) + " 4 0");
      await wait();
      check("a press begun outside and released on the sheet leaves it open, focus in", isOpen() && active() === draft, how());
      const [dx, dy] = centre(draft);
      await lscHost("mousedrag " + at(dx, dy) + " " + at(ox, oy) + " 4 0");
      await wait();
      check("a press begun on its input and released outside leaves it open, focus in", isOpen() && active() === draft, how());
      await lscHost("rclick " + at(ox, oy));
      await wait();
      check("a right press outside leaves it open, focus in", isOpen() && active() === draft, how());
      check("and none of them reaches main's or the page's click listeners", mainClicks === m0 && actClicks === a0 && closes() === c0, [mainClicks - m0, actClicks - a0, closes() - c0].join());
    }

    // Criterion 4: `ui.dismissible(false)` set while open.
    await press(lockBtn);
    check("the view turns dismissible off while it is open", model("pnd") === "true" && isOpen(), how());
    {
      lockBtn.focus();
      const c0 = closes();
      const m0 = mainClicks;
      await key("Escape");
      check("Escape leaves it open, focus where it was", isOpen() && active() === lockBtn && closes() === c0, how());
      const [ox, oy] = outside();
      await pressAt(ox, oy);
      check("a press outside leaves it open, focus where it was, and is swallowed", isOpen() && active() === lockBtn && closes() === c0 && mainClicks === m0, how() + " main " + (mainClicks - m0));
    }
    await press(lockBtn);
    check("and on again", model("pnd") === "false" && isOpen(), how());

    // Criterion 4 and 5: Escape closes, once, focus back on the opener, and
    // everything given back.
    {
      draft.focus();
      const c0 = closes();
      await key("Escape");
      check("Escape closes it", !isOpen() && model("open") === "false" && !shown(side), how());
      same("the view hears ui.onClose once", closes() - c0, 1);
      same("focus goes back to the opener", active(), opener);
      same("the inert marks are the host's alone again", inertNow(), inertBefore);
      check("no aria-modal and no popover on it", !side.hasAttribute("aria-modal") && !side.hasAttribute("popover"), how());
      same("the page's scroll comes back", [getComputedStyle(doc).overflow, getComputedStyle(doc).scrollbarGutter].join(), [overflowBefore, gutterBefore].join());
    }

    // Criterion 11: a press that begins and ends outside closes it at its
    // click, which goes no further.
    {
      await open();
      const [ox, oy] = outside();
      const c0 = closes();
      const m0 = mainClicks;
      const a0 = actClicks;
      await pressAt(ox, oy);
      check("a press outside, over the reading column's button, closes it", !isOpen() && model("open") === "false", how());
      same("and the view hears ui.onClose once", closes() - c0, 1);
      check("its click reaches neither the button nor main", actClicks === a0 && mainClicks === m0, [actClicks - a0, mainClicks - m0].join());
      same("focus goes back to the opener", active(), opener);
    }

    // Criterion 5: the heading takes focus with `ui.autofocus()`.
    await press(autoBtn);
    await open();
    same("with ui.autofocus on its heading, focus on open is the heading", active(), heading);
    await key("Escape");
    await press(autoBtn);
    check("the heading's autofocus is off again", model("paf") === "false", how());

    // Criterion 5: an opener the page no longer draws: focus goes to
    // `ui.returnFocusTo`'s target, never to `body`.
    {
      await open();
      opener.style.setProperty("display", "none");
      await key("Escape");
      check("with its opener hidden, focus goes to ui.returnFocusTo's main", !isOpen() && active() === mainEl, how());
      opener.style.removeProperty("display");
    }

    // Criteria 7, 9, 10 and 12: across 390 → 1440 → 390, open, with text
    // typed and the counter at 3.
    await open();
    draft.focus();
    await key("a");
    await key("b");
    for (let i = 0; i < 3; i++) await press(countBtn);
    same("the counter reads 3", countBtn.textContent, "Count 3");
    draft.lscMark = 7;
    draft.focus();
    same("focus is in the input before the switch", active(), draft);
    {
      const c0 = closes();
      await widthTo(1440, 900, "wide");
      await frame();
      check("in the first frame at 1440: no aria-modal, no popover, not in the top layer", !side.hasAttribute("aria-modal") && !side.hasAttribute("popover") && !isOpen(), how());
      same("no inert but the host's", inertNow(), inertBefore);
      same("the scroll lock released", [getComputedStyle(doc).overflow, getComputedStyle(doc).scrollbarGutter].join(), [overflowBefore, gutterBefore].join());
      same("focus is still in the input", active(), draft);
      await wait();
      same("the view heard ui.onClose once for the width change", closes() - c0, 1);
      same("and its model holds it closed", model("open"), "false");
    }
    check("the input is the same node, its value kept", draft === byId("pdraft") && draft.lscMark === 7 && draft.value === "ab", JSON.stringify([draft.lscMark, draft.value]));
    same("its backendNodeId too", Number(await lscHost("backend lsc-app-pdraft")), draftBackend);
    same("the counter still reads 3", countBtn.textContent, "Count 3");
    check("the column is a complementary landmark, drawn as a column", side.getAttribute("role") === "complementary" && shown(side) && side.getBoundingClientRect().width > 0, how() + " role " + side.getAttribute("role"));
    {
      const nodes = await ax();
      const me = nodes.find((n) => n.backendDOMNodeId === sideBackend);
      check("its AX node is complementary, named Notes as at 390", me !== undefined && axVal(me.role) === "complementary" && axVal(me.name) === "Notes", me === undefined ? "no AX node" : JSON.stringify([me.role, me.name]));
      const modal = nodes.filter((n) => !n.ignored && (axVal(n.role) === "dialog" || axProp(n, "modal") === true));
      check("no AX node is a dialog or modal", modal.length === 0, JSON.stringify(modal.map((n) => [n.role, n.name])));
    }
    await key("Tab", "shift");
    same("Shift+Tab from the input leaves the column for the reading column", active(), act);
    {
      const [x, y] = centre(read);
      window.scrollTo(0, 0);
      await lscHost("wheel " + at(x, Math.min(y, 400)) + " 300");
      await wait();
      await wait();
      check("a wheel over the page scrolls it", scrollY > 0, String(scrollY));
      window.scrollTo(0, 0);
      await wait();
    }
    a11yCheck("a page sheet's column at 1440");

    // Criterion 12: back to 390 with focus in the column's input; the view
    // followed ui.onClose, so the sheet stays closed and focus does not
    // fall to `body`.
    draft.focus();
    {
      const c0 = closes();
      await widthTo(390, 844, "narrow");
      await wait();
      check("at 390 again the sheet stays closed", !isOpen() && !shown(side) && !side.hasAttribute("aria-modal") && model("open") === "false", how());
      same("no inert but the host's", inertNow(), inertBefore);
      check("focus goes to ui.returnFocusTo's main, not body", active() === mainEl, how());
      same("and no ui.onClose", closes() - c0, 0);
    }
    await open();
    check("only the opener opens it, with the draft and the counter kept", isOpen() && draft.value === "ab" && draft.lscMark === 7 && countBtn.textContent === "Count 3", how() + " " + draft.value);
    await key("Escape");
    check("Escape closes it", !isOpen(), how());

    // Criterion 11 by touch: a tap outside over the reading column's button
    // closes it and the button hears nothing; a swipe closes nothing; a
    // second tap more than 1 s later acts.
    {
      await open();
      const [ox, oy] = outside();
      await lscHost("touchdrag " + at(ox, oy + 120) + " " + at(ox, oy - 80) + " 6 120");
      await wait();
      check("a touch swipe outside closes nothing", isOpen(), how());
      const a0 = actClicks;
      const m0 = mainClicks;
      const c0 = closes();
      await lscHost("touch " + at(ox, oy));
      await wait();
      await new Promise((r) => setTimeout(r, 400));
      await wait();
      check("a tap outside closes it, once", !isOpen() && closes() - c0 === 1, how());
      check("and the tapped button and main hear nothing", actClicks === a0 && mainClicks === m0, [actClicks - a0, mainClicks - m0].join());
      await new Promise((r) => setTimeout(r, 1100));
      await lscHost("touch " + at(ox, oy));
      await wait();
      await new Promise((r) => setTimeout(r, 400));
      await wait();
      same("a second tap more than 1 s later acts", actClicks - a0, 1);
    }
  }
  if (scene === "splitpopup") {
    const spBox = byId("spBox");
    const spOwner = byId("spOwner");
    const spChild = byId("spChild");
    const spPin = byId("spPin");
    const spPop = byId("spPop");
    const spAction = byId("spAction");
    const spProgOpen = byId("spProgOpen");
    const spAfter = byId("spAfter");
    const isOpen = () => spPop.matches(":popover-open");
    const box = (el) => el.getBoundingClientRect();
    const near = (a, b) => Math.abs(a - b) <= 1.5;
    const how = () => "open=" + isOpen() + " model " + S.names[String(state)] + " focus " + nameOf(active());
    const progOpen = async () => {
      const to = (S.edges[String(state)] || {})["prog 0 spOpen false"];
      if (to === undefined) {
        check("splitpopup has programmatic open edge", false, how());
        return;
      }
      const out = patch(patchOf(state, to));
      if (out !== null) check("programmatic open patch applies", false, out);
      state = to;
      await wait();
    };
    window.scrollBy(0, box(spBox).top - 200);
    await wait();

    // 1. Open from owner: placed at aria-hidden non-focusable spPin inside spBox
    // (flips below and clamps to spBox.right), writes data-side and sends placed,
    // while focus stays on spOwner.
    spOwner.focus();
    same("focus starts on owner", active(), spOwner);
    same("marker is aria-hidden and non-focusable", spPin.getAttribute("aria-hidden") + ":" + spPin.tabIndex, "true:-1");
    const placedBefore = records.length;
    await key("Enter");
    let bx = box(spBox);
    let pin = box(spPin);
    let pop = box(spPop);
    let own = box(spOwner);
    check(
      "split popup opens at marker (flipped below inside boundary, clamped right) while focus stays on owner",
      isOpen() &&
        active() === spOwner &&
        model("open") === "true" &&
        near(pop.top, pin.bottom + 4) &&
        near(pop.right, bx.right) &&
        Math.abs(pop.top - own.top) > 10 &&
        spPop.getAttribute("data-side") === "bottom" &&
        model("bnd_side") === "bottom",
      JSON.stringify([bx.top, bx.right, pin.top, pin.bottom, pop.top, pop.right, own.top]) + " " + String(spPop.getAttribute("data-side")) + " " + how(),
    );
    check(
      "placed record reported bottom",
      records.slice(placedBefore).some((r) => r.type === "placed" && r.value === "bottom"),
      JSON.stringify(records.slice(placedBefore).filter((r) => r.type === "placed")),
    );
    a11yCheck("an open split-owner popup");

    // 2. Moving the non-focusable aria-hidden marker across a re-render re-places
    // the callout without stealing focus or dismissing.
    await key("m");
    bx = box(spBox);
    pin = box(spPin);
    pop = box(spPop);
    check(
      "moving place_at marker across re-render re-places callout above marker (clamped left) without stealing focus or dismissing",
      isOpen() &&
        active() === spOwner &&
        model("open") === "true" &&
        model("sp_pos") === "true" &&
        near(pop.bottom, pin.top - 4) &&
        near(pop.left, bx.left) &&
        spPop.getAttribute("data-side") === "top" &&
        model("bnd_side") === "top",
      JSON.stringify([bx.left, pin.top, pop.bottom, pop.left]) + " " + String(spPop.getAttribute("data-side")) + " " + how(),
    );

    // 3. Focus containment and focus-leave dismiss belong to spOwner.
    spChild.focus();
    await wait();
    check("focus moving to a child inside owner keeps split popup open", isOpen() && active() === spChild, how());
    spAction.focus();
    await wait();
    check("focus moving into popup keeps split popup open", isOpen() && active() === spAction, how());
    spChild.focus();
    await wait();
    check("focus returning from popup to child inside owner keeps split popup open", isOpen() && active() === spChild, how());
    spAfter.focus();
    await wait();
    check("focus leaving owner for outside button dismisses split popup", !isOpen() && active() === spAfter && model("open") === "false", how());

    // 4a. User open from child inside owner, focus moves into popup, Escape returns to child.
    await press(spChild);
    check("pressing child inside owner opens split popup", isOpen() && active() === spChild, how());
    spAction.focus();
    await wait();
    await key("Escape");
    check("Escape from popup returns focus to usable child inside owner", !isOpen() && active() === spChild && model("open") === "false", how());

    // 4a2. Native Tab from last focusable item inside split popup closes it and advances outside owner.
    await press(spChild);
    check("re-opened split popup from child before Tab check", isOpen() && active() === spChild, how());
    spAction.focus();
    await wait();
    await key("Tab");
    check("native Tab from split popup closes it and advances outside owner", !isOpen() && active() === spProgOpen && model("open") === "false", how());

    // 4b. Programmatic open with focus on document.body: Escape closes and returns focus to spOwner.
    document.activeElement.blur();
    same("focus blurred to body before programmatic open", active(), document.body);
    await progOpen();
    check("programmatic open shows split popup placed at marker", isOpen() && model("open") === "true", how());
    await key("Escape");
    check("Escape after programmatic open from body returns focus to owner", !isOpen() && active() === spOwner && model("open") === "false", how());

    // 4c. Programmatic open from outside button: Escape closes and returns focus to spOwner.
    await press(spProgOpen);
    check("programmatic open via outside button shows split popup", isOpen() && active() === spProgOpen && model("open") === "true", how());
    await key("Escape");
    check("Escape after programmatic open from outside button returns focus to owner", !isOpen() && active() === spOwner && model("open") === "false", how());

    // 5. Missing place_at or missing owner while open closes and reports cleanly.
    const popNodeId = $mInfo(spPop).id;
    await progOpen();
    check("re-opened for missing place_at check", isOpen(), how());
    const missPin = patch([["attr", popNodeId, 0, 0, "popupof", "spOwner center 4 top @spBox ^noSuchPin"]]);
    same("missing place_at closes popup and reports problem", missPin, 'a popover\'s anchor "noSuchPin" is not in the view, so it closed');
    check("popup is closed after missing place_at", !isOpen(), how());
    same("restore valid popupof and re-open for missing owner check", patch([["attr", popNodeId, 0, 0, "popupof", "spOwner center 4 top @spBox ^spPin"], ["showPopover", popNodeId, 0, 0, "", ""]]), null);
    check("re-opened for missing owner check", isOpen(), how());
    const missOwner = patch([["attr", popNodeId, 0, 0, "popupof", "noSuchOwner center 4 top @spBox ^spPin"]]);
    same("missing owner closes popup and reports problem", missOwner, 'a popover\'s anchor "noSuchOwner" is not in the view, so it closed');
    check("popup is closed after missing owner", !isOpen(), how());
    same("restore valid popupof after missing checks", patch([["attr", popNodeId, 0, 0, "popupof", "spOwner center 4 top @spBox ^spPin"]]), null);

    // 6. Programmatic open while focus is on outside spProgOpen: view close
    // without focus entering the popup keeps focus on spProgOpen, while view
    // close after focus enters spAction returns focus to spOwner.
    spProgOpen.focus();
    await wait();
    same("reopen split popup while focus is on outside button", patch([["showPopover", popNodeId, 0, 0, "", ""]]), null);
    await wait();
    check("split popup opens while keeping focus on outside button", isOpen() && active() === spProgOpen, how());
    same("view close split popup while focus stayed outside", patch([["hidePopover", popNodeId, 0, 0, "", ""]]), null);
    await wait();
    check("view close split popup while outside keeps focus on outside button", !isOpen() && active() === spProgOpen, how());

    spProgOpen.focus();
    await wait();
    same("reopen split popup before focus enters popup", patch([["showPopover", popNodeId, 0, 0, "", ""]]), null);
    await wait();
    spAction.focus();
    await wait();
    check("focus moved into split popup", isOpen() && active() === spAction, how());
    same("view close split popup after focus entered", patch([["hidePopover", popNodeId, 0, 0, "", ""]]), null);
    await wait();
    check("view close split popup after focus entered returns focus to owner", !isOpen() && active() === spOwner, how());
  }
  // A contained sheet that locks the page's scroll (`ui.sheet(lock_scroll:
  // true)`): it holds the modal scroll lock
  // (`$mLock`) while it is open, and is otherwise a contained sheet; the
  // lock comes and goes in place as the view changes the flag; every close
  // gives it back; and the caller's own `overflow` and `scrollbar-gutter`
  // keep their geometry and come back exactly. Each layer's lock counts
  // with the others'. The last part patches the page by hand, so the model
  // no longer follows it.
  if (scene === "lockscroll") {
    const opener = byId("lsOpen");
    const dlgOpen = byId("lsDlgOpen");
    const pageOpen = byId("lsPageOpen");
    const frameEl = byId("lsFrame");
    const beside = byId("lsOther");
    const sheet = byId("lsSheet");
    const lockBtn = byId("lsLock");
    const shutBtn = byId("lsShut");
    const pgBtn = byId("lsPg");
    const dlg = byId("lsDlg");
    const dlgShut = byId("lsDlgShut");
    const pageSheet = byId("lsPage");
    const inOpen = byId("lsInOpen");
    const pageShut = byId("lsPageShut");
    const inFrame = byId("lsInFrame");
    const inBeside = byId("lsInOther");
    const inner = byId("lsIn");
    const inLock = byId("lsInLock");
    const tall = document.querySelector(".tall");
    const closes = () => records.filter((r) => r.type === "close").length;
    const inline = (name) => doc.style.getPropertyValue(name) + "|" + doc.style.getPropertyPriority(name);
    // The computed overflow, the inline overflow and gutter with their
    // priorities, and the island's lock count.
    const lockState = () => [getComputedStyle(doc).overflow, inline("overflow"), inline("scrollbar-gutter"), $mLocks].join(" ");
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " lock " + lockState() + " closes " + closes();
    const locked = (n) => "hidden hidden|important stable|important " + n;
    const width = () => document.body.getBoundingClientRect().width;
    // The model's own render for a click on `el`, with no click: the view
    // changing by itself, as an app's timer or reply changes it.
    const fire = async (el) => {
      const to = (S.edges[String(state)] || {})["click " + $mInfo(el).id + "  false"];
      if (to === undefined) {
        check("the model has a render for " + nameOf(el), false, how());
        return;
      }
      const out = patch(patchOf(state, to));
      if (out !== null) check("render " + state + ">" + to, false, out);
      state = to;
      await wait();
    };
    const ax = async () => {
      const raw = await lscHost("axtree");
      const j = JSON.parse(raw);
      return (j.result || j).nodes || [];
    };
    const axProp = (n, name) => {
      const p = (n.properties || []).find((q) => q.name === name);
      return p === undefined || p.value === undefined ? undefined : p.value.value;
    };
    const axVal = (x) => (x === undefined || x === null ? "" : String(x.value));
    const scrolls = innerWidth > doc.clientWidth;
    check("the page shows a classic scrollbar, whose width the lock must keep", scrolls, innerWidth + " " + doc.clientWidth);
    const before = lockState();
    same("nothing is locked before a sheet opens", before, "visible | | 0");
    const w0 = width();

    // Open: the lock, and nothing else of a modal.
    await press(opener);
    check("a click opens the lock sheet, focus inside it", shown(sheet) && model("lso") === "true" && inside(sheet, active()), how());
    same("an open lock sheet locks the page's scroll, gutter kept before the overflow hides", lockState(), locked(1));
    same("and the body keeps its width", width(), w0);
    {
      const b = byId("lsOpen").getBoundingClientRect();
      const y0 = scrollY;
      await lscHost("wheel " + (b.left + b.width / 2).toFixed(1) + " " + (b.top + b.height / 2).toFixed(1) + " 400");
      await wait();
      same("a wheel over the page does not scroll it", scrollY, y0);
    }
    check("the rest of its frame alone is inert", beside.inert && !sheet.inert && !frameEl.inert && frameEl.closest("[inert]") === null && !opener.inert && !dlgOpen.inert, [beside.inert, sheet.inert, frameEl.inert, opener.inert].join());
    check("it is not in the top layer", !sheet.hasAttribute("popover") && !sheet.matches(":popover-open") && !sheet.matches(":modal") && document.querySelectorAll(":popover-open, :modal").length === 0, how());
    check("and has no aria-modal", !sheet.hasAttribute("aria-modal"), sheet.getAttribute("aria-modal"));
    {
      const backend = Number(await lscHost("backend lsc-app-lsSheet"));
      const nodes = await ax();
      const me = nodes.find((n) => n.backendDOMNodeId === backend);
      check("its AX node is a dialog named Lock sheet, not modal", me !== undefined && axVal(me.role) === "dialog" && axVal(me.name) === "Lock sheet" && axProp(me, "modal") !== true, me === undefined ? "no AX node" : JSON.stringify([me.role, me.name, me.properties]));
      const names = nodes.filter((n) => !n.ignored).map((n) => axVal(n.name));
      check("the page outside its frame stays in the AX tree", names.includes("Open modal") && names.includes("Open page sheet"), names.join("|"));
    }
    a11yCheck("an open lock sheet");

    // The flag changed while open: the lock goes and comes in place, the
    // sheet stays open with no close, and focus stays where it is.
    {
      const c0 = closes();
      shutBtn.focus();
      await fire(lockBtn);
      same("the view turns lock_scroll off while it is open: the lock goes", lockState(), before);
      check("the sheet stays open, contained, with no close and focus where it was", shown(sheet) && model("lso") === "true" && model("lsl") === "false" && beside.inert && closes() === c0 && active() === shutBtn, how());
      await fire(lockBtn);
      same("and on again: the lock comes back", lockState(), locked(1));
      check("still open, with no close and focus where it was", shown(sheet) && closes() === c0 && active() === shutBtn, how());
      lockBtn.focus();
      await key("Enter");
      same("its own button turns it off", [model("lsl"), lockState()].join(), "false," + before);
      await key("Enter");
      same("and on", [model("lsl"), lockState()].join(), "true," + locked(1));
      check("open throughout, focus on the button, no close", shown(sheet) && active() === lockBtn && closes() === c0, how());
      same("the body keeps its width throughout", width(), w0);
    }

    // Every close gives it back: Escape, the scrim, the view's close.
    await key("Escape");
    check("Escape closes it, focus back on its opener", !shown(sheet) && model("lso") === "false" && active() === opener, how());
    same("and gives the lock back, as the page had it", lockState(), before);
    await press(opener);
    same("open again: locked", lockState(), locked(1));
    {
      const s = sheet.getBoundingClientRect();
      await pressAt(s.left + 6, s.top + 6);
    }
    check("a press on its scrim closes it", !shown(sheet) && model("lso") === "false", how());
    same("and gives the lock back", lockState(), before);
    await press(opener);
    await press(shutBtn);
    check("its Close button closes it", !shown(sheet) && model("lso") === "false", how());
    same("and gives the lock back", lockState(), before);

    // Default off: a contained sheet as it was, which never locks; on while
    // open takes it there and then.
    await fire(lockBtn);
    await press(opener);
    check("a sheet without lock_scroll opens contained", shown(sheet) && model("lsl") === "false" && beside.inert, how());
    same("and leaves the page's scroll alone", lockState(), before);
    await fire(lockBtn);
    same("lock_scroll set while it is open locks", lockState(), locked(1));
    await key("Escape");
    same("and its close gives it back", lockState(), before);

    // With a modal, both close orders, on one island.
    await press(opener);
    await press(dlgOpen);
    check("a modal opens over the lock sheet", dlg.open && dlg.matches(":modal") && shown(sheet), how());
    same("two locks, one page lock", lockState(), locked(2));
    await key("Escape");
    check("Escape closes the modal first", !dlg.open && shown(sheet), how());
    same("the sheet still holds the lock", lockState(), locked(1));
    await key("Escape");
    same("and its close gives it back", lockState(), before);
    await press(opener);
    await press(dlgOpen);
    await fire(shutBtn);
    check("the view closes the sheet under the modal", !shown(sheet) && dlg.open, how());
    same("the modal still holds the lock", lockState(), locked(1));
    await press(dlgShut);
    check("the modal's Close closes it", !dlg.open, how());
    same("and gives the lock back", lockState(), before);

    // Inside a page sheet, on one island. A contained sheet beside an open
    // page sheet is refused, so here the inner one closes first, or both at
    // once; dom_islands has the page sheet closing first, across islands.
    await press(pageOpen);
    check("the page sheet opens", pageSheet.matches(":popover-open"), how());
    same("and locks", lockState(), locked(1));
    await press(inOpen);
    check("the lock sheet in it opens, its own frame alone inert", shown(inner) && inBeside.inert && !inOpen.inert && !pageShut.inert && !inner.hasAttribute("popover") && !inner.hasAttribute("aria-modal"), how());
    same("two locks, one page lock", lockState(), locked(2));
    await press(inLock);
    same("its flag off while open: the page sheet's lock alone", lockState(), locked(1));
    check("still open, focus on its button", shown(inner) && active() === inLock, how());
    await press(inLock);
    same("and on again", lockState(), locked(2));
    await key("Escape");
    check("Escape closes the inner sheet first", !shown(inner) && pageSheet.matches(":popover-open"), how());
    same("the page sheet still holds the lock", lockState(), locked(1));
    await key("Escape");
    check("and then the page sheet", !pageSheet.matches(":popover-open"), how());
    same("which gives the lock back", lockState(), before);
    await press(pageOpen);
    await press(inOpen);
    await fire(pageShut);
    check("the view closes the page sheet and the sheet in it together", !pageSheet.matches(":popover-open") && !shown(inner), how());
    same("both locks given back", lockState(), before);

    // A view that draws the sheet as a page sheet at one width and as a lock
    // sheet at another (`page:` switched, `lock_scroll: true` throughout),
    // switched while it is open, each way: one lock, never two or none while
    // it is open, and none once it is closed. The switch is the view's own
    // render (`fire`), as a resize makes it, not a press: no pointer lands
    // on the page.
    await press(opener);
    same("a lock sheet before the switch: one lock", lockState(), locked(1));
    {
      const c0 = closes();
      await fire(pgBtn);
      check("made a page sheet while open, it is open as one", model("lspg") === "true" && model("lso") === "true" && sheet.matches(":popover-open"), how());
      same("one lock, the page sheet's", lockState(), locked(1));
      same("and no close", closes() - c0, 0);
    }
    {
      const c0 = closes();
      await fire(pgBtn);
      check("made a lock sheet again while open, it closes and the view hears it", model("lspg") === "false" && model("lso") === "false" && !shown(sheet) && !sheet.matches(":popover-open"), how());
      same("ui.onClose once, as at a page sheet's width switch", closes() - c0, 1);
      same("and the lock is given back", lockState(), before);
    }
    await press(opener);
    check("opened again, a lock sheet, contained", shown(sheet) && !sheet.matches(":popover-open") && beside.inert, how());
    same("one lock", lockState(), locked(1));
    await key("Escape");
    same("and its close gives it back", lockState(), before);

    // The page's own geometry: no gutter where the page shows no classic
    // scrollbar, and the caller's own values kept and put back exactly.
    const round = async (what, want, after) => {
      const w = width();
      await press(opener);
      same(what + ": locked", lockState(), want);
      same(what + ": the body keeps its width", width(), w);
      await key("Escape");
      same(what + ": put back exactly", lockState(), after);
    };
    doc.style.setProperty("scrollbar-width", "none");
    check("with scrollbar-width none the page shows no scrollbar", innerWidth === doc.clientWidth, innerWidth + " " + doc.clientWidth);
    await round("hidden scrollbars", "hidden hidden|important | 1", before);
    doc.style.removeProperty("scrollbar-width");
    tall.style.setProperty("display", "none");
    check("a short page shows no scrollbar", innerWidth === doc.clientWidth, innerWidth + " " + doc.clientWidth);
    await round("a short page", "hidden hidden|important | 1", before);
    tall.style.removeProperty("display");
    doc.style.setProperty("scrollbar-gutter", "stable");
    await round("the caller's stable gutter", "hidden hidden|important stable| 1", "visible | stable| 0");
    doc.style.setProperty("scrollbar-gutter", "stable both-edges");
    await round("the caller's stable both-edges gutter", "hidden hidden|important stable both-edges| 1", "visible | stable both-edges| 0");
    doc.style.setProperty("scrollbar-gutter", "stable", "important");
    await round("the caller's stable !important gutter", "hidden hidden|important stable|important 1", "visible | stable|important 0");
    doc.style.setProperty("scrollbar-gutter", "auto", "important");
    await round("the caller's auto !important gutter", locked(1), "visible | auto|important 0");
    doc.style.removeProperty("scrollbar-gutter");
    doc.style.setProperty("overflow", "auto", "important");
    await round("the caller's overflow !important", locked(1), "auto auto|important | 0");
    doc.style.setProperty("overflow", "scroll");
    await round("the caller's overflow", locked(1), "scroll scroll| | 0");
    doc.style.removeProperty("overflow");
    same("the page as it was", lockState(), before);

    // By hand from here (the model no longer follows): a clear, a change in
    // place, a removed node and a removed ancestor, each giving it back. No
    // `wait`, whose records would go through the model.
    {
      await press(pageOpen);
      await press(inOpen);
      same("the page sheet and the sheet in it: two locks", lockState(), locked(2));
      same("the inner sheet's frame removed", patch([["remove", $mInfo(inFrame).id, 0, 0, "", ""]]), null);
      await frame();
      same("a removed ancestor gives its open sheet's lock back", lockState(), locked(1));
      same("the page sheet removed", patch([["remove", $mInfo(pageSheet).id, 0, 0, "", ""]]), null);
      await frame();
      same("a removed page sheet gives its lock back", lockState(), before);
      const id = $mInfo(sheet).id;
      same("the lock sheet opened", patch([["showSheet", id, 0, 0, "", ""]]), null);
      await frame();
      same("locked", lockState(), locked(1));
      same("its sheet attribute cleared", patch([["clear", id, 0, 0, "sheet", ""]]), null);
      await frame();
      same("a cleared sheet gives the lock back", lockState(), before);
      same("a lock sheet again, opened", patch([["attr", id, 0, 0, "sheet", "lock"], ["showSheet", id, 0, 0, "", ""]]), null);
      await frame();
      same("locked again", lockState(), locked(1));
      same("its value made plain", patch([["attr", id, 0, 0, "sheet", ""]]), null);
      await frame();
      check("in place: unlocked, still open", lockState() === before && shown(sheet), how());
      same("and lock again", patch([["attr", id, 0, 0, "sheet", "lock"]]), null);
      await frame();
      check("in place: locked, still open", lockState() === locked(1) && shown(sheet), how());
      same("the lock sheet removed", patch([["remove", id, 0, 0, "", ""]]), null);
      await frame();
      same("a removed sheet gives the lock back", lockState(), before);
      {
        const out = patch([["attr", $mInfo(frameEl).id, 0, 0, "sheet", "locked"]]);
        check("a sheet value it does not know is refused", out !== null && String(out).includes("sheet takes no value but page or lock"), out);
      }
    }
  }
  // A kept action/draft bar that drops from an open manual popover into normal
  // inline flow: DOM identity and focus inside the bar stay intact,
  // while normal close (`ui.open(false)` keeping `popover="manual"`) still
  // gives focus back to the opener and removing the whole element cleans up
  // the layer stack.
  if (scene === "manualdrop") {
    const fallback = variant === "fallback";
    if (!fallback) {
      await lscHost("viewport 390 844");
      await wait();
    }
    const bar = byId("mdBar");
    const opener = byId("mdOpen");
    const act = byId("mdAct");
    const draft = byId("mdDraft");
    const closeBtn = byId("mdClose");
    const isOpen = () => (fallback ? !bar.hasAttribute("hidden") && shown(bar) : bar.matches(":popover-open"));
    const how = () => "model " + S.names[String(state)] + " focus " + nameOf(active()) + " open " + isOpen() + " popover " + JSON.stringify(bar.getAttribute("popover")) + " stack " + $mStack.n;
    const prog = (msg) => {
      const to = (S.edges[String(state)] || {})["prog 0 " + msg + " false"];
      if (to === undefined) {
        check("edge prog " + msg + " exists", false, how());
        return;
      }
      const out = patch(patchOf(state, to));
      if (out !== null) check("render prog " + msg, false, out);
      state = to;
    };
    const tap = async (el) => {
      el.scrollIntoView({ block: "nearest" });
      await wait();
      await press(el);
    };
    const barBackend = fallback ? 0 : Number(await lscHost("backend lsc-app-mdBar"));
    const draftBackend = fallback ? 0 : Number(await lscHost("backend lsc-app-mdDraft"));
    bar.lscMark = 42;
    draft.lscMark = 99;

    // 1. Open manual popover from opener button, focus input inside, type text,
    //    then drop `popover` + `open` to return to normal inline flow.
    await tap(opener);
    check("manual popover opens from opener, focus stays on opener", isOpen() && model("md") === "pop" && active() === opener && $mStack.n === 1, how());
    if (!fallback) same("popover=\"manual\" while open", bar.getAttribute("popover"), "manual");
    draft.focus();
    await key("h");
    await key("i");
    check("focus is in the draft input with typed text", active() === draft && draft.value === "hi", how() + " val " + JSON.stringify(draft.value));
    if (!fallback) await lscHost("viewport 1024 844");
    prog("mdInline");
    check("immediately on drop to inline: same DOM node, no popover attr, focus stays in draft", bar === byId("mdBar") && bar.lscMark === 42 && draft === byId("mdDraft") && draft.lscMark === 99 && !bar.hasAttribute("popover") && !bar.hasAttribute("hidden") && shown(bar) && active() === draft && $mStack.n === 0, how());
    if (!fallback) check("immediately on drop: no longer :popover-open", !bar.matches(":popover-open"), how());
    await frame();
    await wait();
    check("after frames on inline drop: focus still in draft, typed text kept, stack empty", active() === draft && draft.value === "hi" && !bar.hasAttribute("popover") && shown(bar) && $mStack.n === 0, how() + " val " + JSON.stringify(draft.value));
    if (!fallback) {
      same("bar keeps its backendNodeId", Number(await lscHost("backend lsc-app-mdBar")), barBackend);
      same("draft keeps its backendNodeId", Number(await lscHost("backend lsc-app-mdDraft")), draftBackend);
      a11yCheck("a manual popover dropped to inline flow");
    }

    // 2. Focus a button inside inline bar, re-promote to open manual popover,
    //    then drop back to inline again.
    act.focus();
    same("focus is on action button in inline bar", active(), act);
    if (!fallback) await lscHost("viewport 390 844");
    prog("mdPop");
    await frame();
    check("re-promoting inline bar to open manual popover keeps DOM node and opens it", bar === byId("mdBar") && bar.lscMark === 42 && isOpen() && $mStack.n === 1, how());
    check("re-promoting inline bar to open manual popover keeps focus on action button", active() === act, how());
    if (!fallback) await lscHost("viewport 1024 844");
    prog("mdInline");
    check("immediately on second inline drop: focus stays on action button", active() === act && !bar.hasAttribute("popover") && shown(bar) && $mStack.n === 0, how());
    await frame();
    await wait();
    check("after frames on second inline drop: focus still on action button", active() === act && !bar.hasAttribute("popover") && shown(bar) && $mStack.n === 0, how());

    // 3. Normal close (keeping `popover="manual"`, setting `ui.open(false)`):
    //    focus inside the popover STILL returns to the opener.
    if (!fallback) await lscHost("viewport 390 844");
    await tap(opener);
    check("opened again from opener for normal close", isOpen() && active() === opener && $mStack.n === 1, how());
    await tap(closeBtn);
    check("normal close keeps popover and returns focus to opener", !isOpen() && model("md") === "closed" && active() === opener && $mStack.n === 0, how());
    if (!fallback) same("normal close keeps popover=\"manual\"", bar.getAttribute("popover"), "manual");

    // 4. Dropping `popover` (or `sheet`) while simultaneously adding `hidden`
    //    preserves the view's `hidden` attribute and still gives focus back to
    //    the opener rather than dropping to body; transitioning from `hidden`
    //    to a closed layer whose `hidden` the membrane owns keeps it hidden
    //    (native and fallback mode).
    prog("mdHidden");
    check("closed manual popover dropped into hidden stays hidden", !bar.hasAttribute("popover") && bar.hasAttribute("hidden") && !shown(bar) && $mStack.n === 0, how());
    prog("mdUnowned");
    check("hidden to unowned closed popover stays hidden in fallback and closed in native", (fallback ? bar.hasAttribute("hidden") && !shown(bar) : !bar.hasAttribute("hidden") && bar.getAttribute("popover") === "auto" && !bar.matches(":popover-open")) && $mStack.n === 0, how());
    prog("mdHidden");
    check("unowned closed popover dropped into hidden stays hidden", !bar.hasAttribute("popover") && bar.hasAttribute("hidden") && !shown(bar) && $mStack.n === 0, how());
    prog("mdClosed");
    check("hidden to closed manual popover stays hidden in fallback and closed in native", (fallback ? bar.hasAttribute("hidden") : !bar.hasAttribute("hidden") && !bar.matches(":popover-open")) && !shown(bar) && $mStack.n === 0, how());
    prog("mdHidden");
    prog("mdInline");
    check("clearing hidden after drop shows bar inline again", !bar.hasAttribute("hidden") && shown(bar) && $mStack.n === 0, how());
    await tap(opener);
    act.focus();
    same("focus on action button before hidden drop", active(), act);
    prog("mdHidden");
    await frame();
    await wait();
    check("dropping popover into hidden removes popover, sets hidden, and returns focus to opener", !bar.hasAttribute("popover") && bar.hasAttribute("hidden") && !shown(bar) && active() === opener && $mStack.n === 0, how());
    prog("mdSheet");
    check("hidden to open sheet opens sheet and clears hidden", !bar.hasAttribute("hidden") && shown(bar) && $mStack.n === 1, how());
    prog("mdHidden");
    await frame();
    await wait();
    check("dropping open sheet into hidden preserves hidden and clears inert", bar.hasAttribute("hidden") && !shown(bar) && !opener.hasAttribute("inert") && $mStack.n === 0, how());

    // 5. Removing the whole open manual popover element from the DOM cleans up
    //    the layer stack cleanly with no stale entries (by hand from here).
    await tap(opener);
    check("opened before whole-element removal", isOpen() && $mStack.n === 1, how());
    act.focus();
    same("removing open manual popover element succeeds", patch([["remove", $mInfo(bar).id, 0, 0, "", ""]]), null);
    await frame();
    check("removed open manual popover leaves DOM and stack cleanly", byId("mdBar") === null && $mStack.n === 0, "el " + byId("mdBar") + " stack " + $mStack.n);
  }
  return lines;
})().then(
  (lines) => lscHost("done " + lscHex(lines.concat(lscTaken.map((r) => "record " + r)).join("\n"))),
  (e) => lscHost("done " + lscHex("driver: FAIL " + (e && e.stack ? e.stack : String(e)))),
);
