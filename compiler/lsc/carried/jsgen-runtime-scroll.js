// ---------------------------------------------------------------------
// The scroll runtime: the membrane's part that runs lsc/ui's scroll seam,
// `ui.scrolled` (`on_scroll:`), `ui.anchorEnd` (`anchor_end:`) and
// `ui.scrollTo` / `ui.jumpToEnd` (`scroll_to:`). A page build carries this
// file after jsgen-runtime-dom.js only when the page's code makes one of
// them, or a `ui.LengthOf` or `ui.Landed` (js.lsc's `jsLazyPageRuntimes()`,
// parts `"scroll"` and `"observe"`; node_build.lsc), so a page with none of those ships
// none of it. It is the membrane's code, under the
// membrane's sink rules (tests/dom_membrane.rs), and reaches the membrane
// only through `$sRun`, which jsgen-runtime-dom.js declares null and the
// last statement here sets: with it null, the membrane refuses a patch that
// listens for one of the five events (`scroll`, `lsc-anchor`, `lsc-scroll`,
// `lsc-length`, `lsc-landed`).
//
// An element's own scroll, once a frame (`scroll`); an end anchor
// (`lsc-anchor`): while the element is within its threshold of the end it
// follows what lands in it or grows in it, above the threshold it holds still and counts
// the elements that land as its own children (not inside a turn, nor moved within it), and each change of that pair is one record,
// "<pinned 0|1>,<count>"; and a scroll the view asks for (`lsc-scroll`),
// "<x|y|end> <px> <s|i> <request>", which runs once in the frame after the
// listen arrives, again for each new request. Reduced motion makes a
// smooth scroll instant.
// `ui.scrollToChild` and `ui.onChildAt` (`lsc-scroll` with a child spec,
// `lsc-childat`) are run by jsgen-runtime-child.js, which a page carries
// after this file only when its code makes one; this file hands them to `$sKd`.
//
// `lsc-length` and `lsc-landed` (lib/ui's `ui.lengthOf` and `ui.landed`) are
// run by jsgen-runtime-observe.js, which a page carries after this file only
// when its code makes one; this file hands them to `$sObs`.
const $sScrollTo = $mMethod($domElementProto, "scrollTo");
const $sGetTop = $mGetter($domElementProto, "scrollTop");
const $sGetLeft = $mGetter($domElementProto, "scrollLeft");
const $sGetWidth = $mGetter($domElementProto, "scrollWidth");
const $sGetHeight = $mGetter($domElementProto, "scrollHeight");
const $sGetClientWidth = $mGetter($domElementProto, "clientWidth");
const $sGetClientHeight = $mGetter($domElementProto, "clientHeight");
const $sMO = typeof globalThis.MutationObserver === "function" ? globalThis.MutationObserver : null;
const $sMOP = $mProto("MutationObserver");
const $sObserve = $mMethod($sMOP, "observe");
const $sDisconnect = $mMethod($sMOP, "disconnect");
const $sRecordP = $mProto("MutationRecord");
const $sAdded = $mGetter($sRecordP, "addedNodes");
const $sRemoved = $mGetter($sRecordP, "removedNodes");
const $sTargetOf = $mGetter($sRecordP, "target");
const $sNodeType = $mGetter($mProto("Node"), "nodeType");
const $sObserveOptions = { __proto__: null, childList: true, characterData: true, subtree: true };
const $sPassive = { __proto__: null, passive: true };
// The observe runtime (jsgen-runtime-observe.js), which sets this when a page
// carries it: the reports `lsc-length` and `lsc-landed`.
let $sObs = null;
// The child runtime (jsgen-runtime-child.js), which sets this when a page
// carries it: `ui.scrollToChild` and `ui.onChildAt`.
let $sKd = null;
// The scrollers with a listen, by id.
const $sNodes = $mMap();

function $sState(info) {
  let st = $mGet($sNodes, info.id);
  if (st !== undefined) return st;
  st = {
    __proto__: null,
    info,
    // Whether the element's scroll is sent; its anchor's threshold or -1;
    // the observer of what lands in it; the scroll the view asked for.
    scroll: false,
    anchor: -1,
    mo: null,
    go: null,
    watching: false,
    // A frame is asked for; the element scrolled since the last frame.
    pend: false,
    moved: false,
    // The anchor's state, and what was last sent for it.
    pinned: true,
    count: 0,
    sentP: true,
    sentC: 0,
    // The first frame opens at the end unless the view scrolled first; the
    // frames a jump to the end may still take.
    init: true,
    touched: false,
    jump: 0,
    last: 0,
    still: 0,
    on: null,
    // The child runtime's state (jsgen-runtime-child.js), made by it when asked.
    kd: null,
  };
  st.on = () => {
    st.moved = true;
    if (st.kd !== null) $sKd.moved(st);
    $sSchedule(st);
  };
  $mPut($sNodes, info.id, st);
  return st;
}

function $sReduced() {
  if ($mMatchMedia === null || $mMediaMatches === undefined) return false;
  return $apply($mMediaMatches, $apply($mMatchMedia, $mGlobal, ["(prefers-reduced-motion: reduce)"]), []);
}

