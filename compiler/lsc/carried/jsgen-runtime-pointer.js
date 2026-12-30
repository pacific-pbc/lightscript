// ---------------------------------------------------------------------
// The pointer runtime: the membrane's part that runs `ui.onPointer`. A page
// build carries this file after jsgen-runtime-dom.js only when the page's
// code calls `ui.onPointer` (js.lsc's `jsLazyPageRuntimes()`, part `"pointer"`; node_build.lsc), so
// a page with none ships none of it. It is the membrane's code, under the
// membrane's sink rules (tests/dom_membrane.rs), and reaches the membrane
// only through `$uRun`, which jsgen-runtime-dom.js declares null and the
// last statement here sets: with it null, the membrane refuses a patch that
// listens for a pointer event, as for any event it does not deliver.
//
// A node's own pointer events (`pointerdown`, `pointermove`, `pointerup`,
// `pointercancel`, `gotpointercapture`, `lostpointercapture`), each on the
// node itself while the view listens for it, so a page or a node that
// listens for none has no listener. A `pointerdown` listen whose value is
// `capture` captures each pointer that goes down on the node, in the
// browser's own `pointerdown` dispatch, before its record is queued: the
// pointer's later events then come to the node wherever it goes, until it
// is lifted or cancelled (the browser lets go then) or the view takes the
// capture off (a `pointerdown` listen without it, or an unlisten), when
// this lets go of every pointer the node holds. A patch to the node keeps
// it: the node is the same element. Moves are coalesced: at most one
// `pointermove` record a frame for each pointer on each node, its last,
// and every waiting move is queued, in the order they came, before the
// next record of another pointer event. Each
// record's value is "<phase> <pointer id> <primary 0|1> <button> <buttons>
// <client x> <client y> <x> <y> <width> <height>": the phase (`down`,
// `move`, `up`, `cancel`, `got`, `lost`), the event's own fields, the
// position in viewport CSS px to 1/100 px, the position from the node's
// border box's top left corner, and that box's size. Its key is the
// pointer's type (`mouse`, `touch`, `pen`) and its modifiers the event's.
// A `pointerdown` listen whose value has the word `menu` (`menu` or
// `capture menu`) also prevents the default of the `contextmenu` event that a
// mouse or pen right press on the node (or a Mac's Ctrl press) brings, wherever
// that event lands: Windows sends it at release, to what is under the pointer
// then. The press is noted at `pointerdown` (one note at a time) and the first
// `contextmenu` on the page, at a document listener, ends it, as does any press. A `contextmenu`
// with no such press before it (the Menu key, Shift+F10, a touch long press)
// keeps the browser's menu.
// The node whose press is noted for its context menu, or null; whether the
// document listener for `contextmenu` is on.
let $uNote = null;
let $uMenuHooked = false;
const $uPointerP = $mProto("PointerEvent");
const $uId = $mGetter($uPointerP, "pointerId");
const $uKind = $mGetter($uPointerP, "pointerType");
const $uPrimary = $mGetter($uPointerP, "isPrimary");
const $uButtons = $mGetter($mMouseP, "buttons");
const $uSet = $mMethod($domElementProto, "setPointerCapture");
const $uHas = $mMethod($domElementProto, "hasPointerCapture");
const $uRelease = $mMethod($domElementProto, "releasePointerCapture");
const $uApi = $uId !== undefined && $uKind !== undefined && $uSet !== null && $uHas !== null && $uRelease !== null;
const $uNoApi = "this browser has no pointer events with capture, which ui.onPointer needs";
// The phase each event's record starts with.
const $uPhases = {
  __proto__: null,
  pointerdown: "down",
  pointermove: "move",
  pointerup: "up",
  pointercancel: "cancel",
  gotpointercapture: "got",
  lostpointercapture: "lost",
};
// The nodes that listen, by id: each `{ info, on, capture, held }`, `held`
// the pointer ids it captured; how many there are, and the count at which
// the next listen sweeps out the removed ones (so a list of N rows costs
// O(N) to sweep in all, not O(N) on each listen). The moves waiting for a
// frame, by "<node id> <pointer id>", in the order they came, and whether
// a frame is asked for.
const $uNodes = $mMap();
let $uCount = 0;
let $uSweepAt = 64;
let $uMoves = $mMap();
let $uFrameAsked = false;

