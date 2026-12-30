// ---------------------------------------------------------------------
// The visibility reading-motion runtime: the membrane's part that runs
// `ui.onVisibleMotion`. A page build carries this file after
// jsgen-runtime-visible.js only when the page's code calls
// `ui.onVisibleMotion` (js.lsc's `jsLazyPageRuntimes()`, part `"visible-motion"`; node_build.lsc),
// so a page that only uses `ui.onVisible` or `ui.scrollRoot` ships none of
// it. It is the membrane's code, under the membrane's sink rules
// (tests/dom_membrane.rs), and wraps `$vRun` so `jsgen-runtime-dom.js` and
// `jsgen-runtime-visible.js` stay untouched.
//
// A node with `ui.onVisibleMotion` declares `lsc-visible` with spec
// "motion|<epoch>" or "motion|<epoch>|<root>" (where `<root>` is
// "viewport", "#<id>" or "=<id>", matching `ui.onVisible`, except that a
// named root or `ui.scrollRoot()` may also be the listening element itself).
// Passive listeners on the resolved root track user reading movement:
// wheel, touch pan/fling, non-editable unprevented scroll keys, and
// scrollbar drag / steady-state native root scroll when no focus move,
// click, hash jump, resize or root geometry change is in flight (a patch
// suppresses only when it changes the root's geometry).
// Reading-motion records are enqueued synchronously in the root's `scroll`
// event (strictly before any IntersectionObserver callbacks caused by that
// scroll) as "<epoch> <seq> <f|b> <dx> <dy> <sx> <sy>".
const $vmElTop = $mGetter($domElementProto, "scrollTop");
const $vmElLeft = $mGetter($domElementProto, "scrollLeft");
const $vmElSW = $mGetter($domElementProto, "scrollWidth");
const $vmElSH = $mGetter($domElementProto, "scrollHeight");
const $vmElCW = $mGetter($domElementProto, "clientWidth");
const $vmElCH = $mGetter($domElementProto, "clientHeight");
const $vmElCL = $mGetter($domElementProto, "clientLeft");
const $vmElCT = $mGetter($domElementProto, "clientTop");
const $vmWinP = $mProto("Window");
const $vmWinX = $mGetter($vmWinP, "scrollX");
const $vmWinY = $mGetter($vmWinP, "scrollY");
const $vmHtmlP = $mProto("HTMLElement");
const $vmEditable = $mGetter($vmHtmlP, "isContentEditable");
const $vmClientX = $mGetter($mMouseP, "clientX");
const $vmClientY = $mGetter($mMouseP, "clientY");
const $vmRectLeft = $mGetter($mRectP, "left");
const $vmRectTop = $mGetter($mRectP, "top");
const $vmTouchP = $mProto("TouchEvent");
const $vmTouches = $mGetter($vmTouchP, "touches");
const $vmTouchItemP = $mProto("Touch");
const $vmTouchX = $mGetter($vmTouchItemP, "clientX");
const $vmTouchY = $mGetter($vmTouchItemP, "clientY");
const $vmPassive = { __proto__: null, passive: true };
const $vmPassiveCap = { __proto__: null, passive: true, capture: true };
const $vmSpaceSkip = $mNames("button summary a");
const $vmSpaceRoles = $mNames("button link checkbox switch tab menuitem option");
const $vmPtrEvt = typeof globalThis.PointerEvent === "function" ? "pointerdown" : "mousedown";
const $vmNodes = $mMap();
const $vmTrackers = $mMap();
// Tracker provenance modes: idle (steady-state scroll with unchanged geometry
// promotes to reading), reading (active user gesture or momentum), and
// suppressed (absorbing non-reading/programmatic/layout scroll).
const $vmIdle = 0;
const $vmReading = 1;
const $vmSuppressed = 2;
// Frame windows ticked down once per animation frame (`$vmTick`):
// - `$vmGestFrames` (6): covers the gap between a reading trigger (wheel,
//   touch drag, scroll key, scrollbar press) and the browser's first `scroll`
//   event; when `gest`, `hold` and `touchMoved` are all clear, mode returns to `$vmIdle`.
// - `$vmHoldFrames` (10): keeps `$vmReading` active across smooth-scroll and
//   touch-fling frames between `scroll` events; expires back to `$vmIdle` once settled.
// - `$vmQuietTrigger` (4): absorbs synchronous/next-frame scrolls from a click,
//   focus move, non-reading key, resize, hash jump, epoch bump or geometry-changing
//   patch; expires back to `$vmIdle`.
// - `$vmQuietScroll` (8): extends `$vmSuppressed` while suppressed or geometry-shift
//   scrolls are still arriving across multiple frames; expires back to `$vmIdle`.
const $vmGestFrames = 6;
const $vmHoldFrames = 10;
const $vmQuietTrigger = 4;
const $vmQuietScroll = 8;

