// ---------------------------------------------------------------------
// The child runtime: the membrane's part that runs lsc/ui's `ui.scrollToChild`
// (`lsc-scroll` with a child spec; `keep` holds the alignment through
// resizes until the reader acts by hand) and `ui.onChildAt` (`lsc-childat`:
// the child the scroller rests on, with the runtime putting back a swipe the
// view does not answer). A page build carries this file after
// jsgen-runtime-scroll.js only when the page's code calls `ui.scrollToChild`
// or makes a `ui.ChildAt` (js.lsc's `jsLazyPageRuntimes()`, part `"child"`), so a page that only
// scrolls ships none of it. It is the membrane's code, under the membrane's
// sink rules (tests/dom_membrane.rs), and reaches the scroll runtime only
// through `$sKd`, which the last statement here sets.
//
// A scroll by child (`ui.scrollToChild`), "<cx|cy> <index> <start|center> <s|i>
// <request> <keep 0|1>", aligns the index-th element child of the scroller to
// the start or center of its box on the axis, on the same terms as a pixel
// scroll; with keep it also aligns again, at once, whenever the scroller or
// a child it held at the time changes size, until the reader scrolls by
// hand (a wheel, touch, pointer or key gesture followed by a scroll) or the next
// request, and again once the view answers a swipe. A child listener
// (`lsc-childat`, `ui.onChildAt`), "<x|y> <start|center>", sends the index of
// the child nearest that edge once the scroll has been still for 8 frames,
// never for one the runtime's own alignment ended on. With a scroll by
// child on the same element, a swipe the view has not answered with a new
// spec (index or request) within 3 frames of that record is put back, at
// once, to the child the spec names; a spec for another child by then
// aligns that one at once.
//
const $sRO = typeof globalThis.ResizeObserver === "function" ? globalThis.ResizeObserver : null;
const $sROP = $mProto("ResizeObserver");
const $sRObserve = $mMethod($sROP, "observe");
const $sRDisconnect = $mMethod($sROP, "disconnect");
const $sRectLeft = $mGetter($mRectP, "left");
const $sRectTop = $mGetter($mRectP, "top");
const $sRectWidth = $mGetter($mRectP, "width");
const $sRectHeight = $mGetter($mRectP, "height");
const $sUserEvents = ["wheel", "touchstart", "pointerdown", "keydown"];
// A scroll by child, "<cx|cy> <index> <start|center> <s|i> <request> <keep>".
function $sChildSpec(parts) {
  const axis = $mGet(parts.m, 0);
  const align = $mGet(parts.m, 2);
  const how = $mGet(parts.m, 3);
  const keep = $mGet(parts.m, 5);
  if (axis !== "cx" && axis !== "cy") return null;
  if (!$mWhole($mGet(parts.m, 1), 0, 10000) || !$mWhole($mGet(parts.m, 4), 0, 1000000)) return null;
  if (align !== "start" && align !== "center") return null;
  if ((how !== "s" && how !== "i") || (keep !== "0" && keep !== "1")) return null;
  return {
    __proto__: null,
    child: true,
    axis: axis === "cx" ? "x" : "y",
    index: $Number($mGet(parts.m, 1)),
    request: $mGet(parts.m, 4),
    align,
    smooth: how === "s",
    keep: keep === "1",
  };
}

// Where the scroller's start edge is from `child`'s on `axis`, less what
// `align` leaves: 0 when the child sits aligned.
function $sOffset(n, child, axis, align) {
  const r = $apply($mRect, n, []);
  const c = $apply($mRect, child, []);
  const x = axis === "x";
  let d = x
    ? $apply($sRectLeft, c, []) - $apply($sRectLeft, r, [])
    : $apply($sRectTop, c, []) - $apply($sRectTop, r, []);
  if (align === "center") {
    const room = x ? $apply($sGetClientWidth, n, []) - $apply($sRectWidth, c, []) : $apply($sGetClientHeight, n, []) - $apply($sRectHeight, c, []);
    d -= room / 2;
  }
  return d;
}

function $sChildAt(n, index) {
  let c = $apply($mFirstEl, n, []);
  for (let i = 0; c !== null && i < index; i++) c = $apply($mNextEl, c, []);
  return c;
}

