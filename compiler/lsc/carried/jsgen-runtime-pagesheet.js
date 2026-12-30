// The page sheet runtime (`ui.sheet(page: true)`, and a contained sheet's
// `lock_scroll: true`), carried
// after the page's own code only when it calls `ui.sheet` (compiler/lsc/js.lsc's
// `jsLazyPageRuntimes()`, part `"pagesheet"`). jsgen-runtime-dom.js declares `$qRun`, which this
// sets: without it the membrane refuses `sheet="page"` and `sheet="lock"`, so
// a layer is a page sheet, or a contained sheet that locks the scroll, only on
// a page that carries this. The membrane keeps a page sheet's
// flag, its scroll lock and the calls into this file (its width-drop close
// among them, `drop`); this file holds its open
// and close (`aria-modal`, the manual popover), the `inert` it lends along
// its path, its `CloseWatcher`, the focus move after it hides with focus in
// it, and the press outside and focus it keeps in. It also judges a `sheet`
// value other than none (`attr`), and takes or gives back an open contained
// sheet's scroll lock as `lock_scroll` changes (`sheet`); the membrane takes
// and gives back that lock as the sheet opens and closes. The membrane's budget
// (tests/dom_membrane.rs) counts none of it; its own is
// `PAGE_SHEET_BUDGET_GZIPPED`.
// A page sheet's lends, counted over the page's islands: element to its
// own `inert` and how many open page sheets lend it, so that one island's
// close leaves another's lend in place.
function $mPageLends() {
  const rec = $islandsShared();
  const m = rec.pageLent;
  if (m !== null && typeof m === "object") {
    try {
      $apply($weakMapGetFn, m, [rec]);
      return m;
    } catch (e) {
      // Not a WeakMap of ours: a fresh one below.
    }
  }
  rec.pageLent = new $WeakMapCtor();
  return rec.pageLent;
}
// Whether a text node holds more than white space.
function $mInk(t) {
  const d = $apply($mData, t, []);
  for (let i = 0; i < d.length; i++) {
    const c = d.charCodeAt(i);
    if (c !== 32 && c !== 9 && c !== 10 && c !== 12 && c !== 13) return true;
  }
  return false;
}
// An open page sheet: each element beside its path up to `body`'s
// children is lent `inert`, each given back its own state after. Bare
// text there `inert` cannot cover: one console line, naming the element
// that holds it (ui.check refuses it).
function $mLendPage(info) {
  const L = info.layer;
  // Lent again after each list: the console line goes at the open only.
  const first = L.lent === null;
  if (first) L.lent = $mList();
  const lends = $mPageLends();
  const body = $mBodyEl();
  let bare = null;
  let n = info.node;
  for (let frame = $apply($mParent, n, []); frame !== null; frame = $apply($mParent, n, [])) {
    for (let c = $apply($mFirst, frame, []); c !== null; c = $apply($mNext, c, [])) {
      if (c === n) continue;
      const t = $apply($mNodeType, c, []);
      if (t === 3) {
        if (bare === null && $mInk(c)) bare = frame;
        continue;
      }
      if (t !== 1) continue;
      const here = $apply($weakMapGetFn, $mLentBy, [c]);
      // A contained sheet of this island lent it: inert already.
      if (here !== undefined && typeof here.count !== "number") continue;
      let lent = $apply($weakMapGetFn, lends, [c]);
      if (lent === undefined) {
        lent = { __proto__: null, had: $apply($mHasAttr, c, ["inert"]), count: 0 };
        $apply($weakMapSetFn, lends, [c, lent]);
        $apply($domSetAttribute, c, ["inert", ""]);
      }
      if (here === undefined) {
        lent.count++;
        $apply($weakMapSetFn, $mLentBy, [c, lent]);
        $mAdd(L.lent, c);
      }
    }
    if (frame === body) break;
    n = frame;
  }
  if (bare !== null && first) {
    const id = $apply($domGetAttribute, bare, ["id"]);
    $domConsoleLine("lsc: bare text in <" + $apply($domLocalName, bare, []) + (id ? " id=" + id : "") + "> beside the way to a page sheet stays outside its `inert`: wrap it in a `span`");
  }
}
function $mReturnPage(info) {
  const L = info.layer;
  if (L.lent === null) return;
  const lends = $mPageLends();
  for (let i = 0; i < L.lent.n; i++) {
    const c = $mGet(L.lent.m, i);
    $apply($mWeakDelete, $mLentBy, [c]);
    const lent = $apply($weakMapGetFn, lends, [c]);
    if (lent === undefined) continue;
    lent.count = typeof lent.count === "number" && lent.count > 0 ? lent.count - 1 : 0;
    if (lent.count > 0) continue;
    $apply($mWeakDelete, lends, [c]);
    if (!lent.had) $apply($mRemoveAttr, c, ["inert"]);
  }
  L.lent = null;
}
// A page sheet's `CloseWatcher`, where the
// browser has one: a phone's back gesture closes it, as `showModal` would
// have it, and a manual popover does not. None with `ui.dismissible(false)`.
// Escape's keydown, which the membrane prevents, sends no close request,
// and whichever comes first shuts the sheet and destroys the watcher, so
// the view hears one `ui.onClose`.
const $mCloseWatcherCtor = (() => {
  try {
    const c = globalThis.CloseWatcher;
    return typeof c === "function" ? c : null;
  } catch (e) {
    return null;
  }
})();
function $mWatchClose(info) {
  const L = info.layer;
  if ($mCloseWatcherCtor === null || info.dismissible === false || L.watcher) return;
  try {
    const w = new $mCloseWatcherCtor();
    w.onclose = () => {
      try {
        if (L.watcher !== w) return;
        L.watcher = null;
        if (L.open && info.dismissible !== false) $mShut(info, true, true);
      } catch (err) {
        $domConsoleLine("lsc: the membrane dropped a close request: " + $errorText(err));
      }
    };
    L.watcher = w;
  } catch (e) {
    L.watcher = null;
  }
}
// An open page sheet's `ui.dismissible` changed: its watcher follows, as
// Escape reads the flag at each press.
function $mRewatch(info) {
  const L = info.layer;
  if (L === null || L === undefined || !L.page || !L.open) return;
  if (info.dismissible === false) $mUnwatchClose(info);
  else $mWatchClose(info);
}
function $mUnwatchClose(info) {
  const L = info.layer;
  const w = L.watcher;
  if (!w) return;
  L.watcher = null;
  try {
    w.destroy();
  } catch (e) {
    // Gone already.
  }
}
// A page sheet goes up: `aria-modal`, and a manual popover in the top
// layer where the engine has the Popover API.
function $mPageUp(info) {
  const n = info.node;
  $apply($domSetAttribute, n, ["aria-modal", "true"]);
  if (!$mPopoverApi) return;
  $apply($domSetAttribute, n, ["popover", "manual"]);
  try {
    $apply($mShowPopover, n, []);
  } catch (e) {
    // It did not open: nothing of it stays.
    $apply($mRemoveAttr, n, ["aria-modal"]);
    $apply($mRemoveAttr, n, ["popover"]);
    throw e;
  }
}
function $mPageDown(info) {
  const n = info.node;
  $apply($mRemoveAttr, n, ["aria-modal"]);
  if (!$mPopoverApi || !$apply($mHasAttr, n, ["popover"])) return;
  try {
    $apply($mHidePopover, n, []);
  } catch (e) {
    // Shut already: nothing to hide.
  }
  $apply($mRemoveAttr, n, ["popover"]);
}
// Page sheets that hid with focus in them as the view made them one
// (a width change back to the
// phone's with focus in the column): after the list, focus goes to the
// sheet's `ui.returnFocusTo` target, else to the nearest drawn ancestor
// that takes it, never to the body.
let $mHideMoves = $mList();
function $mMoveHidden() {
  const moves = $mHideMoves;
  $mHideMoves = $mList();
  for (let i = 0; i < moves.n; i++) {
    const info = $mGet(moves.m, i);
    const L = info.layer;
    if (L === null || !L.page || L.open) continue;
    const n = info.node;
    const active = $mActiveEl();
    if (!(active === null || active === $mBodyEl() || $mInside(n, active))) continue;
    const to = info.returnTo ? $apply($domById, $domDocument, [$mPrefix + info.returnTo]) : null;
    if (to !== null && $mInside($domRoot, to) && !$mInside(n, to) && $mTakesFocus(to, true)) continue;
    for (let el = $apply($mParent, n, []); el !== null; el = el === $domRoot ? null : $apply($mParent, el, [])) {
      if ($mTakesFocus(el, true)) break;
    }
  }
}
// A press outside an open page sheet. Its
// page is `inert`, so a press's target is an ancestor of the sheet: the
// runtime tells outside by where the press is. It notes the press at
// `pointerdown` (the membrane's `$mOnPress` asks `$qRun.press`), stamps its
// `pointerup`, keeps focus in at `mousedown` and `focusin`, and closes the
// sheet at the press's `click`, which it swallows.
const $mPointerIdOf = $mGetter($mProto("PointerEvent"), "pointerId");
const $mTimeStamp = $mGetter($mEventP, "timeStamp");
// Its own stop: the hint runtime declares `$mStopProp`, and one module
// holds both, where a second `const` would stop the page at load.
const $qStop = $mMethod($mEventP, "stopPropagation");
let $mPageNote = null;
function $mStamp(e) {
  return typeof $mTimeStamp === "function" ? $apply($mTimeStamp, e, []) : 0;
}
function $mPointerOf(e) {
  try {
    return typeof $mPointerIdOf === "function" ? $apply($mPointerIdOf, e, []) : -1;
  } catch (err) {
    // A click that is no PointerEvent.
    return -1;
  }
}
// The open page sheet that is the newest layer no modal blocks, or null.
function $mTopPage() {
  const t = $mTop();
  return t !== null && t.layer.page && t.layer.open ? t : null;
}
function $mNotePagePress(e, target) {
  const s = $mTopPage();
  if (s === null) return;
  // A second pointer while one is down is not noted.
  if ($mPageNote !== null && $mPageNote.up < 0 && $mPageNote.id !== $mPointerOf(e)) return;
  const out = !$mInside(s.node, target) && $mOutside(e, s.node);
  $mPageNote = { __proto__: null, info: s, id: $mPointerOf(e), out, up: -1 };
}
function $mOnPageMouseDown(e) {
  try {
    const s = $mTopPage();
    if (s !== null && !$mInside(s.node, $apply($mTarget, e, []))) $apply($mPrevent, e, []);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a mousedown event: " + $errorText(err));
  }
}
function $mOnPageFocusIn(e) {
  try {
    const s = $mTopPage();
    if (s === null || $mRefocusing) return;
    const target = $apply($mTarget, e, []);
    const L = s.layer;
    if ($mInside(s.node, target)) {
      L.lastIn = target;
      return;
    }
    const last = L.lastIn;
    if (last && $apply($mConnected, last, []) && $mInside(s.node, last)) $mRefocus(last);
    else $mFirstFocus(s.node, true);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a focusin event: " + $errorText(err));
  }
}
function $mOnPageClick(e) {
  try {
    const note = $mPageNote;
    if (note === null) return;
    $mPageNote = null;
    // A note ends 1 s after its pointerup with no click: it closes nothing.
    if (note.up >= 0 && $mStamp(e) - note.up > 1000) return;
    const id = $mPointerOf(e);
    if (id >= 0 && note.id >= 0 && id !== note.id) return;
    const s = note.info;
    if ($mInside(s.node, $apply($mTarget, e, []))) return;
    $apply($mPrevent, e, []);
    $apply($qStop, e, []);
    const L = s.layer;
    if (!note.out || !$mOutside(e, s.node) || $apply($mButton, e, []) !== 0) return;
    if (L === null || !L.page || !L.open || $mTopPage() !== s || s.dismissible === false) return;
    $mShut(s, true, true);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a click event: " + $errorText(err));
  }
}
function $mOnPageRelease(e) {
  const note = $mPageNote;
  if (note !== null && note.up < 0) note.up = $mStamp(e);
}
// The browser took the touch (a pan, a zoom): no click comes.
function $mOnPageCancel() {
  $mPageNote = null;
}
$qRun = {
  __proto__: null,
  open: (info) => {
    $mLendPage(info);
    $mWatchClose(info);
  },
  close: (info) => {
    $mUnwatchClose(info);
    $mPageDown(info);
    $mReturnPage(info);
  },
  up: $mPageUp,
  lend: $mLendPage,
  settle: () => {
    if ($mHideMoves.n > 0) $mMoveHidden();
  },
  // A `sheet` value the membrane does not take itself (`$mAttrProblem`):
  // `page`, which is a div or a section, as check.lsc says, or a contained
  // sheet's `lock` (`ui.sheet(lock_scroll: true)`).
  attr: (tag, value) =>
    value === "lock" ? "" : value !== "page" ? "sheet takes no value but page or lock" : tag === "aside" ? "a page sheet is a div or a section" : "",
  // A sheet's `sheet` attribute set or changed. A page sheet set as one
  // while closed with focus in it (thought experiment 7): focus moves after
  // the list.
  sheet: (info, n, value) => {
    const L = info.layer;
    if (L.page) {
      if (!L.open && $mInside(n, $mActiveEl())) $mAdd($mHideMoves, info);
      return;
    }
    // A contained sheet's `ui.sheet(lock_scroll:)` (`"lock"` or `""`): an
    // open one takes or gives back the modal scroll lock there and then,
    // and nothing else; a closed one takes it as it opens (`$mOpened`) and
    // gives it back as it closes (`$mClosed`), whatever closes it.
    L.lock = value === "lock";
    if (!L.open || L.locked === L.lock) return;
    L.locked = L.lock;
    if (L.lock) $mLock();
    else $mUnlock();
  },
  // A page sheet the view stops drawing as one while it is open (a width
  // change): its modal state goes in one step, focus stays where it is,
  // and the view hears `ui.onClose` once (Option 1 item 6).
  drop: (info) => {
    $mShut(info, false, false);
    $mReport(info);
  },
  rewatch: $mRewatch,
  press: $mNotePagePress,
  mount: () => {
    $islandListen($domDocument, "pointerup", $mOnPageRelease, true);
    $islandListen($domDocument, "pointercancel", $mOnPageCancel, true);
    $islandListen($domDocument, "mousedown", $mOnPageMouseDown, true);
    $islandListen($domDocument, "focusin", $mOnPageFocusIn, true);
    $islandListen($domDocument, "click", $mOnPageClick, true);
  },
};