function $vmNum(n) {
  const r = $mathRound(n * 100) / 100;
  return r === 0 ? "0" : $String(r);
}

// Parses "motion|<epoch>" or "motion|<epoch>|<root>", or null.
function $vmSpec(value) {
  if (!$mStarts(value, "motion|")) return null;
  const rest = $mCut(value, 7);
  let bar = -1;
  for (let i = 0; i < rest.length; i++) {
    if ($mCodeAt(rest, i) === 124) {
      bar = i;
      break;
    }
  }
  const ep = bar < 0 ? rest : $mCut(rest, 0, bar);
  const pick = bar < 0 ? "" : $mCut(rest, bar + 1);
  if (bar >= 0 && pick === "") return null;
  if (!$mWhole(ep, 0, 1000000)) return null;
  if (
    pick !== "" &&
    pick !== "viewport" &&
    !(($mCodeAt(pick, 0) === 35 || $mCodeAt(pick, 0) === 61) && $mIdOk($mCut(pick, 1)))
  ) {
    return null;
  }
  return { __proto__: null, epoch: $Number(ep), pick, text: value };
}

function $vmMeasure(root) {
  const el = root === null ? $apply($mDocEl, $domDocument, []) : root;
  const x =
    root === null && $vmWinX !== undefined
      ? $apply($vmWinX, $mGlobal, [])
      : el !== null
        ? $apply($vmElLeft, el, [])
        : 0;
  const y =
    root === null && $vmWinY !== undefined
      ? $apply($vmWinY, $mGlobal, [])
      : el !== null
        ? $apply($vmElTop, el, [])
        : 0;
  return {
    __proto__: null,
    x,
    y,
    sw: el !== null ? $apply($vmElSW, el, []) : 0,
    sh: el !== null ? $apply($vmElSH, el, []) : 0,
    cw: el !== null ? $apply($vmElCW, el, []) : 0,
    ch: el !== null ? $apply($vmElCH, el, []) : 0,
  };
}

function $vmCopy(tr, m) {
  tr.x = m.x;
  tr.y = m.y;
  tr.sw = m.sw;
  tr.sh = m.sh;
  tr.cw = m.cw;
  tr.ch = m.ch;
}

function $vmTick(tr) {
  if (tr.pend || tr.dead || $mFrame === null) return;
  tr.pend = true;
  $apply($mFrame, $mGlobal, [
    () => {
      tr.pend = false;
      if (tr.dead) return;
      if (tr.gest > 0) tr.gest--;
      if (tr.hold > 0) tr.hold--;
      if (tr.quiet > 0) tr.quiet--;
      if (tr.mode === $vmReading && tr.gest === 0 && tr.hold === 0 && !tr.touchMoved) tr.mode = $vmIdle;
      else if (tr.mode === $vmSuppressed && tr.quiet === 0) tr.mode = $vmIdle;
      if (tr.gest > 0 || tr.hold > 0 || tr.quiet > 0) $vmTick(tr);
    },
  ]);
}

function $vmArm(tr) {
  tr.mode = $vmReading;
  tr.quiet = 0;
  // Arm for `$vmGestFrames` so the browser's upcoming scroll event reads as user motion.
  tr.gest = $vmGestFrames;
  $vmTick(tr);
}

function $vmSuppress(tr, frames) {
  tr.mode = $vmSuppressed;
  tr.gest = 0;
  tr.hold = 0;
  tr.touchMoved = false;
  if (frames > tr.quiet) tr.quiet = frames;
  $vmTick(tr);
}