// The state this file keeps on a scroller (`st.kd`), made when a scroll by
// child or a child listener first comes: the scroll by child held (`kid`), its
// resize observer (`ro`, `first` until its start-up delivery is seen), the
// reader's gesture frames (`gest`) and whether the reader scrolled since
// (`user`, `userOn`), the child listener (`cat`), the index last aligned or
// sent (`index`), the frames the scroll has still to be still (`settle`) at
// the position last seen (`pos`), the frames left before an unanswered swipe
// is put back (`back`), and the frames in which a settle is the runtime's own
// alignment ending (`own`), and where the last instant alignment put the
// scroller until the next scroll event (`aim`, -1 for none, -2 once reached).
function $kState(st) {
  if (st.kd !== null) return st.kd;
  const kd = {
    __proto__: null,
    kid: null,
    ro: null,
    first: false,
    gest: 0,
    user: false,
    userOn: null,
    cat: null,
    index: -1,
    settle: 0,
    pos: -1,
    back: 0,
    own: 0,
    lay: 0,
    aim: -1,
  };
  kd.userOn = () => {
    kd.gest = 30;
    $sSchedule(st);
  };
  st.kd = kd;
  return kd;
}

// Aligns child `k.index`, smoothly or at once; the index is then the one
// the child listener already knows, and the scroll that follows is the
// runtime's own.
function $sAlign(st, k, smooth) {
  const n = st.info.node;
  const c = $sChildAt(n, k.index);
  if (c === null) return;
  const d = $sOffset(n, c, k.axis, k.align);
  const x = k.axis === "x";
  const at = $apply(x ? $sGetLeft : $sGetTop, n, []);
  const room = x
    ? $apply($sGetWidth, n, []) - $apply($sGetClientWidth, n, [])
    : $apply($sGetHeight, n, []) - $apply($sGetClientHeight, n, []);
  let to = at + d;
  if (to > room) to = room;
  if (to < 0) to = 0;
  // Where an instant alignment puts the scroller: a scroll that ends there is ours.
  st.kd.aim = smooth && !$sReduced() ? -1 : to;
  const opts = { __proto__: null, behavior: smooth && !$sReduced() ? "smooth" : "instant" };
  if (x) opts.left = to;
  else opts.top = to;
  $apply($sScrollTo, n, [opts]);
  st.kd.index = k.index;
  // A scroll event follows only when the position changes (the target clamped to the
  // scroller's room): only then is there an own end to skip.
  if (to - at > 0.5 || at - to > 0.5) st.kd.own = 150;
  st.touched = true;
  $sSchedule(st);
}

function $sKeepOff(st) {
  const kd = st.kd;
  if (kd.ro !== null) {
    $apply($sRDisconnect, kd.ro, []);
    kd.ro = null;
  }
  for (let i = 0; i < $sUserEvents.length; i++) {
    $apply($mUnlisten, st.info.node, [$sUserEvents[i], kd.userOn, $sPassive]);
  }
}

// A new scroll by child: aligned now, and held if it keeps.
function $sKid(st, g) {
  const kd = $kState(st);
  $sKeepOff(st);
  kd.kid = g;
  kd.user = false;
  kd.gest = 0;
  kd.back = 0;
  // The reader's scrolls reach `$kMoved` through the scroll listener, which a keep needs too.
  if (g.keep) $sWatch(st);
  $sAlign(st, g, g.smooth);
  if (!g.keep || $sRO === null || $sRObserve === null) return;
  const n = st.info.node;
  for (let i = 0; i < $sUserEvents.length; i++) {
    $apply($mListen, n, [$sUserEvents[i], kd.userOn, $sPassive]);
  }
  // An observer reports each element it starts on once: that first delivery
  // is not a resize, and an alignment then would cut a smooth scroll short.
  kd.first = true;
  kd.ro = new $sRO(() => {
    if (kd.first) {
      kd.first = false;
      return;
    }
    if (st.info.dead || kd.user || kd.kid !== g) return;
    // The browser may clamp the position itself as the box or cards change size:
    // a scroll in the next frames, with no gesture, is the layout's, not a swipe.
    if (kd.gest === 0) kd.lay = 3;
    $sSchedule(st);
    try {
      $sAlign(st, g, false);
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped a child alignment: " + $errorText(e));
    }
  });
  $apply($sRObserve, kd.ro, [n]);
  let c = $apply($mFirstEl, n, []);
  while (c !== null) {
    $apply($sRObserve, kd.ro, [c]);
    c = $apply($mNextEl, c, []);
  }
}

// The child nearest the child listener's edge, sent when it is not the one
// last aligned or sent, and the scroll was not the runtime's own ending.
function $sSettled(st) {
  const kd = st.kd;
  const n = st.info.node;
  const k = kd.cat;
  let best = -1;
  let at = 0;
  let c = $apply($mFirstEl, n, []);
  for (let i = 0; c !== null; i++) {
    const d = $sOffset(n, c, k.axis, k.align);
    const a = d < 0 ? -d : d;
    if (best < 0 || a < best) {
      best = a;
      at = i;
    }
    c = $apply($mNextEl, c, []);
  }
  if (kd.own > 0) {
    // The end of an alignment the runtime made, which may stop short of its
    // child (the last cards of a box that holds several): not a swipe.
    kd.own = 0;
    return;
  }
  if (best < 0 || at === kd.index) return;
  kd.index = at;
  $mEnqueue("lsc-childat", st.info, "" + at, false, "", null, 0, "");
  if (kd.kid !== null) {
    kd.back = 3;
    $sSchedule(st);
  }
}

