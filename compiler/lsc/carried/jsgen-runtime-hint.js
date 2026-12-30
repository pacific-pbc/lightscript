// The hint runtime: a hint's trigger listeners, delays and show and hide
// (`ui.hintFor`), carried after the page's own code only when it calls
// `ui.hintFor` (jsgen-runtime-dom.js declares `$hRun`, which this sets; the
// state `$mHint` and `$mHintQuiet` stay there, which placement and focus
// moves read).
// A pointer's kind, where it went, the event's stop, and the frame a delay is
// counted in cancelled: read once, as the membrane reads its own.
const $mPointerType = $mGetter($mProto("PointerEvent"), "pointerType");
const $mMouseRelated = $mGetter($mMouseP, "relatedTarget");
const $mStopProp = $mMethod($mEventP, "stopPropagation");
const $mUnframe = typeof globalThis.cancelAnimationFrame === "function" ? globalThis.cancelAnimationFrame : null;
// Hints: a popover with `ui.hintFor`, a
// tooltip, which the membrane shows and hides itself, never the model. It
// is a manual popover in the top layer, placed by its trigger as a
// popup is, and never on the stack of layers: it opens and closes no
// layer, and the layer it sits in decides what is inert. Its listeners
// go on only once a hint is in the view, so a page with none runs none of
// this. The delays are the same for every hint, so every tooltip on our
// pages behaves alike:
// - A mouse or pen pointer must rest on the trigger this long before its
//   hint shows, so that a pointer crossing a toolbar shows none: the
//   hint's own `delay` (`ui.hintFor`), 300 ms unless the view says; Radix's
//   default is 700 ms and the platforms' about 500. Focus shows at once.
// - Once one hint has shown, the next shows at once if it closed less
//   than this ago, so that moving along a toolbar reads each button's
//   (the "skip delay" Radix and macOS use).
const $mHintSkipMs = 300;
// - The pointer has this long to cross the gap from the trigger to the
//   hint, which stays while the pointer is over it (WCAG 2.2 SC 1.4.13,
//   "hoverable").
const $mHintGraceMs = 100;
// The hints in the view, by node id; the one shown, and the one whose
// show delay runs; that delay or the grace, counted in frames; whether the
// pointer is over the shown one's trigger or the hint, and whether
// keyboard focus is on its trigger; the trigger a press or Escape
// dismissed, which shows no hint until the pointer (a `pointerleave` on the
// trigger itself) or focus leaves it, or it leaves the page;
// and when a hint last closed.
const $mHints = $mMap();
let $mHintListening = false;
let $mHintNext = null;
let $mHintTimer = null;
let $mHintHover = false;
let $mHintFocus = false;
let $mHintAway = null;
// The trigger id (`anchor`) of the hint a dismissal (Escape, press, Enter,
// Space) closed, of the waiting hint (`$mHintAfter`) Escape dropped, or of the
// hint pending or last under the pointer when Escape came with nothing shown: it
// opens by no pointerover until a real `pointermove`, or a `pointerleave` of
// that trigger out of the page (no related element) (another trigger is not
// held: a move onto it fires its pointerover before its pointermove).
let $mHintStill = null;
// The hint whose trigger the pointer last came onto and has not left: Escape
// holds it closed even where nothing shows (it just closed under the pointer).
let $mHintLast = null;
// The hint whose trigger's pointerover the hold turned away, with that
// pointerover's position: the pointermove that comes with it (same position)
// answers it, as a move onto a trigger fires its pointerover first. A later
// move, even a pixel, does not (a hit-test flicker brings no pointermove).
let $mHintHeld = null;
let $mHintHeldAt = "";
let $mHintClosedAt = -1000000;