function $vmKeyOk(e) {
  if ($apply($mPrevented, e, []) || $apply($mComposing, e, []) || $apply($mKeyCode, e, []) === 229) return false;
  const key = $apply($mKey, e, []);
  if (typeof key !== "string" || (key !== " " && !$mHas($mScrolls, key))) return false;
  const mods = $mKeyMods(e);
  if (mods.ctrl || mods.alt) return false;
  if (mods.meta && key !== "ArrowUp" && key !== "ArrowDown") return false;
  const t = $apply($mTarget, e, []);
  if (t !== null && $apply($mIsProtoOf, $domElementProto, [t])) {
    const tag = $apply($domLocalName, t, []);
    if ($mHas($mControls, tag)) return false;
    if ($vmEditable !== undefined && $apply($mIsProtoOf, $vmHtmlP, [t]) && $apply($vmEditable, t, []) === true) {
      return false;
    }
    if (key === " ") {
      if ($mHas($vmSpaceSkip, tag)) return false;
      const hit = $apply($mClosest, t, ["button, summary, a[href], [role]"]);
      if (hit !== null) {
        const ht = $apply($domLocalName, hit, []);
        if ($mHas($vmSpaceSkip, ht)) return false;
        const role = $domGetAttribute === null ? null : $apply($domGetAttribute, hit, ["role"]);
        if (typeof role === "string" && $mHas($vmSpaceRoles, role)) return false;
      }
    }
  }
  return true;
}

function $vmGutter(tr, e) {
  if ($vmClientX === undefined || $vmClientY === undefined) return false;
  if ($apply($mButton, e, []) === 1) return true;
  const t = $apply($mTarget, e, []);
  const cx = $apply($vmClientX, e, []);
  const cy = $apply($vmClientY, e, []);
  if (tr.root === null) {
    const doc = $apply($mDocEl, $domDocument, []);
    if (doc === null || (t !== doc && t !== $domDocument && t !== $mGlobal)) return false;
    return cx >= $apply($vmElCW, doc, []) || cx < 0 || cy >= $apply($vmElCH, doc, []) || cy < 0;
  }
  if (t !== tr.root) return false;
  const r = $apply($mRect, tr.root, []);
  const lx = cx - $apply($vmRectLeft, r, []) - $apply($vmElCL, tr.root, []);
  const ly = cy - $apply($vmRectTop, r, []) - $apply($vmElCT, tr.root, []);
  return lx >= $apply($vmElCW, tr.root, []) || lx < 0 || ly >= $apply($vmElCH, tr.root, []) || ly < 0;
}

function $vmOnScroll(tr) {
  try {
    const m = $vmMeasure(tr.root);
    const dx = m.x - tr.x;
    const dy = m.y - tr.y;
    const geom = m.sw !== tr.sw || m.sh !== tr.sh || m.cw !== tr.cw || m.ch !== tr.ch;
    const adx = dx < 0 ? -dx : dx;
    const ady = dy < 0 ? -dy : dy;
    if (adx < 0.5 && ady < 0.5) {
      tr.sw = m.sw;
      tr.sh = m.sh;
      tr.cw = m.cw;
      tr.ch = m.ch;
      return;
    }
    $vmCopy(tr, m);
    if (tr.mode === $vmSuppressed) {
      // Extend suppression across multi-frame programmatic/layout scroll settling.
      tr.quiet = $vmQuietScroll;
      $vmTick(tr);
      return;
    }
    if (tr.mode === $vmIdle) {
      if (geom) {
        // Unarmed scroll coinciding with a root geometry change is layout clamping, not reading.
        $vmSuppress(tr, $vmQuietScroll);
        return;
      }
      tr.mode = $vmReading;
    } else if (geom && tr.gest === 0 && !tr.touchMoved) {
      // Geometry changed during momentum with no active gesture; treat as layout settling.
      $vmSuppress(tr, $vmQuietScroll);
      return;
    }
    // Hold `$vmReading` across smooth-scroll / touch-fling gaps until scrolling settles.
    tr.hold = $vmHoldFrames;
    $vmTick(tr);
    const dir = (ady >= adx ? dy > 0 : dx > 0) ? "f" : "b";
    $apply($mapForEachFn, tr.subs, [
      (info) => {
        const v = info.vis;
        if (info.dead || v === null || !v.mo) return;
        v.seq++;
        const val =
          $String(v.epoch) +
          " " +
          $String(v.seq) +
          " " +
          dir +
          " " +
          $vmNum(dx) +
          " " +
          $vmNum(dy) +
          " " +
          $vmNum(m.x) +
          " " +
          $vmNum(m.y);
        $mEnqueue("lsc-visible", info, val, false, "", null, 0, "");
      },
    ]);
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped a visibility motion event: " + $errorText(e));
  }
}