function $sMetrics(n) {
  return (
    ($apply($sGetLeft, n, []) | 0) + "," + ($apply($sGetTop, n, []) | 0) + "," +
    ($apply($sGetWidth, n, []) | 0) + "," + ($apply($sGetHeight, n, []) | 0) + "," +
    ($apply($sGetClientWidth, n, []) | 0) + "," + ($apply($sGetClientHeight, n, []) | 0)
  );
}

function $sToEnd(n) {
  $apply($sScrollTo, n, [{ __proto__: null, top: $apply($sGetHeight, n, []), behavior: "instant" }]);
}

function $sSchedule(st) {
  if (st.pend) return;
  st.pend = true;
  if ($mFrame === null) $sFrame(st);
  else $apply($mFrame, $mGlobal, [() => $sFrame(st)]);
}

// A spec, "<x|y|end> <px> <s|i> <request>", as lib/ui writes it, or null.
function $sSpec(value) {
  const parts = $mList();
  $mEachWord(value, (w) => {
    $mAdd(parts, w);
    return true;
  });
  if (parts.n === 6) return $sKd === null ? null : $sKd.spec(parts);
  if (parts.n !== 4) return null;
  const axis = $mGet(parts.m, 0);
  const px = $mGet(parts.m, 1);
  const how = $mGet(parts.m, 2);
  if (axis !== "x" && axis !== "y" && axis !== "end") return null;
  if (!$mWhole(px, 0, 1000000) || !$mWhole($mGet(parts.m, 3), 0, 1000000)) return null;
  if (how !== "s" && how !== "i") return null;
  return { __proto__: null, axis, px: $Number(px), smooth: how === "s" };
}

// Lets go of a held child alignment (`which` "kid") or listener ("cat"), or both.
function $sOff(st, which) {
  if (st.kd !== null) $sKd.drop(st, which);
}

function $sRun1(st) {
  const g = st.go;
  st.go = null;
  if (g.child === true) {
    $sKd.kid(st, g);
    return;
  }
  $sOff(st, "kid");
  const n = st.info.node;
  const opts = { __proto__: null, behavior: g.smooth && !$sReduced() ? "smooth" : "instant" };
  if (g.axis === "x") opts.left = g.px;
  else opts.top = g.axis === "end" ? $apply($sGetHeight, n, []) : g.px;
  $apply($sScrollTo, n, [opts]);
  st.touched = true;
  // A jump to the end pins an anchored scroller and clears its count; a
  // smooth one is held pinned while it travels toward the end, for at most 120 frames (see $sAnchorStep).
  if (g.axis === "end" && st.anchor >= 0) {
    st.pinned = true;
    st.count = 0;
    st.jump = 120;
    st.last = $apply($sGetTop, n, []);
    st.still = 0;
  }
}

function $sAnchorStep(st) {
  const n = st.info.node;
  if (st.init) {
    st.init = false;
    if (!st.touched) $sToEnd(n);
  }
  const dist = $apply($sGetHeight, n, []) - $apply($sGetTop, n, []) - $apply($sGetClientHeight, n, []);
  let pinned = dist <= st.anchor;
  if (st.jump > 0) {
    // Held pinned only while the jump travels toward the end: it ends when
    // the end is reached, when the scroll moves back (the reader scrolled
    // away) or stalls, or after 120 frames, and then the pin is the real
    // distance, on that same frame.
    const top = $apply($sGetTop, n, []);
    st.jump--;
    if (top < st.last - 1) st.jump = 0;
    else if (top === st.last) st.still++;
    else st.still = 0;
    st.last = top;
    if (pinned || st.still > 8) st.jump = 0;
    else if (st.jump > 0) pinned = true;
  }
  st.pinned = pinned;
  if (pinned) st.count = 0;
  if (pinned !== st.sentP || st.count !== st.sentC) {
    st.sentP = pinned;
    st.sentC = st.count;
    $mEnqueue("lsc-anchor", st.info, (pinned ? "1," : "0,") + st.count, false, "", null, 0, "");
  }
  if (st.jump > 0) $sSchedule(st);
}

function $sFrame(st) {
  st.pend = false;
  const info = st.info;
  if (info.dead) $sSweep();
  if (info.dead || $mGet($sNodes, info.id) !== st) return;
  try {
    if (st.go !== null) $sRun1(st);
    if (st.kd !== null) $sKd.frame(st);
    if (st.anchor >= 0) $sAnchorStep(st);
    if (st.moved) {
      st.moved = false;
      if (st.scroll) $mEnqueue("scroll", info, $sMetrics(info.node), false, "", null, 0, "");
    }
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped a scroll: " + $errorText(e));
  }
}

