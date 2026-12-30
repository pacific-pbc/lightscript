// A layer's closing presence (`ui.exitMotion`, `ui.onExited`), carried after
// the page's own code only when it calls either (compiler/lsc/js.lsc's
// `jsLazyPageRuntimes()`, part `"exit"`). jsgen-runtime-dom.js declares `$xRun`, which this sets
// to `$xStart` and `$mShutNow` asks (a native popover would leave the top
// layer); the end of this file wraps `$mUnhold` (a layer shows), `$mHold`
// (a closed layer would hide), `$mShownOpen` and `$mEventProblem`, so the
// membrane's base carries one line of it (its budget, tests/dom_membrane.rs).
//
// The close is the membrane's as ever, at once: the stack, the scroll lock,
// focus and the records (one `toggle` or `close`) go when the layer closes.
// For a layer the view owns (`ui.open`) that listens for `lsc-exit`, only
// the hiding waits: the layer is `inert` (no input, no Tab, no
// accessibility) with `data-state="closed"` while its exit plays, and the
// membrane holds it (`display: none`, `hidden`, or out of the top layer)
// at the first frame with no finite animation or transition running on it
// or in it, the frame of its `animationend` or `transitionend`, or at the
// 1 s cap (so that a paused or stalled animation cannot leave an inert
// layer drawn over the page), whichever comes first. With nothing running once
// `data-state="closed"` applies (no such style, a zero duration, the layer
// not drawn), under `prefers-reduced-motion: reduce`, or with no frames
// (no `requestAnimationFrame`), it hides at once. Opening it again while
// its exit plays ends the exit with no hide and no `ui.onExited`.
//
// A layer's `exit`: undefined while it may not play one (never shown since
// this loaded, or its exit is over), 0 while it is open and may, and its
// exit's token while it plays one.
const $xEffect = $mGetter($mProto("Animation"), "effect");
const $xTiming = $mMethod($mProto("AnimationEffect"), "getComputedTiming");
const $xSubtree = { __proto__: null, subtree: true };
// The longest time left, in ms, of the finite animations and transitions
// running (or paused) on `n` or in it: 0 when none is.
function $xLeft(n) {
  if ($mGetAnimations === null || $mPlayState === undefined || $xEffect === undefined || $xTiming === null) return 0;
  const list = $apply($mGetAnimations, n, [$xSubtree]);
  let left = 0;
  for (let i = 0; i < list.length; i++) {
    const a = list[i];
    const state = $apply($mPlayState, a, []);
    if (state !== "running" && state !== "paused") continue;
    const effect = $apply($xEffect, a, []);
    if (effect === null) continue;
    const t = $apply($xTiming, effect, []);
    // One that repeats forever (a spinner in the panel) never ends: it
    // keeps no exit.
    const end = t.endTime;
    if (typeof end !== "number" || !(end < Infinity)) continue;
    const at = typeof t.localTime === "number" ? t.localTime : 0;
    if (end - at > left) left = end - at;
  }
  return left;
}
function $xReduced() {
  if ($mMatchMedia === null || $mMediaMatches === undefined) return false;
  return $apply($mMediaMatches, $apply($mMatchMedia, $mGlobal, ["(prefers-reduced-motion: reduce)"]), []) === true;
}
// `ui.onExited`'s message for an exit that hid at once: at the next frame
// once every record already queued has been taken, unless the layer opened
// again before it (its `seq` moved on).
function $xLater(info) {
  const L = info.layer;
  const seq = L.seq;
  const at = $mTail;
  const send = () => {
    if (info.dead || $domState === 3 || L.open || L.seq !== seq || !$mListens(info, "lsc-exit")) return;
    if ($mFrame !== null && $mHead < at) {
      $apply($mFrame, $mGlobal, [send]);
      return;
    }
    $mEnqueue("lsc-exit", info, "", false, "", null, 0, "");
  };
  if ($mFrame === null) send();
  else $apply($mFrame, $mGlobal, [send]);
}
// A layer is to hide: whether its exit plays, so that the hold waits.
function $xStart(info) {
  const L = info.layer;
  if (L.exit !== 0) return L.exit !== undefined;
  L.exit = undefined;
  if (!L.owned || !$mListens(info, "lsc-exit")) return false;
  const n = info.node;
  let had = true;
  try {
    $apply($domSetAttribute, n, ["data-state", "closed"]);
    if ($mFrame !== null && !$xReduced()) {
      had = $apply($mHasAttr, n, ["inert"]);
      if (!had) $apply($domSetAttribute, n, ["inert", ""]);
      // The animations as `data-state="closed"` starts them (the call
      // brings style up to date).
      if ($xLeft(n) > 0) {
        const t = { __proto__: null, had, due: $pageNowMs() + 1000 };
        L.exit = t;
        const tick = () => {
          if (L.exit !== t || info.dead) return;
          // A native popover the browser took out of the top layer itself
          // (its opener pressed again, a light dismiss) ends its exit
          // there, and its message waits until every record already queued
          // (such as that press's click) has been taken: a press that opens
          // it again then sends no `lsc-exit`. An exit whose animation ends
          // while records are queued waits the same way.
          const gone = L.kind === "popover" && $mNative(info) && !$mPopoverOpen(info);
          let more = false;
          try {
            more = !gone && $pageNowMs() < t.due && $xLeft(n) > 0;
          } catch (e) {
            $domConsoleLine("lsc: the membrane cut a layer's exit short: " + $errorText(e));
          }
          if (more) $apply($mFrame, $mGlobal, [tick]);
          else $xEnd(info, true, gone || $mHead < $mTail);
        };
        $apply($mFrame, $mGlobal, [tick]);
        return true;
      }
    }
  } catch (e) {
    $domConsoleLine("lsc: the membrane hid a layer without its exit: " + $errorText(e));
  }
  if (!had) $apply($mRemoveAttr, n, ["inert"]);
  $xLater(info);
  return false;
}
// Ends the exit `info` plays, if any: `done`, hidden now and reported (at
// the next frame when `later`, unless it opened again by then); else it
// opened again, and stays shown.
function $xEnd(info, done, later) {
  const L = info.layer;
  const t = L.exit;
  if (t === undefined || t === 0) return;
  L.exit = undefined;
  const n = info.node;
  if (!t.had) $apply($mRemoveAttr, n, ["inert"]);
  if (!done) return;
  try {
    // A native popover stayed in the top layer for its exit.
    if (L.kind === "popover" && $mNative(info) && $mPopoverOpen(info)) $apply($mHidePopover, n, []);
  } catch (e) {
    // Out of the page: it shows nothing either way.
  }
  $xHold(info);
  if (later) $xLater(info);
  else if (!info.dead && $mListens(info, "lsc-exit")) $mEnqueue("lsc-exit", info, "", false, "", null, 0, "");
}
// A layer is to show: an exit it plays ends, it may play its next one,
// and `data-state` says so.
function $xOpen(info) {
  const L = info.layer;
  const n = info.node;
  const t = L.exit;
  $xEnd(info, false);
  // A native popover still in the top layer from its exit leaves it first,
  // so that it shows again as any opening does. Its hide holds it (`$mHold`
  // from beforetoggle), which `$mUnhold` then takes off.
  if (t !== undefined && t !== 0 && L.kind === "popover" && $mNative(info) && $mPopoverOpen(info)) {
    try {
      $apply($mHidePopover, n, []);
    } catch (e) {
      // Out of the page: the opening says what is wrong.
    }
  }
  L.exit = 0;
  if (L.owned && $mListens(info, "lsc-exit")) $apply($domSetAttribute, n, ["data-state", "open"]);
}
// The membrane's own steps this takes part in, wrapped once as it loads,
// before any patch: so a page without it pays nothing in the membrane but
// the `$xRun` line of `$mShutNow`. Each wrapped step is a function
// declaration of jsgen-runtime-dom.js, whose every caller reads the binding
// as it calls.
const $xHold = $mHold;
const $xUnhold = $mUnhold;
const $xShown = $mShownOpen;
const $xProblem = $mEventProblem;
// A closed layer would hide: not while its exit plays.
$mHold = function (info) {
  if (!$xStart(info)) $xHold(info);
};
// A layer shows: its exit, if any, ends first.
$mUnhold = function (info) {
  $xOpen(info);
  $xUnhold(info);
};
// A native popover playing its exit is closed, though still in the top layer.
$mShownOpen = function (info) {
  return !info.layer.exit && $xShown(info);
};
$mEventProblem = function (tag, name, value) {
  if (name !== "lsc-exit") return $xProblem(tag, name, value);
  return value === "" ? "" : name + " takes no value";
};
$xRun = $xStart;