function $vmBind(tr, fn) {
  const ev = tr.ev;
  const doc = tr.doc;
  $apply(fn, ev, ["scroll", tr.onScroll, $vmPassive]);
  $apply(fn, ev, ["wheel", tr.onWheel, $vmPassive]);
  $apply(fn, ev, ["touchstart", tr.onTouchStart, $vmPassive]);
  $apply(fn, ev, ["touchmove", tr.onTouchMove, $vmPassive]);
  $apply(fn, ev, ["touchend", tr.onTouchEnd, $vmPassive]);
  $apply(fn, ev, ["touchcancel", tr.onTouchEnd, $vmPassive]);
  $apply(fn, ev, ["keydown", tr.onKey, $vmPassive]);
  $apply(fn, ev, [$vmPtrEvt, tr.onPtr, $vmPassiveCap]);
  $apply(fn, doc, ["click", tr.onClick, $vmPassiveCap]);
  $apply(fn, doc, ["focusin", tr.onFocusIn, $vmPassiveCap]);
  if (tr.root === null) {
    $apply(fn, $mGlobal, ["hashchange", tr.onReset, $vmPassive]);
    $apply(fn, $mGlobal, ["resize", tr.onReset, $vmPassive]);
  }
}

function $vmTracker(root) {
  let tr = $mGet($vmTrackers, root);
  if (tr !== undefined) return tr;
  const m = $vmMeasure(root);
  tr = {
    __proto__: null,
    root,
    ev: root === null ? $mGlobal : root,
    doc: root === null ? $domDocument : root,
    subs: $mMap(),
    x: m.x,
    y: m.y,
    sw: m.sw,
    sh: m.sh,
    cw: m.cw,
    ch: m.ch,
    mode: $vmIdle,
    gest: 0,
    hold: 0,
    quiet: 0,
    pend: false,
    dead: false,
    tx: null,
    ty: null,
    touchMoved: false,
    onScroll: null,
    onWheel: null,
    onTouchStart: null,
    onTouchMove: null,
    onTouchEnd: null,
    onKey: null,
    onPtr: null,
    onClick: null,
    onFocusIn: null,
    onReset: null,
  };
  tr.onScroll = () => $vmOnScroll(tr);
  tr.onWheel = () => $vmArm(tr);
  tr.onTouchStart = (e) => {
    tr.touchMoved = false;
    tr.tx = tr.ty = null;
    if ($vmTouches !== undefined && $vmTouchX !== undefined && $vmTouchY !== undefined) {
      const list = $apply($vmTouches, e, []);
      if (list !== null && list !== undefined && list.length > 0) {
        tr.tx = $apply($vmTouchX, list[0], []);
        tr.ty = $apply($vmTouchY, list[0], []);
      }
    }
  };
  tr.onTouchMove = (e) => {
    if (tr.tx === null || $vmTouches === undefined || $vmTouchX === undefined || $vmTouchY === undefined) {
      tr.touchMoved = true;
      $vmArm(tr);
      return;
    }
    const list = $apply($vmTouches, e, []);
    if (list === null || list === undefined || list.length === 0) return;
    const dx = $apply($vmTouchX, list[0], []) - tr.tx;
    const dy = $apply($vmTouchY, list[0], []) - tr.ty;
    if ((dx < 0 ? -dx : dx) + (dy < 0 ? -dy : dy) >= 2) {
      tr.touchMoved = true;
      $vmArm(tr);
    }
  };
  tr.onTouchEnd = () => {
    tr.touchMoved = false;
    tr.tx = tr.ty = null;
    if (tr.mode === $vmReading && tr.gest === 0 && tr.hold === 0) tr.mode = $vmIdle;
  };
  tr.onKey = (e) => {
    if ($vmKeyOk(e)) $vmArm(tr);
    else $vmSuppress(tr, $vmQuietTrigger);
  };
  tr.onPtr = (e) => {
    if ($vmGutter(tr, e)) $vmArm(tr);
  };
  tr.onClick = () => $vmSuppress(tr, $vmQuietTrigger);
  tr.onFocusIn = (e) => {
    if (tr.mode === $vmReading && tr.gest > 0 && $apply($mTarget, e, []) === tr.root) return;
    $vmSuppress(tr, $vmQuietTrigger);
  };
  tr.onReset = () => $vmSuppress(tr, $vmQuietTrigger);
  $vmBind(tr, $mListen);
  $mPut($vmTrackers, root, tr);
  return tr;
}

function $vmDropTracker(tr) {
  tr.dead = true;
  $vmBind(tr, $mUnlisten);
  $mDrop($vmTrackers, tr.root);
}

