// ---------------------------------------------------------------------
// The visibility runtime: the membrane's part that runs `ui.onVisible`. A
// page build carries this file after jsgen-runtime-dom.js only when the
// page's code calls `ui.onVisible` or `ui.scrollRoot` (node_build.lsc, with
// js.lsc's `jsLazyPageRuntimes()`, part `"visible"`), so a page with neither ships none of it. It is the
// membrane's code, under the membrane's sink rules (tests/dom_membrane.rs),
// and reaches the membrane only through `$vRun`, which
// jsgen-runtime-dom.js declares null and the last statement here sets: with
// it null, the membrane refuses a patch that listens for `lsc-visible`.
// Visibility (`ui.onVisible`). The view declares `lsc-visible` on a node
// with a spec, "<ratio>,<ratio>...|<root margin>", and the membrane
// observes it with the browser's own IntersectionObserver, one observer
// for each root and spec. The root is the nearest ancestor that
// listens for `lsc-root` (`ui.scrollRoot`), else the viewport, unless the
// spec's third part chooses: "viewport", "#<id>", the element the view gave
// that id (`root_id:`), or "=<id>", a placing view's element (`root:`), each
// found by its page id. An id that names no element, or
// one that is not an ancestor of the node, observes nothing, says so in one
// console line once the patch list is done (a list builds a subtree
// detached), and is looked for again after each patch list. A node
// that starts intersecting queues an `lsc-visible` record, one that stops
// an `lsc-hidden` one, and a threshold crossed while it stays visible an
// `lsc-ratio` one, if the view listens for it; each record's value is
// "<ratio> <top>", the intersection ratio and the node's top edge in px
// from the top of the root's box (the margin included). An unlisten, a
// removed node or a changed spec stops observing it. A browser with no
// IntersectionObserver observes nothing: a listen is accepted and never
// calls back, and the page writes one console line.
const $vObserver = typeof globalThis.IntersectionObserver === "function" ? globalThis.IntersectionObserver : null;
const $vObserverP = $mProto("IntersectionObserver");
const $vObserve = $mMethod($vObserverP, "observe");
const $vUnobserve = $mMethod($vObserverP, "unobserve");
const $vDisconnect = $mMethod($vObserverP, "disconnect");
const $vEntryP = $mProto("IntersectionObserverEntry");
const $vIsIn = $mGetter($vEntryP, "isIntersecting");
const $vRatio = $mGetter($vEntryP, "intersectionRatio");
const $vRect = $mGetter($vEntryP, "boundingClientRect");
const $vRootRect = $mGetter($vEntryP, "rootBounds");
const $vEntryTarget = $mGetter($vEntryP, "target");
const $vTop = $mGetter($mProto("DOMRectReadOnly"), "top");
const $vApi = $vObserver !== null && $vObserve !== null && $vUnobserve !== null && $vDisconnect !== null;
// A browser with no IntersectionObserver observes nothing: a listen is
// accepted, never calls back, and the page says so once.
const $vNoApi = "lsc: ui.onVisible: this browser has no IntersectionObserver, nothing is observed";
let $vSaid = false;
// The nodes that listen, by id; the observers, by root (null: the
// viewport) and then spec.
const $vNodes = $mMap();
const $vGroups = $mMap();
// How many listening nodes name their root (`root_id:` or `root:`), which the per-patch
// refresh must look at even with no scroll root.
let $vNamed = 0;

