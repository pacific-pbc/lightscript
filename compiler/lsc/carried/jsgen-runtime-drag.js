// ---------------------------------------------------------------------
// The drag runtime: the membrane's part that runs `ui.drag`. A page build
// carries this file after jsgen-runtime-dom.js only when the page's code
// makes a `ui.Drag` (node_build.lsc, with js.lsc's `jsLazyPageRuntimes()`, part `"drag"`), so a page with no
// drag ships none of it. It is the membrane's code, under the membrane's
// sink rules (tests/dom_membrane.rs), and reaches the membrane only
// through `$gRun`, which jsgen-runtime-dom.js declares null and the last
// statement here sets: with it null, the membrane refuses a patch that
// listens for a drag.
// Drags (`ui.drag`). The view declares a
// drag on a node; the membrane runs it: it claims a press that moves
// past the drag's threshold along its axis, moves the node each frame
// through `--lsc-drag` and `--lsc-drag-progress` with no trip through
// the app, picks a snap on release from where the pointer was heading,
// lets the stylesheet's transition carry the node there, and then queues
// one record, the snap's (`lsc-snap-<i>`) or the cancel (`lsc-drag`).
// Its listeners go on the root while it holds a drag node, and only
// then; only a claimed drag's touch is ever prevented.
const $gSetCapture = $mMethod($domElementProto, "setPointerCapture");
const $gHasCapture = $mMethod($domElementProto, "hasPointerCapture");
const $gReleaseCapture = $mMethod($domElementProto, "releasePointerCapture");
const $gUnlisten = $mMethod($mTargetP, "removeEventListener");
const $gPointerP = $mProto("PointerEvent");
// Its own stop: the hint runtime's `$mStopProp` is on a page only with a hint.
const $gStop = $mMethod($mEventP, "stopPropagation");
const $gPointerId = $mGetter($gPointerP, "pointerId");
const $gTimeStamp = $mGetter($mEventP, "timeStamp");
const $gPrimary = $mGetter($gPointerP, "isPrimary");
const $gOffsetHeight = $mGetter($mHtmlP, "offsetHeight");
const $gScrollTop = $mGetter($domElementProto, "scrollTop");
const $gScrollLeft = $mGetter($domElementProto, "scrollLeft");
const $gScrollHeight = $mGetter($domElementProto, "scrollHeight");
const $gScrollWidth = $mGetter($domElementProto, "scrollWidth");
const $gClientHeight = $mGetter($domElementProto, "clientHeight");
const $gSetAttr = $domSetAttribute;
// The three constants of the drag's feel: how far ahead of a release the
// snap is chosen (its velocity times this), how much of the pointer's
// distance past the first or last snap the node moves, and the most a
// settle waits for its transition.
const $gProjectMs = 150;
const $gRubber = 1 / 3;
const $gSettleCapMs = 600;
// The drag nodes mounted, by id; whether the root has the listeners; the
// press in progress; whether the next click is a claimed drag's; the frame
// asked for.
const $gNodes = $mMap();
let $gCount = 0;
let $gOn = false;
let $gLive = null;
let $gSwallow = 0;
let $gFrameId = null;
const $gNonPassive = { __proto__: null, passive: false };

