// An image's outcome (`ui.onImageLoad`, the `on_load:` label), carried after
// the page's own code only when it makes a `ui.ImageLoad` (compiler/lsc/js.lsc's
// `jsLazyPageRuntimes()`, part `"imgload"`). It adds nothing to the membrane's base: it wraps
// `$mEventProblem`, `$mApply`, `$mBroken` and `$mPatchList` once as it loads,
// before any patch, as jsgen-runtime-exit.js does, so a page without it pays
// nothing.
//
// An `img` that listens for `lsc-imgready` and `lsc-imgfailed` sends exactly
// one of them for each `src` it has while it listens: `lsc-imgready` once the
// image has decoded (`decode()`; where there is none, its load event with a
// width above zero), `lsc-imgfailed` once it cannot be shown (the membrane's
// own `fetch` of its path failed, a load error, a decode that rejects, or,
// where there is no decode, an image that is complete with no width). A patch that sets or clears `src`
// starts a new generation: what the old one had pending (a load, a decode, a
// fetch) is dropped, so nothing of it reaches the new `src`. Dropping the
// listeners starts a new generation too, and so does listening again, which
// settles the `src` once more. An empty or missing `src`, or an element
// removed (`info.dead`) before it settles, sends nothing.
//
// An image's record, `info.il`, is undefined until it listens: its
// generation, whether it listens, and whether this generation has sent.
const $iDecode = $mMethod($mImgP, "decode");
const $iOrigProblem = $mEventProblem;
const $iOrigApply = $mApply;
const $iOrigBroken = $mBroken;
const $iOrigPatchList = $mPatchList;
// The images a patch list touched, settled once the list is applied.
let $iDirty = [];
let $iListening = false;
function $iOn(info) {
  return $mListens(info, "lsc-imgready") || $mListens(info, "lsc-imgfailed");
}
// The image whose `src` the page set, as it shows now: `fetch` still
// to answer (the membrane writes the blob when it does, and the load event
// follows), `src` there, or none.
// The blob of the path before it stays on the image until the new path's
// arrives (`info.ilOld`, written when `src` is set), so it is not an answer.
function $iPending(info) {
  return info.want !== null && (info.blob === null || info.blob === info.ilOld);
}
function $iHasSrc(info) {
  const v = $apply($domGetAttribute, info.node, ["src"]);
  return typeof v === "string" && v !== "";
}
function $iSend(info, il, gen, name) {
  if (info.dead || il.gen !== gen || il.sent || !$mListens(info, name)) return;
  il.sent = true;
  $mEnqueue(name, info, "", false, "", null, 0, "");
}
// The image is shown or not, as it stands: decode it if it is, else wait.
function $iSettle(info) {
  const il = info.il;
  if (il === undefined || il.sent || info.dead || !il.on || !$iHasSrc(info)) return;
  const gen = il.gen;
  // The fetch of this path already failed, while the old path's blob still shows.
  if (info.want !== null && info.ilBad === info.want) {
    $iSend(info, il, gen, "lsc-imgfailed");
    return;
  }
  if ($iPending(info)) return;
  const n = info.node;
  if (!$apply($mImgDone, n, [])) return;
  const wide = $apply($mImgWidth, n, []) > 0;
  if ($iDecode === null) {
    $iSend(info, il, gen, wide ? "lsc-imgready" : "lsc-imgfailed");
    return;
  }
  let asked = null;
  try {
    asked = $apply($iDecode, n, []);
  } catch (e) {
    asked = null;
  }
  if (asked === null) {
    $iSend(info, il, gen, wide ? "lsc-imgready" : "lsc-imgfailed");
    return;
  }
  // `decode` rejects for a broken image, or for one whose `src` changed
  // meanwhile; the generation tells the two apart. An image with no width
  // (an SVG with no size) is decided by its decode. A rejection for an image
  // that is complete with a width does not unshow it: it is ready.
  $mThen(asked, [
    () => $iSend(info, il, gen, "lsc-imgready"),
    () => {
      const shown = $apply($mImgDone, n, []) && $apply($mImgWidth, n, []) > 0;
      $iSend(info, il, gen, shown ? "lsc-imgready" : "lsc-imgfailed");
    },
  ]);
}
function $iEvent(e) {
  try {
    const target = $apply($mTarget, e, []);
    const info = $mInfo(target);
    if (info === null || info.il === undefined || info.tag !== "img") return;
    if ($apply($mType, e, []) === "load") {
      $iSettle(info);
      return;
    }
    // An error of the painted path, or of one whose `fetch` is to follow,
    // is not the end: the membrane tries `fetch` once ($mHandle).
    const il = info.il;
    if (info.native !== null || $iPending(info) || il.sent || !il.on || !$iHasSrc(info)) return;
    $iSend(info, il, il.gen, "lsc-imgfailed");
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped an image's outcome: " + $errorText(err));
  }
}
// The generation moves on, and the image is settled once the list is done.
function $iNew(info) {
  let il = info.il;
  if (il === undefined) il = info.il = { __proto__: null, gen: 0, on: false, sent: false };
  il.gen++;
  il.sent = false;
  il.on = $iOn(info);
  if (il.on) $iDirty[$iDirty.length] = info;
  if (il.on && !$iListening && $domRoot !== null) {
    $iListening = true;
    $islandListen($domRoot, "load", $iEvent, true);
    $islandListen($domRoot, "error", $iEvent, true);
  }
}
$mEventProblem = function (tag, name, value) {
  if (name !== "lsc-imgready" && name !== "lsc-imgfailed") return $iOrigProblem(tag, name, value);
  if (tag !== "img") return name + " is only for an image";
  return value === "" ? "" : name + " takes no value";
};
$mApply = function (o) {
  if (o.op === "attr" || o.op === "clear") {
    // A new `src` forgets a failure of the last one, before it is applied.
    const at = o.id === 0 ? undefined : $mGet($mById, o.id);
    if (at !== undefined && at !== null && o.name === "src") at.ilBad = null;
  }
  $iOrigApply(o);
  const op = o.op;
  if (op !== "attr" && op !== "clear" && op !== "listen" && op !== "unlisten") return;
  const info = o.id === 0 ? undefined : $mGet($mById, o.id);
  if (info === undefined || info === null || info.tag !== "img") return;
  if (op === "attr" || op === "clear") {
    if (o.name === "src") {
      info.ilOld = info.want !== null ? info.blob : null;
      if (info.il !== undefined) $iNew(info);
    }
  } else if ((o.name === "lsc-imgready" || o.name === "lsc-imgfailed") && (info.il === undefined || info.il.on !== $iOn(info))) {
    $iNew(info);
  }
};
// The membrane's own `fetch` of the path failed: the outcome, for the
// `src` it was fetching.
$mBroken = function (info, path, why) {
  $iOrigBroken(info, path, why);
  if (info.want === path) info.ilBad = path;
  const il = info.il;
  if (il !== undefined && il.on && info.want === path) $iSend(info, il, il.gen, "lsc-imgfailed");
};
$mPatchList = function (patches) {
  const out = $iOrigPatchList(patches);
  const list = $iDirty;
  $iDirty = [];
  for (let i = 0; i < list.length; i++) {
    try {
      $iSettle(list[i]);
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped an image's outcome: " + $errorText(e));
    }
  }
  return out;
};