// One root margin token: a signed decimal in px or %.
function $vMarginTokenOk(t) {
  const n = t.length;
  let i = $mCodeAt(t, 0) === 45 ? 1 : 0;
  const from = i;
  while (i < n && $mIsDigit($mCodeAt(t, i))) i++;
  if (i === from || i - from > 5) return false;
  if (i < n && $mCodeAt(t, i) === 46) {
    const dot = ++i;
    while (i < n && $mIsDigit($mCodeAt(t, i))) i++;
    if (i === dot || i - dot > 3) return false;
  }
  const unit = $mCut(t, i);
  return unit === "px" || unit === "%";
}
// A spec's parts, `{ ts, margin, pick }`, or null: 1 to 16 ratios from 0 to 1,
// written 0, 1 or 0.d to 0.dddddd, then 1 to 4 root margin tokens, then
// optionally a bar and `viewport`, or `#` or `=` and an id.
function $vSpec(value) {
  let bar = -1;
  for (let i = 0; i < value.length; i++) {
    if ($mCodeAt(value, i) === 124) {
      bar = i;
      break;
    }
  }
  if (bar < 0) return null;
  const ts = [];
  let bad = false;
  let from = 0;
  for (let i = 0; i <= bar && !bad; i++) {
    if (i < bar && $mCodeAt(value, i) !== 44) continue;
    const w = $mCut(value, from, i);
    from = i + 1;
    if (w === "0") ts[ts.length] = 0;
    else if (w === "1") ts[ts.length] = 1;
    else if (w.length >= 3 && w.length <= 8 && $mCut(w, 0, 2) === "0." && $mAll($mCut(w, 2), $mIsDigit)) ts[ts.length] = $Number(w);
    else bad = true;
  }
  if (bad || ts.length < 1 || ts.length > 16) return null;
  let margin = $mCut(value, bar + 1);
  let pick = "";
  for (let i = 0; i < margin.length; i++) {
    if ($mCodeAt(margin, i) === 124) {
      pick = $mCut(margin, i + 1);
      if (pick === "") return null;
      margin = $mCut(margin, 0, i);
      break;
    }
  }
  if (pick !== "" && pick !== "viewport" && !(($mCodeAt(pick, 0) === 35 || $mCodeAt(pick, 0) === 61) && $mIdOk($mCut(pick, 1)))) return null;
  let count = 0;
  const marginOk = $mEachWord(margin, (w) => {
    count++;
    return $vMarginTokenOk(w);
  });
  if (!marginOk || count < 1 || count > 4) return null;
  return { __proto__: null, ts, margin, pick };
}
function $vProblem(tag, value) {
  return $vSpec(value) === null ? "visibility spec \"" + value + "\" is not ui.onVisible's" : "";
}
// The root `info` observes against: the viewport (null) or the element its
// spec names, else its nearest ancestor that is a scroll root, else null; a
// text, the problem, where the named element is missing or no ancestor.
function $vRootOf(info) {
  const pick = info.vis.spec.pick;
  if (pick === "viewport") return null;
  if (pick !== "") {
    const el = $domById === null ? null : $apply($domById, $domDocument, [$mPrefix + $mCut(pick, 1)]);
    const ri = el === null ? null : $mInfo(el);
    const why = "ui.onVisible: root " + $mCut(pick, 1) + " ";
    if (ri === null || ri.dead) return why + "names no element";
    if (el === info.node || !$mInside(el, info.node)) return why + "is no ancestor";
    return el;
  }
  let p = $apply($mParent, info.node, []);
  while (p !== null && p !== $domRoot) {
    const pi = $mInfo(p);
    if (pi !== null && pi.scrollRoot) return pi.node;
    p = $apply($mParent, p, []);
  }
  return null;
}
function $vGroup(root, spec) {
  let bySpec = $mGet($vGroups, root);
  let g = bySpec === undefined ? undefined : $mGet(bySpec, spec.text);
  if (g === undefined) {
    const options = { __proto__: null, rootMargin: spec.margin, threshold: spec.ts };
    if (root !== null) options.root = root;
    g = { __proto__: null, obs: null, n: 0, root, key: spec.text };
    const mine = g;
    // Made before anything is registered: a browser that refuses the options
    // leaves no group behind.
    g.obs = new $vObserver((entries) => $vOnEntries(entries, mine), options);
    if (bySpec === undefined) {
      bySpec = $mMap();
      $mPut($vGroups, root, bySpec);
    }
    $mPut(bySpec, spec.text, g);
  }
  return g;
}
// (Re)attaches `info`, leaving any observer it had first. A root that is a
// problem is said only with `say` (after a patch list, when a subtree the
// list built detached is in place); without it the root is left undefined,
// so the walk after the list looks again and says it then.
function $vAttach(info, say) {
  $vDetach(info);
  const v = info.vis;
  const root = $vRootOf(info);
  v.root = root;
  if (typeof root === "string") {
    if (say) $domConsoleLine("lsc: " + root + ", nothing is observed");
    else v.root = undefined;
    return;
  }
  v.group = $vGroup(root, v.spec);
  v.group.n++;
  // `on` is kept across a re-attach: the new observer reports the node as it
  // is, and that first report only settles `on` (see $vEntry).
  v.fresh = true;
  $apply($vObserve, v.group.obs, [info.node]);
}
function $vDetach(info) {
  const v = info.vis;
  const g = v.group;
  if (g === null) return;
  v.group = null;
  $apply($vUnobserve, g.obs, [info.node]);
  g.n--;
  if (g.n <= 0) {
    $apply($vDisconnect, g.obs, []);
    const bySpec = $mGet($vGroups, g.root);
    if (bySpec !== undefined) {
      $mDrop(bySpec, g.key);
      if (bySpec.size === 0) $mDrop($vGroups, g.root);
    }
  }
}
// A `listen` of `lsc-visible`.
function $vListen(info, value) {
  const parts = $vSpec(value);
  if (parts === null) throw new $ErrorCtor("a visibility spec is not ui.onVisible's");
  if (!$vApi) {
    if (!$vSaid) {
      $vSaid = true;
      $domConsoleLine($vNoApi);
    }
    return;
  }
  const text = value;
  const spec = { __proto__: null, ts: parts.ts, margin: parts.margin, pick: parts.pick, text };
  if (info.vis !== null) {
    if (info.vis.spec.text === text) return;
    $vNamed += (spec.pick.length > 1 ? 1 : 0) - (info.vis.spec.pick.length > 1 ? 1 : 0);
    info.vis.spec = spec;
    $vAttach(info);
    return;
  }
  // `root` is $vAttach's: the root observed against, the problem text once
  // said, or undefined while a named one waits for the walk after the list
  // (only a named root can be a problem, and a named one keeps $vRefresh
  // walking).
  info.vis = { __proto__: null, spec, group: null, on: false, fresh: false };
  $mPut($vNodes, info.id, info);
  try {
    $vAttach(info);
  } catch (e) {
    info.vis = null;
    $mDrop($vNodes, info.id);
    throw e;
  }
  if (spec.pick.length > 1) $vNamed++;
}
// An `unlisten` of `lsc-visible`, or the node gone.
function $vDrop(info) {
  if (info.vis === null) return;
  $vDetach(info);
  if (info.vis.spec.pick.length > 1) $vNamed--;
  info.vis = null;
  $mDrop($vNodes, info.id);
}
// A node became, or stopped being, a scroll root: the nodes below it
// observe against the new root.
function $vRootSet(info, on) {
  info.scrollRoot = on;
  if (on) $mPut($vRoots, info.id, info);
  else $mDrop($vRoots, info.id);
  $vWalk();
}
// The live scroll roots. With none, and no node naming its root, every node's
// root is null, so the per-patch refresh has no walk to do (a root removed
// from the page is pruned there and walks once more).
const $vRoots = $mMap();
// The step after each patch list: drops scroll roots removed from the page,
// then, if any root is left or any node names its root, walks as $vWalk does.
function $vRefresh() {
  if ($vRoots.size === 0 && $vNamed === 0) return;
  $apply($mapForEachFn, $vRoots, [(r) => (r.dead ? $mDrop($vRoots, r.id) : undefined)]);
  $vWalk(true);
}
// What the membrane runs after each patch list: `$vRefresh`, whose throw is a
// console line, never a throw out of the list (`$mPatchList`), so a list
// still gives its result (a stopped one, its stop) and the files step runs.
function $vAfterList() {
  try {
    $vRefresh();
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped a visibility refresh: " + $errorText(e));
  }
}
// Observes each listening node against its root as it is now; `say`, after
// a list, says why one observes nothing ($vAttach).
function $vWalk(say) {
  $apply($mapForEachFn, $vNodes, [
    (info) => {
      if (info.vis !== null && !info.dead && $vRootOf(info) !== info.vis.root) $vAttach(info, say);
    },
  ]);
}
// The observer's callback: each entry in the order given.
function $vOnEntries(entries, group) {
  try {
    for (let i = 0; i < entries.length; i++) $vEntry(entries[i], group);
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped a visibility entry: " + $errorText(e));
  }
}
function $vEntry(entry, group) {
  const info = $mInfo($apply($vEntryTarget, entry, []));
  if (info === null || info.dead || info.vis === null) return;
  const v = info.vis;
  // An entry an earlier observer had queued when the node moved to another
  // one still arrives: it is not this observer's report.
  if (v.group !== group) return;
  const into = $apply($vIsIn, entry, []) === true;
  // The first report of a re-attached observer: a node still visible has
  // already told its enter, so it says nothing; one that left says hidden.
  if (v.fresh) {
    v.fresh = false;
    if (into && v.on) return;
  }
  const ratio = $apply($vRatio, entry, []);
  let top = 0;
  const rect = $apply($vRect, entry, []);
  if (rect !== null && rect !== undefined) top = $apply($vTop, rect, []);
  const base = $apply($vRootRect, entry, []);
  if (base !== null && base !== undefined) top = top - $apply($vTop, base, []);
  const value = $String(ratio) + " " + $String(top);
  if (into) {
    if (!v.on) {
      v.on = true;
      $mEnqueue("lsc-visible", info, value, false, "", null, 0, "");
    } else if (info.events !== null && $mHas(info.events, "lsc-ratio")) {
      $mEnqueue("lsc-ratio", info, value, false, "", null, 0, "");
    }
  } else if (v.on) {
    v.on = false;
    $mEnqueue("lsc-hidden", info, value, false, "", null, 0, "");
  }
}

// What the membrane calls (jsgen-runtime-dom.js, `$vRun`): the problem with
// listening for `lsc-visible` on a tag with a value, a `listen`, an
// `unlisten` or a removed node's drop, a `lsc-root` listen or unlisten, and
// the step after each patch list.
$vRun = {
  __proto__: null,
  problem: $vProblem,
  listen: $vListen,
  drop: $vDrop,
  rootSet: $vRootSet,
  refresh: $vAfterList,
};