// A drag's spec, "<axis> <threshold> <at> <length>...", as lib/ui's
// dragSpecProblem reads it, or null: its axis, threshold, at and snaps,
// each snap `{ __proto__: null, unit, n, text }`.
function $gSpec(value) {
  const parts = $mList();
  $mEachWord(value, (w) => {
    $mAdd(parts, w);
    return true;
  });
  if (parts.n < 5 || parts.n > 11) return null;
  const axis = $mGet(parts.m, 0);
  if (axis !== "x" && axis !== "y") return null;
  const threshold = $mGet(parts.m, 1);
  const at = $mGet(parts.m, 2);
  if (!$mWhole(threshold, 4, 64) || !$mWhole(at, 0, 7)) return null;
  const snaps = $mList();
  const seen = $mMap();
  for (let i = 3; i < parts.n; i++) {
    const text = $mGet(parts.m, i);
    const s = $gLength(text);
    if (s === null || $mHas(seen, text)) return null;
    $mPut(seen, text, true);
    $mAdd(snaps, s);
  }
  const k = $Number(at);
  if (k >= snaps.n) return null;
  return { __proto__: null, axis, threshold: $Number(threshold), at: k, snaps, text: value };
}
// A snap length: whole px from -4096 to 4096 or a % from -100 to 100,
// with no leading zero and no "-0", or null.
function $gLength(text) {
  let unit = "";
  let body = "";
  if (text.length > 2 && $mCut(text, text.length - 2) === "px") {
    unit = "px";
    body = $mCut(text, 0, text.length - 2);
  } else if (text.length > 1 && $mCut(text, text.length - 1) === "%") {
    unit = "%";
    body = $mCut(text, 0, text.length - 1);
  } else return null;
  const negative = body.length > 0 && $mCodeAt(body, 0) === 45;
  const digits = negative ? $mCut(body, 1) : body;
  if (negative && digits === "0") return null;
  if (!$mWhole(digits, 0, unit === "px" ? 4096 : 100)) return null;
  const n = $Number(digits);
  return { __proto__: null, unit, n: negative ? -n : n, text };
}
// The problem with a drag on `tag`, or "": only these tags hold one.
function $gTagProblem(tag) {
  return $mHas($gTags, tag) ? "" : "a drag is only on a div, section, aside, article or li";
}
const $gTags = $mNames("div section aside article li");
// The problem with listening for a drag's event `name` (`lsc-drag` or
// `lsc-snap-<i>`) on `tag` with `value`, or "": the drag's spec, as
// lib/ui's dragSpecProblem reads it, or a snap's empty value.
function $gEventProblem(tag, name, value) {
  const problem = $gTagProblem(tag);
  if (problem !== "") return problem;
  if (name === "lsc-drag") {
    return $gSpec(value) === null ? "a drag's spec \"" + value + "\" is not an axis, a threshold, an at and 2 to 8 snaps, as ui.drag writes it" : "";
  }
  return $gSnapIndex(name) >= 0 && value === "" ? "" : name + " is not a snap of ui.drag";
}
// The snap index in an event's name, `lsc-snap-<i>`, or -1.
function $gSnapIndex(name) {
  if (name.length !== 10 || !$mStarts(name, "lsc-snap-")) return -1;
  const c = $mCodeAt(name, 9);
  return c >= 48 && c <= 55 ? c - 48 : -1;
}

// The node's size along its drag's axis, in CSS px, untransformed.
function $gSize(info) {
  return $apply(info.drag.spec.axis === "x" ? $mOffsetWidth : $gOffsetHeight, info.node, []);
}
// Snap `i`'s offset in px.
function $gPx(info, i) {
  const s = $mGet(info.drag.spec.snaps.m, i);
  return s.unit === "px" ? s.n : (s.n * $gSize(info)) / 100;
}
// The progress of offset `px`, from 0 at the first snap to 1 at the last.
function $gProgress(info, px) {
  const n = info.drag.spec.snaps.n;
  const a = $gPx(info, 0);
  const b = $gPx(info, n - 1);
  if (a === b) return 0;
  return $mathMin(1, $mathMax(0, (px - a) / (b - a)));
}
// The sheet or dialog a drag node is the panel of (its direct child), or
// null: where its progress also goes, for a scrim. A drag deeper in a
// layer, as a swipe row in a list, writes only its own.
function $gLayerOf(info) {
  const n = $apply($mParent, info.node, []);
  if (n === null || n === $domRoot) return null;
  const i = $mInfo(n);
  if (i === null || i.layer === null) return null;
  return i.layer.kind === "sheet" || i.layer.kind === "dialog" ? i : null;
}
// Writes the node's offset and progress: `text`, a snap's length as
// written or px, and its progress.
function $gWrite(info, text, progress) {
  const st = $apply($mStyle, info.node, []);
  $apply($mSetProp, st, ["--lsc-drag", text]);
  const p = $String($mathRound(progress * 1000) / 1000);
  $apply($mSetProp, st, ["--lsc-drag-progress", p]);
  const layer = $gLayerOf(info);
  if (layer !== null && $gFirstIn(layer) === info) {
    $apply($mSetProp, $apply($mStyle, layer.node, []), ["--lsc-drag-progress", p]);
    // Kept, so a drop clears it even once the node is detached.
    info.drag.layer = layer;
  }
}
// The first drag node that is `layer`'s panel: the one whose progress the
// layer takes (lib/ui refuses a second).
function $gFirstIn(layer) {
  let first = null;
  $apply($mapForEachFn, $gNodes, [
    (info) => {
      if (first === null && $gLayerOf(info) === layer) first = info;
    },
  ]);
  return first;
}
// Puts the node at snap `i`: its length as written, so a percentage
// follows the node's size, and `data-lsc-at`.
function $gPlace(info, i) {
  const s = $mGet(info.drag.spec.snaps.m, i);
  $gWrite(info, s.text, $gProgress(info, $gPx(info, i)));
  $apply($gSetAttr, info.node, ["data-lsc-at", $String(i)]);
}

