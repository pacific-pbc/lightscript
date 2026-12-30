// First-field focus (`ui.focusFirstFieldIn`, an effect, and
// `ui.focusFirstField`, a node directive), carried after the page's own code
// only when it calls either (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`,
// part `"firstfield"`).
// It adds nothing to the membrane's base: it wraps `$mEventProblem`,
// `$mApply`, `$mPatchList` and `$pageReset` once as it loads, before any
// patch, as jsgen-runtime-painted.js does, so a page without it pays nothing.
//
// A request names a container: the effect's is `*` and the asking instance's
// scoped id, in `$pageFocusId` among the step's `ui.focus` ids (last wins);
// a directive's is the element whose `listen lsc-firstfield` the list
// carried (an `unlisten`, or the element's removal, drops it). Once a list
// applies whole, one request is tried: a `*` one in the slot, which this
// reads and clears; else none when the slot holds a plain `ui.focus` id, which
// `$pagePatch` focuses; else the last directive in patch order. Every other
// request of the list is spent with no move. Trying one: the container is in
// the root, focus is not already inside it, focus is free (`$mFocusFree`: on
// nothing, the body or in the root), and its first `input` (not
// `type=hidden`), `select` or `textarea` in document order that the page
// draws and that is not disabled or inert (`$mDrawn`; readonly counts) is
// focused once with `preventScroll`. Nothing waits for a later list.
//
// A list that stops or is refused tries nothing: its directive requests are
// dropped and the slot is left to lib/page, which keeps a `*` request for
// its redraw after a stop, as it keeps a `ui.focus` id, and empties it after
// a refusal. The list after the reset that follows a stopped list is the
// remount, whose `listen`s stand for directives already drawn, so they note
// nothing. After the reset that follows a stopped remount (lib/page gives
// up), the root is empty and the next list is a first mount, which asks.
const $ffOrigProblem = $mEventProblem;
const $ffOrigApply = $mApply;
const $ffOrigPatchList = $mPatchList;
const $ffOrigReset = $pageReset;
// The directive requests of the list being applied, in patch order: an
// `unlisten` or a removal leaves its entry, which `$mListens` and `dead`
// then pass over.
let $ffAsked = [];
// Whether the list being applied is the remount after a reset, and whether
// the last list was one.
let $ffRemount = false;
let $ffWas = false;
// Focus the first field of `box`, if the move may happen.
function $ffMove(box) {
  if (box === null || !$mInside($domRoot, box) || $mInside(box, $mActiveEl()) || !$mFocusFree()) return;
  const all = $apply($mQueryAll, box, ["input:not([type=hidden]), select, textarea"]);
  const n = $apply($domListLength, all, []);
  for (let i = 0; i < n; i++) {
    const el = $apply($domListItem, all, [i]);
    if ($mDrawn(el)) return $mFocusOn(el, true);
  }
}
$mEventProblem = function (tag, name, value) {
  if (name !== "lsc-firstfield") return $ffOrigProblem(tag, name, value);
  return value === "" ? "" : "lsc-firstfield takes no value";
};
$mApply = function (o) {
  $ffOrigApply(o);
  if (o.op === "listen" && o.name === "lsc-firstfield" && !$ffRemount) $ffAsked[$ffAsked.length] = $mGet($mById, o.id);
};
$mPatchList = function (patches) {
  const out = $ffOrigPatchList(patches);
  const asked = $ffAsked;
  $ffAsked = [];
  $ffWas = $ffRemount;
  $ffRemount = false;
  if (out !== null) return out;
  try {
    const id = $pageFocusId;
    if (typeof id === "string" && $mStarts(id, "*")) {
      $pageFocusId = null;
      const rest = $mCut(id, 1);
      if ($mIdOk(rest)) $ffMove($apply($domById, $domDocument, [$mPrefix + rest]));
    } else if (id === null || id === "") {
      // A `ui.focus` id wins, and `$pagePatch` focuses it; "" is the one
      // lib/page leaves after a refused list.
      for (let i = asked.length - 1; i >= 0; i--) {
        const info = asked[i];
        if (info && !info.dead && $mListens(info, "lsc-firstfield")) return $ffMove(info.node), out;
      }
    }
  } catch (e) {
    $domConsoleLine("lsc: a first-field focus failed: " + $errorText(e));
  }
  return out;
};
// The list after a reset is the remount, unless the list before the reset
// was one: then lib/page has given up and the next list is a first mount.
// The slot is left as it is.
$pageReset = function () {
  $ffOrigReset();
  $ffAsked = [];
  $ffRemount = !$ffWas;
};