// A number as a record writes it: to 1/100, with no exponent (a CSS px
// position is never past 1e21) and no negative zero.
function $uNum(n) {
  const r = $mathRound(n * 100) / 100;
  return r === 0 ? "0" : $String(r);
}
function $uProblem(tag, name, value) {
  if ($uPhases[name] === undefined) return null;
  if (!$uApi) return $uNoApi;
  return value === "" || (name === "pointerdown" && (value === "capture" || value === "menu" || value === "capture menu")) ? "" : "a pointer listener takes no value but a pointerdown's capture and menu words";
}
// Queues every waiting move, in the order they came.
function $uFlush() {
  const moves = $uMoves;
  $uMoves = $mMap();
  $apply($mapForEachFn, moves, [
    (m) => {
      if (!m.info.dead && $mListens(m.info, "pointermove")) $mEnqueue("pointermove", m.info, m.value, false, m.kind, m.mods, 0, "");
    },
  ]);
}
function $uOnFrame() {
  $uFrameAsked = false;
  try {
    $uFlush();
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointer move: " + $errorText(err));
  }
}
function $uOn(st, e) {
  const info = st.info;
  const type = $apply($mType, e, []);
  if (info.dead || !$mListens(info, type)) return;
  const id = $apply($uId, e, []);
  const node = info.node;
  if (type === "pointerdown") {
    // Whether this press asks for the context menu that may follow it (a
    // mouse's or a pen's right button, or a Mac's Ctrl and main button),
    // for `consume_context_menu`; any press on the page clears the last one first.
    const btn = $apply($mButton, e, []);
    if (st.menu && $apply($uKind, e, []) !== "touch" && (btn === 2 || (btn === 0 && $mApple && $apply($mMouseCtrl, e, [])))) $uNote = st;
    else if ($uNote === st) $uNote = null;
  }
  if (type === "pointerdown" && st.capture) {
    // Synchronously, in the browser's own dispatch: a pointer that is no
    // longer active throws, and is simply not captured.
    try {
      $apply($uSet, node, [id]);
      $mPut(st.held, id, true);
    } catch (err) {
      // Not captured: its record still goes.
    }
  }
  const r = $apply($mRect, node, []);
  const left = $apply($mRectLeft, r, []);
  const top = $apply($mRectTop, r, []);
  const x = $apply($mClientX, e, []);
  const y = $apply($mClientY, e, []);
  const value =
    $uPhases[type] + " " + $String(id) + " " + ($apply($uPrimary, e, []) ? "1 " : "0 ") +
    $String($apply($mButton, e, [])) + " " + $String($apply($uButtons, e, [])) + " " +
    $uNum(x) + " " + $uNum(y) + " " + $uNum(x - left) + " " + $uNum(y - top) + " " +
    $uNum($apply($mRectRight, r, []) - left) + " " + $uNum($apply($mRectBottom, r, []) - top);
  const mods = {
    __proto__: null,
    shift: $apply($mMouseShift, e, []),
    alt: $apply($mMouseAlt, e, []),
    ctrl: $apply($mMouseCtrl, e, []),
    meta: $apply($mMouseMeta, e, []),
  };
  const kind = $String($apply($uKind, e, []));
  if (type === "pointermove" && $mFrame !== null) {
    // Each pointer's last move, after every other waiting move.
    const at = $String(info.id) + " " + $String(id);
    $mDrop($uMoves, at);
    $mPut($uMoves, at, { __proto__: null, info, value, kind, mods });
    if (!$uFrameAsked) {
      $uFrameAsked = true;
      $apply($mFrame, $mGlobal, [$uOnFrame]);
    }
    return;
  }
  $uFlush();
  if (type === "pointerup" || type === "pointercancel" || type === "lostpointercapture") $mDrop(st.held, id);
  $mEnqueue(type, info, value, false, kind, mods, 0, "");
}
// Any press on the page ends the note, before the pressed node (if it listens
// and asks) notes its own: a press that brought no `contextmenu` leaves nothing.
function $uEndNote() {
  $uNote = null;
}
// The first `contextmenu` after a noted press: prevented, wherever it lands,
// and the note ends. One with no note (a key's, a long press's) is left.
function $uOnMenu(e) {
  const st = $uNote;
  if (st === null) return;
  $uNote = null;
  if (!st.menu || st.info.dead) return;
  try {
    $apply($mPrevent, e, []);
  } catch (err) {
    $domConsoleLine("lsc: the membrane could not keep the context menu off: " + $errorText(err));
  }
}
// Lets go of every pointer the node captured.
function $uFree(st) {
  const held = st.held;
  st.held = $mMap();
  $apply($mapForEachFn, held, [
    (on, id) => {
      try {
        if ($apply($uHas, st.info.node, [id])) $apply($uRelease, st.info.node, [id]);
      } catch (err) {
        // A pointer that is gone is let go already.
      }
    },
  ]);
}
// Drops the waiting moves of the node `nodeId`.
function $uDropMoves(nodeId) {
  $apply($mapForEachFn, $uMoves, [
    (m, at) => {
      if (m.info.id === nodeId) $mDrop($uMoves, at);
    },
  ]);
}
// Forgets the node `id` holds.
function $uForget(id) {
  $mDrop($uNodes, id);
  $uCount -= 1;
}
// Forgets the nodes that were removed (the browser let go of their
// pointers), once their number has doubled since the last sweep; a move
// of one is dropped at its frame.
function $uSweep() {
  if ($uCount < $uSweepAt) return;
  $apply($mapForEachFn, $uNodes, [
    (st, id) => {
      if (st.info.dead) $uForget(id);
    },
  ]);
  $uSweepAt = $uCount * 2 + 64;
}
// A listen or unlisten of `name` on `info`, which the membrane has already
// put in or taken out of `info.events`: false for a name not a pointer's.
function $uListen(info, name, value, op) {
  if ($uPhases[name] === undefined) return false;
  $uSweep();
  let st = $mGet($uNodes, info.id);
  if (st !== undefined && st.info !== info) {
    // A removed node's, not yet swept.
    $uForget(info.id);
    st = undefined;
  }
  if (st === undefined) {
    if (op === "unlisten") return true;
    st = { __proto__: null, info, on: null, capture: false, menu: false, held: $mMap() };
    const mine = st;
    st.on = (e) => {
      try {
        $uOn(mine, e);
      } catch (err) {
        $domConsoleLine("lsc: the membrane dropped a pointer event: " + $errorText(err));
      }
    };
    $mPut($uNodes, info.id, st);
    $uCount += 1;
  }
  const node = info.node;
  if (op === "unlisten") $apply($mUnlisten, node, [name, st.on]);
  else $apply($mListen, node, [name, st.on]);
  if (name === "pointerdown") {
    // The value is `capture`, `menu` or `capture menu` (or empty): the first
    // letter says capture, the last says menu.
    const capture = op !== "unlisten" && value[0] === "c";
    if (!capture) $uFree(st);
    st.capture = capture;
    // `consume_context_menu`: the press is noted while the view says so.
    st.menu = op !== "unlisten" && (value === "menu" || value === "capture menu");
    if (st.menu && !$uMenuHooked && $domPage) {
      $uMenuHooked = true;
      $islandListen($domDocument, "contextmenu", $uOnMenu, true);
      $islandListen($domDocument, "pointerdown", $uEndNote, true);
    }
    if (!st.menu && $uNote === st) $uNote = null;
  }
  if (op === "unlisten" && name === "pointermove") $uDropMoves(info.id);
  let any = false;
  for (const n in $uPhases) if ($mListens(info, n)) any = true;
  if (!any) {
    $uFree(st);
    $uForget(info.id);
  }
  return true;
}

$uRun = {
  __proto__: null,
  eventProblem: $uProblem,
  listen: $uListen,
};