// A `listen` patch of `lsc-drag`: a new drag, or its spec again.
function $gListen(info, value) {
  if (info.layer !== null) throw new $ErrorCtor("a drag goes on the panel inside a dialog, popover or sheet, not on the layer itself");
  const spec = $gSpec(value);
  if (spec === null) throw new $ErrorCtor("a drag's spec is not ui.drag's");
  const d = info.drag;
  if (d === null) {
    info.drag = { __proto__: null, spec, rest: spec.at, pending: -1, queued: -1, sent: -1, settle: null, layer: null };
    $mPut($gNodes, info.id, info);
    $gCount++;
    $gListeners(true);
    $apply($mSetProp, $apply($mStyle, info.node, []), ["touch-action", spec.axis === "x" ? "pan-y" : "pan-x"]);
    $gPlace(info, spec.at);
    return;
  }
  const moved = spec.at !== d.spec.at;
  const sameSnaps = spec.snaps.n === d.spec.snaps.n;
  const oldAxis = d.spec.axis;
  d.spec = spec;
  if (spec.axis !== oldAxis) $apply($mSetProp, $apply($mStyle, info.node, []), ["touch-action", spec.axis === "x" ? "pan-y" : "pan-x"]);
  // The app following the user to the snap its record named, or the
  // node is heading to, is no move of the model's.
  const follows = moved && sameSnaps && (spec.at === d.sent || spec.at === d.pending);
  if ((moved && !follows) || !sameSnaps || d.rest >= spec.snaps.n) {
    // The model moved it: a live drag ends, a pending message is
    // dropped, and the node goes to the new snap.
    if ($gLive !== null && $gLive.info === info) $gAbandon(false);
    d.settle = null;
    d.pending = -1;
    d.queued = -1;
    d.sent = -1;
    $gHold(info, false);
    d.rest = spec.at;
    $gPlace(info, spec.at);
  } else if (!follows && d.pending < 0 && d.settle === null && ($gLive === null || $gLive.info !== info)) $gPlace(info, d.rest);
}
// An `unlisten` patch of `lsc-drag`, or the node gone.
function $gDrop(info) {
  const d = info.drag;
  if (d === null) return;
  if ($gLive !== null && $gLive.info === info) $gAbandon(false);
  const layer = d.layer;
  if (layer !== null && !layer.dead) $apply($mRemoveProp, $apply($mStyle, layer.node, []), ["--lsc-drag-progress"]);
  info.drag = null;
  $mDrop($gNodes, info.id);
  $gCount--;
  if (!info.dead) {
    const st = $apply($mStyle, info.node, []);
    $apply($mRemoveProp, st, ["touch-action"]);
    $apply($mRemoveProp, st, ["--lsc-drag"]);
    $apply($mRemoveProp, st, ["--lsc-drag-progress"]);
    $apply($mRemoveProp, st, ["transition-property"]);
    $apply($mRemoveAttr, info.node, ["data-lsc-at"]);
  }
  if ($gCount <= 0) {
    $gCount = 0;
    $gListeners(false);
  }
}
// Adds or removes the root's drag listeners.
function $gListeners(on) {
  if (on === $gOn) return;
  $gOn = on;
  const f = on ? $mListen : $gUnlisten;
  $apply(f, $domRoot, ["pointerdown", $gOnDown]);
  $apply(f, $domRoot, ["pointermove", $gOnMove]);
  $apply(f, $domRoot, ["pointerup", $gOnUp]);
  $apply(f, $domRoot, ["pointercancel", $gOnCancel]);
  $apply(f, $domRoot, ["lostpointercapture", $gOnLost]);
  $apply(f, $domRoot, ["click", $gOnClick, true]);
  $apply(f, $domRoot, ["touchmove", $gOnTouchMove, $gNonPassive]);
  if (!on) {
    $gLive = null;
    $gSwallow = 0;
  }
}
// Holds the node's transitions off while it follows the pointer, or
// gives them back.
function $gHold(info, on) {
  const st = $apply($mStyle, info.node, []);
  if (on) $apply($mSetProp, st, ["transition-property", "none", "important"]);
  else $apply($mRemoveProp, st, ["transition-property"]);
}

