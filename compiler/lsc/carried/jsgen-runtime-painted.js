// A paint observation (`ui.onPainted`, the `on_painted:` label), carried after
// the page's own code only when it calls it (compiler/lsc/js.lsc's
// `jsLazyPageRuntimes()`, part `"painted"`). It adds nothing to the membrane's base: it wraps
// `$mEventProblem`, `$mApply`, `$mPatchList` and `$mForget` once as it loads,
// before any patch, as jsgen-runtime-imgload.js does, so a page without it
// pays nothing.
//
// An element that listens for `lsc-painted` (any element the membrane holds;
// lsc/ui's check allows it on HTML elements only; its value is the
// caller's token, 1 to 128 of `A-Za-z0-9_-`) sends that event once for each
// time it listens, a `listen` with another token counting as a new time. The
// observation starts once the patch list that carried the `listen` is
// applied: it asks for an animation frame, and in that frame for another, and
// the event is sent from the second. The first frame is the one the commit
// was rendered in, so the second begins after it: this is an observation
// that a frame followed the commit, not a guarantee of what the user sees (a
// background tab draws no frames, so nothing is sent until it is shown). A
// page with no `requestAnimationFrame` sends once the list is applied.
// Dropping the listener, a `listen` with a new token, or removing the element
// cancels both pending frames, so a stale observation never sends.
// An element's record, `info.pt`, is the pending observation or undefined.
// The membrane accepts a `listen` of any token of 0 to 128 of those
// characters, because an `unlisten` is checked as a `listen` is; lsc/ui's
// check refuses an empty one.
const $pFrame = $mFrame;
const $pUnframe = typeof globalThis.cancelAnimationFrame === "function" ? globalThis.cancelAnimationFrame : null;
const $pOrigProblem = $mEventProblem;
const $pOrigApply = $mApply;
const $pOrigPatchList = $mPatchList;
const $pOrigForget = $mForget;
// The observations asked for in the patch list being applied, started once it
// is done, and the ones whose frames are pending.
let $pAsked = [];
let $pLive = [];
function $pStop(t) {
  if (t.done) return;
  t.done = true;
  if ($pUnframe !== null) {
    if (t.f1 !== 0) $apply($pUnframe, $mGlobal, [t.f1]);
    if (t.f2 !== 0) $apply($pUnframe, $mGlobal, [t.f2]);
  }
  t.f1 = 0;
  t.f2 = 0;
  const rest = [];
  for (let i = 0; i < $pLive.length; i++) if ($pLive[i] !== t) rest[rest.length] = $pLive[i];
  $pLive = rest;
}
function $pCancel(info) {
  const t = info.pt;
  if (t === undefined) return;
  info.pt = undefined;
  $pStop(t);
}
function $pSend(t) {
  $pStop(t);
  const info = t.info;
  if (info.dead || info.pt !== t || !$mListens(info, "lsc-painted")) return;
  info.pt = undefined;
  $mEnqueue("lsc-painted", info, "", false, "", null, 0, "");
}
function $pBegin(t) {
  if (t.done) return;
  if (t.info.dead) {
    $pCancel(t.info);
    return;
  }
  if ($pFrame === null) {
    $pSend(t);
    return;
  }
  $pLive[$pLive.length] = t;
  t.f1 = $apply($pFrame, $mGlobal, [
    () => {
      t.f1 = 0;
      if (t.done) return;
      t.f2 = $apply($pFrame, $mGlobal, [
        () => {
          t.f2 = 0;
          try {
            $pSend(t);
          } catch (e) {
            $domConsoleLine("lsc: the membrane dropped a paint observation: " + $errorText(e));
          }
        },
      ]);
    },
  ]);
}
// The token is held to a short word (up to 128 of `A-Za-z0-9_-`) for the reason lsc/ui's
// check gives: the membrane validates a listen's value against a fixed shape, as it does
// an animation's name (up to 64). A longer token is refused with this message, in the
// membrane as in `ui.check`.
$mEventProblem = function (tag, name, value) {
  if (name !== "lsc-painted") return $pOrigProblem(tag, name, value);
  return $mWordOf(value, 0, 128) ? "" : "a paint token is 1 to 128 letters, digits, _ or -";
};
$mApply = function (o) {
  $pOrigApply(o);
  if ((o.op !== "listen" && o.op !== "unlisten") || o.name !== "lsc-painted") return;
  const info = o.id === 0 ? undefined : $mGet($mById, o.id);
  if (info === undefined || info === null) return;
  $pCancel(info);
  if (o.op === "listen") {
    const t = { __proto__: null, info, f1: 0, f2: 0, done: false };
    info.pt = t;
    $pAsked[$pAsked.length] = t;
  }
};
$mPatchList = function (patches) {
  const out = $pOrigPatchList(patches);
  const list = $pAsked;
  $pAsked = [];
  for (let i = 0; i < list.length; i++) {
    try {
      $pBegin(list[i]);
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped a paint observation: " + $errorText(e));
    }
  }
  return out;
};
// A removed element's pending frames are cancelled with it.
$mForget = function (node) {
  $pOrigForget(node);
  for (let i = $pLive.length - 1; i >= 0; i--) {
    const t = $pLive[i];
    if (t.info.dead) $pCancel(t.info);
  }
};