// `info` is a hint now: in the table, owned, and listened for.
function $mHintAdd(info) {
  // Armed once, when the node first becomes a hint: not by each later
  // write of its value (a model flipping `open`).
  if (!info.hint) info.hintFresh = true;
  info.hint = true;
  $mPut($mHints, info.id, info);
  $mHintOwn(info);
  if ($mHintListening) return;
  $mHintListening = true;
  $islandListen($domDocument, "pointerover", $mHintOnOver, true);
  $islandListen($domDocument, "pointerout", $mHintOnOut, true);
  $islandListen($domDocument, "pointerleave", $mHintOnLeave, true);
  $islandListen($domDocument, "pointermove", $mHintOnMove, true);
  $islandListen($domDocument, "pointerdown", $mHintOnDown, true);
  $islandListen($domDocument, "focusin", $mHintOnFocus, true);
  $islandListen($domDocument, "focusout", $mHintOnBlur, true);
  // Before the layers' Escape ($mOnEscape) and the root's keys.
  $islandListen($domDocument, "keydown", $mHintOnKey, true);
}
// `info` is no hint now: hidden, and out of the table.
function $mHintDrop(info) {
  if (info === $mHint || info === $mHintNext) $mHintHideNow();
  info.hint = false;
  if ($mGet($mHints, info.id) === info) $mDrop($mHints, info.id);
}
// A hint's popover is the membrane's from the start: no layer op ever
// comes for it, and it is held closed against any page style until it
// shows.
function $mHintOwn(info) {
  const L = info.layer;
  if (!info.hint || L === null || L.kind !== "popover") return;
  L.owned = true;
  if (!L.open) $mHold(info);
}
// The hint whose trigger is `node` or holds it, or null.
function $mHintAt(node) {
  if (!$mInside($domRoot, node)) return null;
  for (let n = node; n !== null && n !== $domRoot; n = $apply($mParent, n, [])) {
    if ($mInfo(n) === null || $apply($mNodeType, n, []) !== 1) continue;
    const id = $apply($domGetAttribute, n, ["id"]);
    if (typeof id !== "string" || !$mStarts(id, $mPrefix)) continue;
    const want = $mCut(id, $mPrefix.length);
    let found = null;
    $apply($mapForEachFn, $mHints, [
      (h) => {
        if (found === null && !h.dead && h.anchor === want) found = h;
      },
    ]);
    if (found !== null) return found;
  }
  return null;
}
// Whether hint `h` cannot show now by trigger `a`: its trigger is not in
// the view, is disabled or inert, or the page does not draw it; the hint
// is not in the view; the layer that holds them is closed; or an open
// modal they are outside makes them inert.
function $mHintBlocked(h, a) {
  if (h.dead || !h.hint || h.layer === null || h.layer.kind !== "popover") return true;
  if (a === null || !$mInside($domRoot, a) || !$mInside($domRoot, h.node)) return true;
  if ($apply($mMatches, a, [":disabled"]) || $apply($mClosest, a, ["[inert]"]) !== null) return true;
  if (!$mVisible(a)) return true;
  const around = $mUp($apply($mParent, h.node, []), (i) => i.layer !== null);
  if (around !== null && !around.layer.open) return true;
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x !== undefined && x.layer.modal && x.layer.open) return !$mInside(x.node, a);
  }
  return false;
}
// Whether focus is on trigger `a`, or in it, and the browser shows it
// (`:focus-visible`): a keyboard's, not a tap's or a click's.
function $mHintFocused(a) {
  const at = $mActiveEl();
  if (at === null || !$mInside(a, at)) return false;
  try {
    return $apply($mMatches, at, [":focus-visible"]) === true;
  } catch (e) {
    // An engine without `:focus-visible` shows no hint on focus.
    return false;
  }
}
function $mHintStop() {
  if ($mHintTimer === null) return;
  const t = $mHintTimer;
  $mHintTimer = null;
  if ($mUnframe !== null) $apply($mUnframe, $mGlobal, [t.frame]);
}
// Runs `f` at the first frame `ms` from now, in place of any delay that
// runs. A page in the background draws no frames, and no pointer rests
// on it either; its delay ends when it is shown again.
function $mHintLater(ms, f) {
  $mHintStop();
  if ($mFrame === null) return;
  const t = { __proto__: null, due: $pageNowMs() + ms, frame: 0 };
  const tick = () => {
    if ($mHintTimer !== t) return;
    if ($pageNowMs() < t.due) {
      t.frame = $apply($mFrame, $mGlobal, [tick]);
      return;
    }
    $mHintTimer = null;
    try {
      f();
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped a hint's delay: " + $errorText(e));
    }
  };
  $mHintTimer = t;
  t.frame = $apply($mFrame, $mGlobal, [tick]);
}
// Whether the view controls hint `h`: `ui.hintFor(id, open: ...)`.
function $mHintControlled(h) {
  return h.hintCtl === "open" || h.hintCtl === "shut";
}
// Set while the membrane shows or hides a hint for the view's sake (its
// `open`, its `default_open`, its trigger going), not the user's.
let $mHintForce = false;
// The hint whose show waits for the view to close the one it holds open.
let $mHintAfter = null;
function $mHintHideNow() {
  const was = $mHintForce;
  $mHintForce = true;
  try {
    $mHintHide();
  } finally {
    $mHintForce = was;
  }
}
function $mHintShowNow(h) {
  const was = $mHintForce;
  $mHintForce = true;
  try {
    $mHintShow(h);
  } finally {
    $mHintForce = was;
  }
}
// The user asks for hint `h` open or closed: the view hears it, whose
// `open` decides.
function $mHintAsk(h, open) {
  if ($mListens(h, "openchange")) $mEnqueue("openchange", h, "", open, "", null, 0, "");
}
// After each list: a controlled hint shows or hides as its `open` says, and
// one with `default_open` shows once, as it comes.
function $mHintSync() {
  // A dismissed trigger that a list took out of the page holds no dismissal:
  // no `pointerleave` comes for it.
  if ($mHintAway !== null && !$apply($mConnected, $mHintAway, [])) $mHintAway = null;
  const todo = [];
  $apply($mapForEachFn, $mHints, [
    (h) => {
      if (!h.dead && h.hint) todo.push(h);
    },
  ]);
  for (let i = 0; i < todo.length; i++) {
    const h = todo[i];
    // Focus that was on the trigger before the hint was bound (a dialog's
    // autofocus) fired no focusin the listener saw: show it once now.
    if (h.hintFresh) {
      const a = $mAnchorEl(h);
      if (a !== null) {
        h.hintFresh = false;
        const at = $mActiveEl();
        if (at !== null && $mHint !== h && $mHintAt(at) === h && a !== $mHintAway && $mHintFocused(a)) {
          $mHintShow(h);
          if ($mHint === h) $mHintFocus = true;
        }
      }
    }
    // One hint shows at a time: one the view holds open is not taken over
    // by another, and `default_open` shows only where none shows.
    const held = $mHint !== null && $mHint.hintCtl === "open";
    // The view has answered the user's ask, and left the hint shut: the ask
    // is over, so a later open of the view's own is not the user's.
    if (h.hintAsked === true && h.hintCtl === "shut" && h.hintAskAt < $mHead) h.hintAsked = false;
    if (h.hintCtl === "open" && $mHint !== h && !held) $mHintShowNow(h);
    else if (h.hintCtl === "shut" && $mHint === h) $mHintHideNow();
    else if (h.hintCtl === "dopen" && !h.hintInit) {
      // Its one chance: where it cannot show as it binds (another hint
      // shows, or it already showed for the focus on its trigger), it
      // does not show later, with nobody on it.
      h.hintInit = true;
      if ($mHint === null) $mHintShowNow(h);
    }
  }
  const next = $mHintAfter;
  if (next !== null && $mHint === null) {
    $mHintAfter = null;
    const a = next.dead || !next.hint ? null : $mAnchorEl(next);
    if (a !== null && ($mHintFocused(a) || $apply($mMatches, a, [":hover"]) === true)) $mHintShow(next);
  }
}
// The console line for a hint whose trigger is not in the view.
function $mHintLost(h) {
  $domConsoleLine("lsc: a hint's trigger \"" + h.anchor + "\" is not in the view, so the hint does not show");
}
// Shows hint `h` now, in place of the one shown.
function $mHintShow(h) {
  $mHintStop();
  $mHintNext = null;
  if ($mHint === h) return;
  // A hint the view controls never shows itself: the user's ask goes to
  // the view (`ui.onOpenChange`), and its next `open` shows it.
  if ($mHintControlled(h) && !$mHintForce) {
    if (h.hintCtl === "shut") {
      h.hintAskAt = $mTail;
      $mHintAsk(h, true);
      if (h.hintAsked !== true) $mAsked.push(h);
      h.hintAsked = true;
    }
    return;
  }
  if ($mHint !== null) $mHintHide();
  if ($mHint !== null) {
    // The view holds that one open: it was asked to close, and this one
    // shows once it has, if its trigger still has the pointer or focus.
    $mHintAfter = h;
    return;
  }
  const a = $mAnchorEl(h);
  if (a === null) {
    $mHintLost(h);
    return;
  }
  if ($mHintBlocked(h, a)) return;
  const L = h.layer;
  L.open = true;
  $mUnhold(h);
  if ($mNative(h)) {
    try {
      $apply($mShowPopover, h.node, [{ __proto__: null, source: a }]);
    } catch (e) {
      L.open = false;
      $mHold(h);
      $domConsoleLine("lsc: a hint could not show: " + $errorText(e));
      return;
    }
  }
  $mHint = h;
  $mHintHover = false;
  $mHintFocus = $mHintFocused(a);
  $mPlace(h);
  // A hint the view opened for the user's ask, which came late: the pointer
  // or focus that asked may have left already, and no leave event is left
  // to come. Where neither is on the trigger or the hint, it asks to close
  // after the grace. One the view opened on its own is left to the view.
  const asked = h.hintAsked === true;
  h.hintAsked = false;
  if (asked && h.hintCtl === "open") {
    let over = false;
    try {
      over = $apply($mMatches, a, [":hover"]) === true || $apply($mMatches, h.node, [":hover"]) === true;
    } catch (e) {
      over = false;
    }
    if (over) $mHintHover = true;
    else if (!$mHintFocus) $mHintLeave();
  }
}
// Hides the shown hint, and stops the one whose delay runs.
function $mHintHide() {
  $mHintStop();
  $mHintNext = null;
  const h = $mHint;
  if (h === null) return;
  if ($mHintControlled(h) && !$mHintForce) {
    $mHintAsk(h, false);
    return;
  }
  $mHint = null;
  $mHintHover = false;
  $mHintFocus = false;
  $mHintClosedAt = $pageNowMs();
  const L = h.layer;
  if (L === null) return;
  L.open = false;
  try {
    if ($mNative(h) && $mPopoverOpen(h)) $apply($mHidePopover, h.node, []);
  } catch (e) {
    // Out of the page, it shows nothing either way.
  }
  $mHold(h);
}
// After each list and each layer that opens or closes: the shown hint
// hides at once when it cannot show now.
function $mHintCheck() {
  const h = $mHint;
  if (h === null) return;
  if (h.layer === null || !h.layer.open || $mHintBlocked(h, $mAnchorEl(h))) $mHintHideNow();
}
// Hides the hint after the grace, unless the pointer or focus is back.
function $mHintLeave() {
  $mHintLater($mHintGraceMs, () => {
    if (!$mHintHover && !$mHintFocus) $mHintHide();
  });
}
// The pointer really moved: a dismissed hint may open again, by the next pointerover or,
// where the hold turned this trigger's pointerover away (`$mHintHeld`), by the move that
// came with it. A hit-test change under a still pointer fires no pointermove, so it opens
// nothing, whatever cleared `$mHintAway`; only a pointerleave out of the page
// (`$mHintOnLeave`) also lets it open.
function $mHintPos(e) {
  return $apply($mClientX, e, []) + "," + $apply($mClientY, e, []);
}
function $mHintOnMove(e) {
  if ($mHintStill === null) return;
  const still = $mHintStill;
  const held = $mHintHeld;
  $mHintStill = null;
  $mHintHeld = null;
  if (held === null || held.anchor !== still) return;
  try {
    if ($mHintAt($apply($mTarget, e, [])) === held && $mHintPos(e) === $mHintHeldAt) $mHintOnOver(e);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointermove event: " + $errorText(err));
  }
}
// A mouse or pen pointer came onto an element: its trigger's hint shows
// after the delay (at once within the skip delay), and the shown one
// stays while the pointer is on its trigger or on it. A touch shows none.
function $mHintOnOver(e) {
  try {
    const target = $apply($mTarget, e, []);
    const kind = $mPointerType === undefined ? "" : $apply($mPointerType, e, []);
    if (kind !== "mouse" && kind !== "pen") return;
    if ($mHint !== null && $mInside($mHint.node, target)) {
      $mHintHover = true;
      $mHintStop();
      return;
    }
    const h = $mHintAt(target);
    $mHintLast = h;
    if (h === null) return;
    if (h === $mHint) {
      $mHintHover = true;
      $mHintStop();
      return;
    }
    if ($mHintStill === h.anchor) {
      $mHintHeld = h;
      $mHintHeldAt = $mHintPos(e);
      return;
    }
    const a = $mAnchorEl(h);
    if (a === null || a === $mHintAway || h === $mHintNext) return;
    const show = () => {
      $mHintShow(h);
      if ($mHint === h) $mHintHover = true;
    };
    if ($mHint !== null || $pageNowMs() - $mHintClosedAt < $mHintSkipMs) {
      show();
      return;
    }
    $mHintNext = h;
    $mHintLater(h.delay, () => {
      if ($mHintNext === h) show();
    });
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointerover event: " + $errorText(err));
  }
}
// A pointer left an element: once it has left both the trigger and the
// hint, the delay stops, or the hint hides after the grace.
function $mHintOnOut(e) {
  try {
    const target = $apply($mTarget, e, []);
    const to = $mMouseRelated === undefined ? null : $apply($mMouseRelated, e, []);
    if ($mHintLast !== null) {
      const la = $mAnchorEl($mHintLast);
      if (la === null || ($mInside(la, target) && !$mInside(la, to))) $mHintLast = null;
    }
    const h = $mHint !== null ? $mHint : $mHintNext;
    if (h === null) return;
    const a = $mAnchorEl(h);
    const within = (n) => n !== null && ((a !== null && $mInside(a, n)) || $mInside(h.node, n));
    if (!within(target) || within(to)) return;
    $mHintHover = false;
    if (h === $mHintNext) {
      $mHintStop();
      $mHintNext = null;
      return;
    }
    if (!$mHintFocus) $mHintLeave();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointerout event: " + $errorText(err));
  }
}
// A `pointerleave` of the dismissed trigger itself (not a child's): `$mHintAway`
// goes, so focus may show its hint again. `$mHintStill` goes only on a leave
// out of the page (no related element): no pointermove need reach the page
// after it, and the re-entry's pointerover comes first. A leave with a related
// element also fires when a layer opens over a still pointer or the layout
// moves, so it keeps the hold. A `pointerover` or `pointerout` alone (they also
// fire as the hit-test target changes under a still pointer) clears nothing.
function $mHintOnLeave(e) {
  try {
    const target = $apply($mTarget, e, []);
    const to = $mMouseRelated === undefined ? null : $apply($mMouseRelated, e, []);
    if ($mHintAway !== null && target === $mHintAway) $mHintAway = null;
    if ($mHintStill !== null && to === null) {
      const h = $mHintAt(target);
      if (h !== null && h.anchor === $mHintStill && $mAnchorEl(h) === target) {
        $mHintStill = null;
        $mHintHeld = null;
      }
    }
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointerleave event: " + $errorText(err));
  }
}
// A press on a trigger, by any pointer, hides its hint at once, and it
// shows none until the pointer or focus leaves the trigger and comes
// back: a click that opens a menu or a dialog leaves no hint over it.
function $mHintOnDown(e) {
  try {
    const target = $apply($mTarget, e, []);
    if ($mHint !== null && $mInside($mHint.node, target)) return;
    const h = $mHintAt(target);
    if (h === null) return;
    $mHintAway = $mAnchorEl(h);
    $mHintStill = h.anchor;
    $mHintHeld = null;
    if (h === $mHint || h === $mHintNext) $mHintHide();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointerdown event: " + $errorText(err));
  }
}
// Keyboard focus the user moved to a trigger (`:focus-visible`, so not a
// tap's) shows its hint at once; focus the membrane moved shows none.
function $mHintOnFocus(e) {
  try {
    if ($mHintQuiet || $mApplying) return;
    const h = $mHintAt($apply($mTarget, e, []));
    if (h === null) return;
    const a = $mAnchorEl(h);
    if (a === null || a === $mHintAway || !$mHintFocused(a)) return;
    $mHintShow(h);
    if ($mHint === h) $mHintFocus = true;
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a focusin event: " + $errorText(err));
  }
}
// Focus left a trigger: the hint hides after the grace unless the pointer
// is on the trigger or the hint. Focus the user moves off a dismissed
// trigger lets it show its hint again.
function $mHintOnBlur(e) {
  try {
    const target = $apply($mTarget, e, []);
    const to = $apply($mRelated, e, []);
    const away = $mHintAway;
    const mine = $mHintQuiet || $mApplying;
    if (!mine && away !== null && $mInside(away, target) && !$mInside(away, to)) $mHintAway = null;
    const h = $mHint;
    if (h === null) return;
    const a = $mAnchorEl(h);
    if (a === null || !$mInside(a, target) || $mInside(a, to) || $mInside(h.node, to)) return;
    $mHintFocus = false;
    if (!$mHintHover) $mHintLeave();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a focusout event: " + $errorText(err));
  }
}
// Escape while a hint shows closes only the hint, and goes no further: a
// menu or a dialog under it stays open and focus stays put. Enter or
// Space on a trigger is a press.
function $mHintOnKey(e) {
  try {
    const key = $apply($mKey, e, []);
    if (key === "Escape") {
      const bad = $apply($mPrevented, e, []) || $apply($mComposing, e, []) || $apply($mKeyCode, e, []) === 229;
      if ($mHint === null) {
        // Nothing shows, so nothing is swallowed (a dialog beneath hears the Escape). A hint
        // waiting in its delay, or the trigger the pointer is on (it may just have closed
        // there), is held like a shown one, so the hit-test pointerover under a still
        // pointer does not show it.
        const hold = $mHintNext !== null ? $mHintNext : $mHintLast;
        const a = hold === null || hold.dead || bad ? null : $mAnchorEl(hold);
        let on = hold === $mHintNext;
        try {
          on = on || $apply($mMatches, a, [":hover"]) === true;
        } catch (x) {}
        const m = $mKeyMods(e);
        if (a !== null && on && !(m.shift || m.alt || m.ctrl || m.meta)) {
          $mHintAway = a;
          $mHintStill = hold.anchor;
          $mHintHeld = null;
        }
        $mHintHide();
        return;
      }
      if (bad) return;
      const mods = $mKeyMods(e);
      if (mods.shift || mods.alt || mods.ctrl || mods.meta) return;
      // Only a trigger the pointer or focus is on is held: no pointerleave or blur would come for another.
      const sa = $mAnchorEl($mHint);
      let on = false;
      try {
        on = $apply($mMatches, sa, [":hover,:focus-within"]) === true;
      } catch (x) {}
      $mHintAway = on ? sa : null;
      // A hint that waits for the view to close the shown one (its trigger had the
      // pointer or focus) is dropped with it: its trigger is held in the shown one's place.
      const next = $mHintAfter;
      $mHintAfter = null;
      $mHintStill = (next === null ? $mHint : next).anchor;
      $mHintHeld = null;
      $mHintHide();
      $apply($mPrevent, e, []);
      if ($mStopProp !== null) $apply($mStopProp, e, []);
      return;
    }
    if (key !== "Enter" && key !== " ") return;
    const h = $mHintAt($apply($mTarget, e, []));
    if (h === null) return;
    $mHintAway = $mAnchorEl(h);
    $mHintStill = h.anchor;
    $mHintHeld = null;
    if (h === $mHint || h === $mHintNext) $mHintHide();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a hint's key: " + $errorText(err));
  }
}

// What the membrane calls (jsgen-runtime-dom.js, `$hRun`): a node that is a
// hint now or no longer is, its popover owned, the shown hint hidden at once,
// and a hint whose trigger is gone.
$hRun = {
  __proto__: null,
  add: $mHintAdd,
  drop: $mHintDrop,
  own: $mHintOwn,
  hideNow: $mHintHideNow,
  lost: $mHintLost,
  check: $mHintCheck,
  sync: $mHintSync,
};