// A press: where a drag may start. Not on a field, where a move selects
// text, and only the primary pointer's main button.
function $gOnDown(e) {
  try {
    $gSwallow = 0;
    if ($gLive !== null) return;
    if (!$apply($gPrimary, e, []) || $apply($mButton, e, []) !== 0) return;
    const target = $apply($mTarget, e, []);
    if (target === null || !$mInside($domRoot, target)) return;
    const field = $apply($mClosest, target, ["input, textarea, select, [contenteditable]"]);
    const cands = $mList();
    for (let n = target; n !== null && n !== $domRoot; n = $apply($mParent, n, [])) {
      const info = $mInfo(n);
      if (info === null || info.drag === null) continue;
      if (field !== null && $mInside(info.node, field)) return;
      $mAdd(cands, info);
    }
    if (cands.n === 0) return;
    $gLive = {
      __proto__: null,
      pointer: $apply($gPointerId, e, []),
      target,
      cands,
      x0: $apply($mClientX, e, []),
      y0: $apply($mClientY, e, []),
      t0: $gTime(e),
      info: null,
      from: 0,
      start: 0,
      px: 0,
      samples: $mList(),
    };
  } catch (err) {
    $gLive = null;
    $domConsoleLine("lsc: the membrane dropped a pointerdown event: " + $errorText(err));
  }
}
// A move: before the claim, whether a drag takes it; after, where the
// node goes.
function $gOnMove(e) {
  try {
    const L = $gLive;
    if (L === null || $apply($gPointerId, e, []) !== L.pointer) return;
    const dx = $apply($mClientX, e, []) - L.x0;
    const dy = $apply($mClientY, e, []) - L.y0;
    if (L.info === null) {
      const ax = $mathAbs(dx);
      const ay = $mathAbs(dy);
      let most = 0;
      for (let i = 0; i < L.cands.n; i++) {
        const info = $mGet(L.cands.m, i);
        const d = info.drag;
        if (d === null) continue;
        most = $mathMax(most, d.spec.threshold);
        const along = d.spec.axis === "x" ? ax : ay;
        const across = d.spec.axis === "x" ? ay : ax;
        if (along >= d.spec.threshold && along > across) {
          if (!$gScrollerLets(L.target, info, d.spec.axis === "x" ? dx : dy)) {
            $gLive = null;
            return;
          }
          $gClaim(L, info, e);
          break;
        }
      }
      // Moved past every threshold the other way: the browser's.
      if (L.info === null && $mathMax(ax, ay) > most) $gLive = null;
      if (L.info === null) return;
    }
    const info = L.info;
    const raw = L.start + (info.drag.spec.axis === "x" ? dx : dy);
    L.px = $gBanded(info, raw);
    $gSample(L, L.px, e);
    $gAsk();
  } catch (err) {
    $gLive = null;
    $domConsoleLine("lsc: the membrane dropped a pointermove event: " + $errorText(err));
  }
}
// Whether a scroller between the press and the drag node, on the drag's
// axis, lets the drag take a move of `delta`: only at its edge toward
// the move (a list at its top pulled down).
function $gScrollerLets(target, info, delta) {
  const y = info.drag.spec.axis === "y";
  for (let n = target; n !== null && n !== info.node; n = $apply($mParent, n, [])) {
    if ($apply($mNodeType, n, []) !== 1) continue;
    const cs = $apply($mComputed, $mGlobal, [n]);
    const o = $apply($mGetProp, cs, [y ? "overflow-y" : "overflow-x"]);
    if (o !== "auto" && o !== "scroll") continue;
    const at = $apply(y ? $gScrollTop : $gScrollLeft, n, []);
    const room = $apply(y ? $gScrollHeight : $gScrollWidth, n, []) - $apply(y ? $gClientHeight : $mClientWidth, n, []);
    if (room <= 0) continue;
    if (delta > 0 ? at > 0 : at < room - 1) return false;
  }
  return true;
}
// The drag takes the pointer: capture, transitions held off, and from
// now the touch's moves are prevented.
function $gClaim(L, info, e) {
  L.info = info;
  const d = info.drag;
  // The drag starts where the node is: at its pending snap while a
  // settle runs or its record waits, else at its resting snap. A settle
  // it overtakes sends nothing yet: this drag's release decides, against
  // the snap the app last heard of (`$gFinish`).
  const from = d.pending >= 0 ? d.pending : d.rest;
  d.settle = null;
  L.from = from;
  L.start = $gPx(info, from);
  L.px = L.start;
  $gHold(info, true);
  try {
    $apply($gSetCapture, info.node, [L.pointer]);
  } catch (err) {
    // A pointer the page already released: the moves still come here.
  }
  // The first sample is the press, at its own time, so a fling of two
  // moves still has a velocity.
  $mAdd(L.samples, { __proto__: null, t: L.t0, px: L.px });
}
// Past the first or last snap the node moves a third of the pointer's
// distance.
function $gBanded(info, raw) {
  const n = info.drag.spec.snaps.n;
  let lo = $gPx(info, 0);
  let hi = $gPx(info, n - 1);
  if (lo > hi) {
    const t = lo;
    lo = hi;
    hi = t;
  }
  for (let i = 1; i < n - 1; i++) {
    const p = $gPx(info, i);
    lo = $mathMin(lo, p);
    hi = $mathMax(hi, p);
  }
  if (raw < lo) return lo - (lo - raw) * $gRubber;
  if (raw > hi) return hi + (raw - hi) * $gRubber;
  return raw;
}
function $gSample(L, px, e) {
  $mAdd(L.samples, { __proto__: null, t: $gTime(e), px });
}
// When the input of `e` happened, in ms: its `timeStamp`, not when its
// handler ran, so a busy page that handles a fling's moves late still
// reads its speed; the clock where an engine gives none.
function $gTime(e) {
  const t = typeof $gTimeStamp !== "function" ? undefined : $apply($gTimeStamp, e, []);
  return typeof t === "number" && t > 0 ? t : $pageNowMs();
}
// The velocity over the last 100 ms of moves, in px per ms.
function $gVelocity(L) {
  const n = L.samples.n;
  if (n < 2) return 0;
  const last = $mGet(L.samples.m, n - 1);
  let first = last;
  for (let i = n - 2; i >= 0; i--) {
    const s = $mGet(L.samples.m, i);
    if (last.t - s.t > 100) break;
    first = s;
  }
  const dt = last.t - first.t;
  return dt > 0 ? (last.px - first.px) / dt : 0;
}
// A release: the snap nearest where the pointer was heading.
function $gOnUp(e) {
  try {
    const L = $gLive;
    if (L === null || $apply($gPointerId, e, []) !== L.pointer) return;
    $gLive = null;
    if (L.info === null) return;
    // The click that follows this release, if one does, within 400 ms.
    $gSwallow = $pageNowMs() + 400;
    const info = L.info;
    const aim = L.px + $gVelocity(L) * $gProjectMs;
    let best = 0;
    let gap = 1e12;
    for (let i = 0; i < info.drag.spec.snaps.n; i++) {
      const g = $mathAbs($gPx(info, i) - aim);
      if (g < gap) {
        gap = g;
        best = i;
      }
    }
    $gRelease(info, L.pointer);
    $gSettle(info, best, L.from);
  } catch (err) {
    $gLive = null;
    $domConsoleLine("lsc: the membrane dropped a pointerup event: " + $errorText(err));
  }
}
// The press is lost (`pointercancel`): a claimed drag settles back to
// where it started and sends that snap's record, or the cancel when the
// app already knows it (`$gFinish`); an unclaimed one sends nothing.
function $gOnCancel(e) {
  try {
    const L = $gLive;
    if (L === null || $apply($gPointerId, e, []) !== L.pointer) return;
    $gAbandon(true);
  } catch (err) {
    $gLive = null;
    $domConsoleLine("lsc: the membrane dropped a pointercancel event: " + $errorText(err));
  }
}
// The drag node's own capture taken away. Only the node's: on touch the
// browser captures the pointer to the press's target first, and taking
// it for the drag node fires `lostpointercapture` at that target, which
// bubbles here and is no loss.
function $gOnLost(e) {
  try {
    const L = $gLive;
    if (L === null || L.info === null || $apply($gPointerId, e, []) !== L.pointer) return;
    if ($apply($mTarget, e, []) !== L.info.node) return;
    $gAbandon(true);
  } catch (err) {
    $gLive = null;
    $domConsoleLine("lsc: the membrane dropped a lostpointercapture event: " + $errorText(err));
  }
}
// Ends the press in progress: a claimed drag goes back to where it
// started (a re-grab's pending snap, or the resting snap), and with
// `send` settles there and sends what `$gFinish` decides.
function $gAbandon(send) {
  const L = $gLive;
  $gLive = null;
  if (L === null || L.info === null) return;
  const info = L.info;
  $gRelease(info, L.pointer);
  if (info.drag === null) return;
  // Back to where this drag started: a re-grab's pending snap, which
  // keeps the first drag's record, or the resting snap.
  if (send) $gSettle(info, L.from, L.from);
  else {
    $gHold(info, false);
    $gPlace(info, L.from);
  }
}
function $gRelease(info, pointer) {
  try {
    if ($apply($gHasCapture, info.node, [pointer])) $apply($gReleaseCapture, info.node, [pointer]);
  } catch (err) {
    // Released already.
  }
}
// A claimed drag's touch: its moves never scroll the page. Every other
// touch returns at once, unprevented.
function $gOnTouchMove(e) {
  if ($gLive !== null && $gLive.info !== null) $apply($mPrevent, e, []);
}
// The click after a claimed drag's release is the drag's, not the app's.
function $gOnClick(e) {
  if ($gSwallow === 0) return;
  const late = $pageNowMs() > $gSwallow;
  $gSwallow = 0;
  if (late) return;
  $apply($mPrevent, e, []);
  $apply($gStop, e, []);
}

