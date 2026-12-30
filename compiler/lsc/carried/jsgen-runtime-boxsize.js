// Border-box size observation (`ui.onBoxSize`), carried after the page's own
// code only when it calls it (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part `"boxsize"`). It
// adds nothing to the membrane's base: it wraps `$mEventProblem`, `$mApply`,
// `$mPatchList` and `$mForget` once as it loads, before any patch, as
// jsgen-runtime-painted.js does, so a page without it pays nothing.
//
// An element that listens for `lsc-boxsize` (any HTML element the membrane
// holds; lsc/ui's check refuses events on svg elements and any non-empty value)
// is observed through one shared `ResizeObserver` with `{ box: "border-box" }`.
// Observation begins once the patch list carrying `listen` finishes so newly
// created elements are already inserted with their styles and children.
// Each callback extracts the actual rendered border-box width and height in
// CSS pixels (including border and padding, preserving fractional subpixel
// float64 precision, mapping `writing-mode` inline/block axes to physical
// width/height, and reporting `0 0` when hidden via `display: none`),
// deduplicates unchanged values, and enqueues `lsc-boxsize`.
// Removing the listener (`unlisten`), removing the element or an ancestor
// (`$mForget`), or unmounting the island immediately unobserves/disconnects
// and cancels any queued `lsc-boxsize` records for that element so no stale
// callback is ever dispatched.
const $bResizeCtor = typeof globalThis.ResizeObserver === "function" ? globalThis.ResizeObserver : null;
const $bResizeP = $mProto("ResizeObserver");
const $bObserve = $mMethod($bResizeP, "observe");
const $bUnobserve = $mMethod($bResizeP, "unobserve");
const $bDisconnect = $mMethod($bResizeP, "disconnect");
const $bEntryP = $mProto("ResizeObserverEntry");
const $bTarget = $mGetter($bEntryP, "target");
const $bBorderBox = $mGetter($bEntryP, "borderBoxSize");
const $bSizeP = $mProto("ResizeObserverSize");
const $bInline = $mGetter($bSizeP, "inlineSize");
const $bBlock = $mGetter($bSizeP, "blockSize");
const $bOpts = { __proto__: null, box: "border-box" };
const $bDead = { __proto__: null, dead: true };
const $bOrigProblem = $mEventProblem;
const $bOrigApply = $mApply;
const $bOrigPatchList = $mPatchList;
const $bOrigForget = $mForget;
let $bObs = null;
let $bNoApi = false;
let $bCount = 0;
const $bLive = $mMap();
let $bAsked = $mList();
function $bFmt(n) {
  if (typeof n !== "number" || !(n > 0) || n === Infinity) return "0";
  return $String(n);
}
function $bRectSize(node) {
  if ($mRect === null) return [0, 0];
  const r = $apply($mRect, node, []);
  if (r === null || r === undefined) return [0, 0];
  const w = $mRectRight !== null && $mRectLeft !== null ? $apply($mRectRight, r, []) - $apply($mRectLeft, r, []) : 0;
  const h = $mRectBottom !== null && $mRectTop !== null ? $apply($mRectBottom, r, []) - $apply($mRectTop, r, []) : 0;
  return [w, h];
}
function $bVertical(node) {
  if ($mComputed === null || $mGetProp === null) return false;
  const cs = $apply($mComputed, $mGlobal, [node]);
  if (cs === null || cs === undefined) return false;
  const wm = $apply($mGetProp, cs, ["writing-mode"]);
  return typeof wm === "string" && ($mStarts(wm, "vertical") || $mStarts(wm, "sideways"));
}
function $bSize(entry, node) {
  if ($bBorderBox !== null && $bInline !== null && $bBlock !== null) {
    const boxes = $apply($bBorderBox, entry, []);
    if (boxes !== null && boxes !== undefined) {
      if ($isArray(boxes) && boxes.length === 0) return [0, 0];
      const box = $isArray(boxes) ? (boxes.length === 1 ? boxes[0] : null) : typeof boxes === "object" ? boxes : null;
      if (box !== null && box !== undefined) {
        const inline = $apply($bInline, box, []);
        const block = $apply($bBlock, box, []);
        if (inline === block) return [inline, block];
        return $bVertical(node) ? [block, inline] : [inline, block];
      }
    }
  }
  return $bRectSize(node);
}
function $bCancelQueued(info) {
  for (let i = $mHead; i < $mTail; i++) {
    const e = $mGet($mQueue, i);
    if (e !== undefined && e.type === "lsc-boxsize" && e.info === info) e.info = $bDead;
  }
}
function $bOnResize(entries) {
  if ($bTarget === null || entries === null || entries === undefined) return;
  for (let i = 0; i < entries.length; i++) {
    try {
      const entry = entries[i];
      if (entry === null || entry === undefined) continue;
      const node = $apply($bTarget, entry, []);
      if (node === null || node === undefined) continue;
      const info = $mInfo(node);
      if (info === null || info.dead) continue;
      const st = info.bs;
      if (st === undefined || st.dead || !$mListens(info, "lsc-boxsize")) continue;
      const pair = $bSize(entry, node);
      const text = $bFmt(pair[0]) + " " + $bFmt(pair[1]);
      if (st.last === text) continue;
      st.last = text;
      $mEnqueue("lsc-boxsize", info, text, false, "", null, 0, "");
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped a box size observation: " + $errorText(e));
    }
  }
}
function $bEnsureObs() {
  if ($bObs !== null) return $bObs;
  if ($bResizeCtor === null || $bObserve === null || $bUnobserve === null || $bDisconnect === null) {
    if (!$bNoApi) {
      $bNoApi = true;
      $domConsoleLine("lsc: this browser has no ResizeObserver: ui.onBoxSize observes nothing");
    }
    return null;
  }
  $bObs = new $bResizeCtor($bOnResize);
  return $bObs;
}
function $bStop(info) {
  $bCancelQueued(info);
  const st = info.bs;
  if (st === undefined) return;
  info.bs = undefined;
  if (st.dead) return;
  st.dead = true;
  if ($mGet($bLive, info.id) === st) {
    $mDrop($bLive, info.id);
    $bCount--;
    if ($bObs !== null) {
      try {
        if ($bCount <= 0) {
          $bCount = 0;
          $apply($bDisconnect, $bObs, []);
          $bObs = null;
        } else {
          $apply($bUnobserve, $bObs, [info.node]);
        }
      } catch (e) {
        $domConsoleLine("lsc: the membrane could not stop a box size observation: " + $errorText(e));
      }
    }
  }
}
function $bBegin(st) {
  const info = st.info;
  if (st.dead || info.dead || info.bs !== st || !$mListens(info, "lsc-boxsize")) return;
  const obs = $bEnsureObs();
  if (obs === null) return;
  $mPut($bLive, info.id, st);
  $bCount++;
  try {
    $apply($bObserve, obs, [info.node, $bOpts]);
  } catch (e) {
    $mDrop($bLive, info.id);
    $bCount--;
    if ($bCount <= 0 && $bObs !== null) {
      $bCount = 0;
      $apply($bDisconnect, $bObs, []);
      $bObs = null;
    }
    throw e;
  }
}
function $bShutdown() {
  $bAsked = $mList();
  if ($bCount > 0) {
    const all = $mList();
    $apply($mapForEachFn, $bLive, [
      (st) => {
        $mAdd(all, st.info);
      },
    ]);
    for (let i = 0; i < all.n; i++) $bStop($mGet(all.m, i));
  }
  if ($bObs !== null) {
    try {
      $apply($bDisconnect, $bObs, []);
    } catch (e) {}
    $bObs = null;
  }
  $bCount = 0;
}
$islandOnEnd($bShutdown);
$mEventProblem = function (tag, name, value) {
  if (name !== "lsc-boxsize") return $bOrigProblem(tag, name, value);
  return value === "" ? "" : "lsc-boxsize takes no value: make it with `ui.onBoxSize`";
};
$mApply = function (o) {
  $bOrigApply(o);
  if ((o.op !== "listen" && o.op !== "unlisten") || o.name !== "lsc-boxsize") return;
  const info = o.id === 0 ? undefined : $mGet($mById, o.id);
  if (info === undefined || info === null) return;
  $bStop(info);
  if (o.op === "listen") {
    const st = { __proto__: null, info, last: "", dead: false };
    info.bs = st;
    $mAdd($bAsked, st);
  }
};
$mPatchList = function (patches) {
  const out = $bOrigPatchList(patches);
  const list = $bAsked;
  $bAsked = $mList();
  for (let i = 0; i < list.n; i++) {
    try {
      $bBegin($mGet(list.m, i));
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped a box size observation: " + $errorText(e));
    }
  }
  return out;
};
$mForget = function (node) {
  $bOrigForget(node);
  if ($bCount === 0) return;
  const dead = $mList();
  $apply($mapForEachFn, $bLive, [
    (st) => {
      if (st.info.dead) $mAdd(dead, st.info);
    },
  ]);
  for (let i = 0; i < dead.n; i++) $bStop($mGet(dead.m, i));
};