// A child listener's "<x|y> <start|center>", or null.
function $sCatSpec(value) {
  const parts = $mList();
  $mEachWord(value, (w) => {
    $mAdd(parts, w);
    return true;
  });
  if (parts.n !== 2) return null;
  const axis = $mGet(parts.m, 0);
  const align = $mGet(parts.m, 1);
  if ((axis !== "x" && axis !== "y") || (align !== "start" && align !== "center")) return null;
  return { __proto__: null, axis, align };
}

function $sPos(st) {
  return st.kd.cat.axis === "x" ? $apply($sGetLeft, st.info.node, []) : $apply($sGetTop, st.info.node, []);
}

// What the scroll runtime asks of this file, when a scroller has state: the
// frames of the reader's gesture and of the runtime's own alignment, the
// put-back of a swipe the view did not answer, and the settled child told
// to the app.
function $kFrame(st) {
  const kd = st.kd;
  if (kd.gest > 0) {
    kd.gest--;
    $sSchedule(st);
  }
  if (kd.lay > 0) {
    kd.lay--;
    $sSchedule(st);
  }
  if (kd.own > 0 && kd.cat === null) kd.own = 0;
  if (kd.own > 0) {
    kd.own--;
    $sSchedule(st);
  }
  if (kd.back > 0) {
    kd.back--;
    if (kd.back === 0 && kd.kid !== null && !st.info.dead) $sAlign(st, kd.kid, false);
    else $sSchedule(st);
  }
  if (kd.settle > 0 && kd.cat !== null) {
    const now = $sPos(st);
    if (now === kd.pos) kd.settle--;
    else {
      kd.settle = 8;
      kd.pos = now;
    }
    if (kd.settle === 0) $sSettled(st);
    else $sSchedule(st);
  }
}

// A scroll event: the settle count starts, and a scroll that follows the
// reader's gesture (not a tap or key that scrolled nothing) is the reader's.
function $kMoved(st) {
  const kd = st.kd;
  kd.settle = 8;
  // An instant alignment's scroll (the layout's clamp joined to it, or a tap's
  // frames) ends at its aim: ours, whatever the gesture or resize frames say.
  // One that ends elsewhere is the reader's (a key or find-in-page too).
  // One alignment gives one aim, spent by the first scroll after it (-2: it was reached, and
  // a scroll after that is not the alignment's).
  const a = kd.aim;
  let aimed = false;
  kd.aim = -1;
  if (a >= 0 && kd.kid !== null) {
    const d = $apply(kd.kid.axis === "x" ? $sGetLeft : $sGetTop, st.info.node, []) - a;
    aimed = d < 1 && d > -1;
    if (aimed) kd.aim = -2;
  }
  if (!aimed && a !== -1) kd.own = 0;
  if (aimed) {
    if (kd.gest > 0 || kd.lay > 0) kd.own = 150;
  } else if (kd.gest > 0) {
    kd.user = true;
    kd.own = 0;
  }
}

// A child listener on the element: true when `value` is one.
function $kListen(st, value) {
  const c = $sCatSpec(value);
  if (c === null) return false;
  $kState(st).cat = c;
  return true;
}

// Lets go of the scroll by child, the listener, or both, and of the state
// when nothing is left.
function $kDrop(st, which) {
  const kd = st.kd;
  if (kd.kid !== null && which !== "cat") {
    $sKeepOff(st);
    kd.kid = null;
  }
  if (which !== "kid") kd.cat = null;
  if (kd.kid === null && kd.cat === null) st.kd = null;
}

// A spec under the request the scroller already holds: only the child the
// view now holds, which a resize keeps aligned. True when it was one.
function $kSame(st, g) {
  const kd = st.kd;
  if (kd === null || kd.kid === null || kd.kid.request !== g.request) return false;
  kd.kid.index = g.index;
  kd.kid.axis = g.axis;
  kd.kid.align = g.align;
  // The view answered, however late: the child it holds is the one shown,
  // and a keep that a swipe stopped holds again.
  kd.back = 0;
  kd.user = false;
  if (g.index !== kd.index) $sAlign(st, kd.kid, false);
  return true;
}

$sKd = {
  __proto__: null,
  spec: $sChildSpec,
  cat: $sCatSpec,
  kid: $sKid,
  listen: $kListen,
  drop: $kDrop,
  frame: $kFrame,
  moved: $kMoved,
  same: $kSame,
};