// What changed in an anchored scroller's subtree: elements or text added,
// removed or rewritten, at any depth. Pinned, it follows any of it to the
// end at once, so streamed text that grows the last turn stays in view.
// Unpinned, it holds still and counts only the elements added to the
// scroller itself (its children, the turns), not a node that was moved
// within it (the same node in a removed list of the batch), nor anything
// added inside a turn that is already there.
function $sLanded(st, records) {
  if (st.info.dead || st.anchor < 0) return;
  const node = st.info.node;
  if (st.pinned) {
    $sToEnd(node);
    $sSchedule(st);
    return;
  }
  const gone = $mMap();
  for (let i = 0; i < records.length; i++) {
    const nodes = $apply($sRemoved, records[i], []);
    for (let j = 0; j < nodes.length; j++) $mPut(gone, nodes[j], true);
  }
  let added = 0;
  for (let i = 0; i < records.length; i++) {
    if ($apply($sTargetOf, records[i], []) !== node) continue;
    const nodes = $apply($sAdded, records[i], []);
    for (let j = 0; j < nodes.length; j++) {
      if ($apply($sNodeType, nodes[j], []) === 1 && !$mHas(gone, nodes[j])) added++;
    }
  }
  if (added === 0) return;
  st.count += added;
  $sSchedule(st);
}

function $sWatch(st) {
  if (st.watching) return;
  st.watching = true;
  $apply($mListen, st.info.node, ["scroll", st.on, $sPassive]);
}

function $sUnwatch(st) {
  if (!st.watching) return;
  st.watching = false;
  $apply($mUnlisten, st.info.node, ["scroll", st.on, $sPassive]);
}

function $sUnobserve(st) {
  if (st.mo === null) return;
  $apply($sDisconnect, st.mo, []);
  st.mo = null;
}

// What the membrane calls: the problem with listening for one of the
// three, "" for the unlisten of each (no value).
function $sEventProblem(tag, name, value) {
  if (name === "lsc-length" || name === "lsc-landed") return $sObs === null ? "ui.lengthOf and ui.landed need the observe runtime" : $sObs.problem(name, value);
  if (name !== "scroll" && name !== "lsc-anchor" && name !== "lsc-scroll" && name !== "lsc-childat") return null;
  if (name === "lsc-childat") return value === "" || ($sKd !== null && $sKd.cat(value) !== null) ? "" : "a child listener is ui.onChildAt, with the child runtime";
  if (name === "scroll") return value === "" ? "" : "a scroll listener takes no value";
  if (value === "") return "";
  if (name === "lsc-anchor") return $mWhole(value, 0, 10000) ? "" : "an end anchor's threshold is 0 to 10000 CSS px";
  return $sSpec(value) !== null ? "" : "a scroll is ui.scrollTo, ui.jumpToEnd or ui.scrollToChild";
}

// Whether `name` is one of the six, which it then heard.
function $sListen(info, name, value, op) {
  if (name !== "scroll" && name !== "lsc-anchor" && name !== "lsc-scroll" && name !== "lsc-childat" && name !== "lsc-length" && name !== "lsc-landed") return false;
  if (name === "lsc-length" || name === "lsc-landed") {
    if ($sObs !== null) $sObs.listen(info, name, value, op);
    return true;
  }
  if (op === "unlisten") {
    $sDrop(info, name);
    return true;
  }
  $sSweep();
  const st = $sState(info);
  if (name === "scroll") {
    st.scroll = true;
    $sWatch(st);
  } else if (name === "lsc-anchor") {
    if ($sMO === null || value === "") return true;
    const first = st.anchor < 0;
    st.anchor = +value;
    if (first) {
      st.init = true;
      st.pinned = true;
      st.count = 0;
      st.sentP = true;
      st.sentC = 0;
      st.mo = new $sMO((records) => $sLanded(st, records));
      $apply($sObserve, st.mo, [info.node, $sObserveOptions]);
      $sWatch(st);
    }
  } else if (name === "lsc-childat") {
    if ($sKd !== null && $sKd.listen(st, value)) $sWatch(st);
  } else {
    const g = $sSpec(value);
    // The same request: only the child the view now holds, which a resize keeps aligned.
    if (g === null || g.child !== true || !$sKd.same(st, g)) st.go = g;
  }
  $sSchedule(st);
  return true;
}

function $sDrop(info, name) {
  const st = $mGet($sNodes, info.id);
  if (st === undefined) return;
  if (name === "scroll") st.scroll = false;
  else if (name === "lsc-anchor") {
    st.anchor = -1;
    $sUnobserve(st);
  } else if (name === "lsc-childat") $sOff(st, "cat");
  else {
    st.go = null;
    $sOff(st, "kid");
  }
  // Nothing left to hear: the element's own listener and the entry go.
  if (!st.scroll && st.anchor < 0 && st.go === null && st.kd === null) {
    $sUnwatch(st);
    $mDrop($sNodes, info.id);
  }
}

// A scroller that was removed lets go: swept as each listen arrives and
// as a frame finds it gone.
function $sSweep() {
  $apply($mapForEachFn, $sNodes, [
    (st, id) => {
      if (!st.info.dead) return;
      st.anchor = -1;
      $sOff(st);
      $sUnobserve(st);
      $sUnwatch(st);
      $mDrop($sNodes, id);
    },
  ]);
}

$sRun = {
  __proto__: null,
  eventProblem: $sEventProblem,
  listen: $sListen,
};