function $vmRootOf(info) {
  const pick = info.vis.spec.pick;
  if (pick === "viewport") return null;
  if (pick !== "") {
    const el = $domById === null ? null : $apply($domById, $domDocument, [$mPrefix + $mCut(pick, 1)]);
    const ri = el === null ? null : $mInfo(el);
    const why = "ui.onVisibleMotion: root " + $mCut(pick, 1) + " ";
    if (ri === null || ri.dead) return why + "names no element";
    if (el !== info.node && !$mInside(el, info.node)) return why + "is no ancestor";
    return el;
  }
  if (info.scrollRoot) return info.node;
  let p = $apply($mParent, info.node, []);
  while (p !== null && p !== $domRoot) {
    const pi = $mInfo(p);
    if (pi !== null && pi.scrollRoot) return pi.node;
    p = $apply($mParent, p, []);
  }
  return null;
}

function $vmDetach(info) {
  const v = info.vis;
  const tr = v.tr;
  if (tr === null) return;
  v.tr = null;
  $mDrop(tr.subs, info.id);
  if (tr.subs.size === 0) $vmDropTracker(tr);
}

function $vmAttach(info, say) {
  $vmDetach(info);
  const v = info.vis;
  const root = $vmRootOf(info);
  v.root = root;
  if (typeof root === "string") {
    if (say) $domConsoleLine("lsc: " + root + ", nothing is observed");
    else v.root = undefined;
    return;
  }
  const tr = $vmTracker(root);
  v.tr = tr;
  $mPut(tr.subs, info.id, info);
}

function $vmWalk(say) {
  $apply($mapForEachFn, $vmNodes, [
    (info) => {
      if (info.vis !== null && info.vis.mo && !info.dead && $vmRootOf(info) !== info.vis.root) $vmAttach(info, say);
    },
  ]);
}

function $vmProblem(tag, value) {
  if ($mStarts(value, "motion|")) {
    return $vmSpec(value) === null ? "visibility motion spec \"" + value + "\" is not ui.onVisibleMotion's" : "";
  }
  return $vmBase.problem(tag, value);
}

function $vmDrop(info) {
  if (info.vis === null) return;
  if (!info.vis.mo) {
    $vmBase.drop(info);
    return;
  }
  $vmDetach(info);
  info.vis = null;
  $mDrop($vmNodes, info.id);
}

function $vmListen(info, value) {
  if (!$mStarts(value, "motion|")) {
    if (info.vis !== null && info.vis.mo) $vmDrop(info);
    $vmBase.listen(info, value);
    return;
  }
  const spec = $vmSpec(value);
  if (spec === null) throw new $ErrorCtor("a visibility motion spec is not ui.onVisibleMotion's");
  if (info.vis !== null && !info.vis.mo) $vmBase.drop(info);
  if (info.vis !== null) {
    const v = info.vis;
    const prevPick = v.spec.pick;
    const epochChanged = v.epoch !== spec.epoch;
    v.spec = spec;
    if (epochChanged) {
      v.epoch = spec.epoch;
      v.seq = 0;
      if (v.tr !== null) {
        $vmSuppress(v.tr, $vmQuietTrigger);
        $vmCopy(v.tr, $vmMeasure(v.tr.root));
      }
    }
    if (prevPick !== spec.pick) $vmAttach(info, false);
    return;
  }
  info.vis = { __proto__: null, mo: true, spec, epoch: spec.epoch, seq: 0, root: undefined, tr: null };
  $mPut($vmNodes, info.id, info);
  try {
    $vmAttach(info, false);
  } catch (e) {
    info.vis = null;
    $mDrop($vmNodes, info.id);
    throw e;
  }
}

function $vmRootSet(info, on) {
  $vmBase.rootSet(info, on);
  if ($vmNodes.size > 0) $vmWalk(false);
}

function $vmRefresh() {
  $vmBase.refresh();
  if ($vmNodes.size === 0) return;
  $vmWalk(true);
  $apply($mapForEachFn, $vmTrackers, [
    (tr) => {
      const m = $vmMeasure(tr.root);
      const geom = m.sw !== tr.sw || m.sh !== tr.sh || m.cw !== tr.cw || m.ch !== tr.ch;
      if (geom && (tr.mode !== $vmReading || (tr.gest === 0 && !tr.touchMoved))) {
        $vmSuppress(tr, $vmQuietTrigger);
        $vmCopy(tr, m);
      }
    },
  ]);
}

function $vmAfterList() {
  try {
    $vmRefresh();
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped a visibility motion refresh: " + $errorText(e));
  }
}

const $vmBase = $vRun;
$vRun = {
  __proto__: null,
  problem: $vmProblem,
  listen: $vmListen,
  drop: $vmDrop,
  rootSet: $vmRootSet,
  refresh: $vmAfterList,
};