// The settle: transitions back on, the node at snap `i`, and once the
// longest of its transitions has run (at most 600 ms) its record.
function $gSettle(info, i, from) {
  const d = info.drag;
  $gHold(info, false);
  $gPlace(info, i);
  d.pending = i;
  d.settle = { __proto__: null, until: $pageNowMs() + $gTransitionMs(info), snap: i, from };
  $gAsk();
}
// The longest duration plus delay among the node's computed transitions,
// in ms, at most the cap.
function $gTransitionMs(info) {
  const cs = $apply($mComputed, $mGlobal, [info.node]);
  const durations = $gTimes($apply($mGetProp, cs, ["transition-duration"]));
  const delays = $gTimes($apply($mGetProp, cs, ["transition-delay"]));
  let most = 0;
  for (let i = 0; i < durations.n; i++) {
    const delay = delays.n === 0 ? 0 : $mGet(delays.m, i % delays.n);
    most = $mathMax(most, $mGet(durations.m, i) + delay);
  }
  return $mathMin($gSettleCapMs, $mathMax(0, most));
}
// "0.3s, 150ms" as ms each.
function $gTimes(text) {
  const out = $mList();
  let from = 0;
  for (let i = 0; i <= text.length; i++) {
    if (i < text.length && $mCodeAt(text, i) !== 44) continue;
    let w = $mCut(text, from, i);
    from = i + 1;
    while (w.length > 0 && $mCodeAt(w, 0) === 32) w = $mCut(w, 1);
    let ms = 0;
    if (w.length > 2 && $mCut(w, w.length - 2) === "ms") ms = $Number($mCut(w, 0, w.length - 2));
    else if (w.length > 1 && $mCut(w, w.length - 1) === "s") ms = $Number($mCut(w, 0, w.length - 1)) * 1000;
    $mAdd(out, ms === ms ? ms : 0);
  }
  return out;
}
// Asks for one frame, if none is asked for.
function $gAsk() {
  if ($gFrameId !== null || $mFrame === null) {
    if ($mFrame === null) $gTick();
    return;
  }
  $gFrameId = $apply($mFrame, $mGlobal, [$gTick]);
}
// One frame: the live drag's offset written, and each settle that has
// run its time sends its record.
function $gTick() {
  $gFrameId = null;
  try {
    const L = $gLive;
    if (L !== null && L.info !== null && L.info.drag !== null) {
      $gWrite(L.info, $String($mathRound(L.px)) + "px", $gProgress(L.info, L.px));
    }
    const now = $pageNowMs();
    let waiting = false;
    $apply($mapForEachFn, $gNodes, [
      (info) => {
        const d = info.drag;
        if (d === null || d.settle === null) return;
        if (now < d.settle.until && $mFrame !== null) {
          waiting = true;
          return;
        }
        $gFinish(info);
      },
    ]);
    if (waiting) $gAsk();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a drag's frame: " + $errorText(err));
  }
}
// Ends `info`'s settle with its record, against the snap the app last
// heard of (its queued record's, else the resting snap): the same snap
// is the cancel; another is that snap's record. So a re-grab that ends
// where an unsent settle was heading sends that snap, and one that ends
// on the snap the app knows sends the cancel.
function $gFinish(info) {
  const d = info.drag;
  const snap = d.settle.snap;
  d.settle = null;
  if (info.dead) return;
  const known = d.sent >= 0 ? d.sent : d.rest;
  if (snap === known) {
    if (d.sent < 0) d.pending = -1;
    $mEnqueue("lsc-drag", info, "", false, "", null, 0, "");
  } else {
    d.sent = snap;
    d.queued = $mTail;
    $mEnqueue("lsc-snap-" + $String(snap), info, "", false, "", null, 0, "");
  }
}
// After each patch list: a snap message the app has taken settles the
// drag's resting snap. Where the view's `at` is that snap, it rests
// there; where not (the app ignored it), the node goes back to `at`.
function $gAfterRender() {
  if ($gCount === 0) return;
  $apply($mapForEachFn, $gNodes, [
    (info) => {
      const d = info.drag;
      if (d === null || d.queued < 0 || $mHead <= d.queued) return;
      d.queued = -1;
      d.sent = -1;
      d.rest = d.spec.at;
      // A drag or settle that has since taken the node keeps it.
      if (d.settle !== null || ($gLive !== null && $gLive.info === info)) return;
      const pending = d.pending;
      d.pending = -1;
      if (pending !== d.rest) $gPlace(info, d.rest);
    },
  ]);
}
// What the membrane runs after each patch list: `$gAfterRender`, whose throw
// is a console line, never a throw out of the list (`$mPatchList`), so a list
// still gives its result (a stopped one, its stop) and the files step runs.
function $gAfterList() {
  try {
    $gAfterRender();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped the drags' step after a patch list: " + $errorText(err));
  }
}

// What the membrane calls (jsgen-runtime-dom.js, `$gRun`): the problem with
// listening for a drag's event on a tag, the drag's tags alone for an
// unlisten, a `listen` and an `unlisten` of `lsc-drag`, and the step after
// each patch list.
$gRun = {
  __proto__: null,
  eventProblem: $gEventProblem,
  tagProblem: $gTagProblem,
  listen: $gListen,
  drop: $gDrop,
  afterRender: $gAfterList,
};
