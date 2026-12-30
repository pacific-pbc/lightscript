
// ---------------------------------------------------------------------
// A page's entry (`lsc build --target dom`; M6 U1). It follows the library runtime, whose
// scheduler runs `main` here as one root call, as it runs an export's (jsgen-runtime-library.js),
// with slices through a `MessageChannel` in a page (M1). A page build has no
// export, and nothing in it ends a process: a page has none.
//
// 1. The grant. The page loads this module from a `<script type="module">`
//    whose `src` is the module's own URL, found by `import.meta.url` as
//    browser host v2's bootstrap finds its own. When `main` lists `dom` or
//    a part of it, that script's `data-lsc-root` must name an element by
//    its id: the root, the one element under which the module may write.
//    The root is an HTML element that shows its text: a `<script>`,
//    `<style>`, `<template>` or `<title>`, or an SVG or MathML element,
//    would make the text code, style or the page's title, so it is no
//    root. With no such script, or no such root, `main` does not run:
//    one line goes to the console, and the script (or the root) gets
//    `data-lsc-host="failed"`. The same script grants the URLs a view may
//    name (the membrane, below); the other parts' grants (link patterns
//    for history, title, keys) come with their operations, in U4.
// 2. `data-lsc-host` on the root (on the script when `main` holds no
//    `dom`) says where `main` is: `running`, then `ended`, or `failed`
//    when `main` returns an error, its tasks deadlock, or the runtime
//    stops. Each failure writes one line to the console. The root keeps
//    whatever it last held.
// 3. `dom.writeText(text)` replaces what the root holds with one text
//    node, and the membrane (below, M6 U2) applies `lsc/ui`'s patch lists.
//    No node ever reaches LightScript, and no markup is parsed: text goes
//    through `createTextNode`, so the page runs under
//    `require-trusted-types-for 'script'` with `trusted-types 'none'`.
// 4. Captured built-ins only, as everywhere in the runtime: each DOM
//    function is taken from its prototype here, at load, and called with
//    `$apply`; nothing reads a property of a page object by name later,
//    but the islands' shared record (item 5), whose fields are checked
//    before use.
// 5. Several islands on one page: a server's page may load
//    several page modules, each from its own script with its own root,
//    each running its own `main`. Several copies of one module make
//    no root (item 1). At `main`, each island reads every other
//    `<script type="module" data-lsc-root>` on the page, and refuses to
//    start (one console line, and item 2's `failed` on its script, since
//    it never took its root) when:
//    1. its root is another island's, holds one, or is inside one: each
//       island writes only under its own root, and no two share an
//       element;
//    2. its script and another island's both carry a page-wide grant:
//       `data-lsc-title` (the page's title), `data-lsc-html` (the
//       attributes of `<html>`) or `data-lsc-history`. The page gives
//       each to one island, so no two islands write the same title or
//       attribute in turn. Each of the two refuses, whichever ran first;
//    3. its `data-lsc-history` holds anything but "".
//    History is page-wide too: on a page with several islands, only the
//    island whose script carries `data-lsc-history` may push or replace
//    the URL and hears Back and Forward (`dom.links.next`). Another's
//    push and replace give a `sandbox` IoError, and its `next` waits for
//    nothing. On a page with one island, nothing here changes: it needs
//    no `data-lsc-history`.
//    What they share is one record on the document (`$islandsShared`):
//    lsc's brand, counts, each island's newest open layer's order, and
//    the overflow the first lock found. The modal scroll lock
//    is counted over every island, so the last to let go puts back what
//    the first found; and each island notes when its newest open layer
//    opened, in an order counted over the page. The keys with focus on
//    nothing (the body) then go as follows: Escape closes the top layer of
//    the island whose newest open layer opened last (another island's
//    layer is not the page's own here, which would stop it), and a page
//    shortcut (`$mOnPageKey`) goes to no island while another island has
//    a layer open, and otherwise to the first whose view binds it. A key
//    with focus in an island is that island's alone, as before. An island
//    that fails stops (item 6): its layers close and leave the record, so
//    they no longer hold the others' shortcuts.
// 6. Stopping an island (`$islandStop`). An island stops when its `main`
//    fails (item 2) or when the page unmounts it: the page dispatches an
//    event named `lsc-unmount` on the island's script
//    (`script.dispatchEvent(new Event("lsc-unmount"))`), which only the
//    page's own code can do. The island hears that event from the moment
//    `main` starts; one dispatched before the module has loaded reaches no
//    listener, so a page that may unmount an island before it loads also
//    sets `data-lsc-unmount` on its script first, and an island whose
//    script carries it when `main` would start never starts
//    (`$islandUnmountedEarly`): `main` does not run, its root keeps the
//    server's paint as it is, marked `unmounted` (the script is marked
//    when `main` holds no `dom`, its script names no root that shows
//    text, or that root is another island's root, or holds or sits
//    inside one, whose mark then stays), and its script holds no
//    page-wide part for the other islands while its island is not
//    running. Set later, once the island runs,
//    the attribute changes nothing: the island keeps its page-wide parts,
//    and the event unmounts it. A running island
//    stops, either way, at once:
//    1. its records go, its requests and bodies (`page.stream`,
//       `page.events`) are aborted, its notifications close, and each of
//       its tasks is asked to stop, `main`'s included, which ends their
//       timed waits and timers. An outcome that comes after is dropped: `page.next` gives null, and
//       each `dom` and `net` call is refused, as on a failed root;
//    2. each open layer closes, the newest first, and gives focus back,
//       with no record, and the membrane forgets its views' nodes;
//    3. what it registered goes: `$islandListen(target, type, fn,
//       capture)` adds a listener that comes off at the stop, and
//       `$islandOnEnd(fn)` runs anything else once, the newest first. Its
//       listeners on the document, the window, its root, its script,
//       the navigation object and `page.media`'s MediaQueryLists go
//       through `$islandListen`; the offline
//       part's sign-out channel (jsgen-runtime-offline.js, item 3) and
//       the `storage` connection (item 10 of `storage` on IndexedDB)
//       close through `$islandOnEnd`. A drag's listeners on the root come off by
//       another path, as step 2 forgets the drag nodes (`$mForget` →
//       `$gRun.drop`, the drag runtime's `$gDrop`, then
//       `$gListeners(false)`; jsgen-runtime-drag.js). A later part that holds a
//       listener or a handle past the island's life registers it here.
//    A failed island's root keeps its last good view, marked `failed`.
//    An unmounted island's root gets back the server's paint (a copy
//    taken before the first view replaced it) and its own values of the
//    style properties the membrane set on it, marked `unmounted`; with no
//    paint, that is an empty root.
// ---------------------------------------------------------------------

const $domDocument = globalThis.document;
const $domDocumentProto = typeof globalThis.Document === "function" ? globalThis.Document.prototype : null;
const $domElementProto = typeof globalThis.Element === "function" ? globalThis.Element.prototype : null;
const $domScriptProto =
  typeof globalThis.HTMLScriptElement === "function" ? globalThis.HTMLScriptElement.prototype : null;
const $domNodeListProto = typeof globalThis.NodeList === "function" ? globalThis.NodeList.prototype : null;
const $domPage =
  $domDocument !== null &&
  typeof $domDocument === "object" &&
  $domDocumentProto !== null &&
  $domElementProto !== null &&
  $domScriptProto !== null &&
  $domNodeListProto !== null;
const $domQueryAll = $domPage ? $domDocumentProto.querySelectorAll : null;
const $domById = $domPage ? $domDocumentProto.getElementById : null;
const $domCreateText = $domPage ? $domDocumentProto.createTextNode : null;
const $domReplaceChildren = $domPage ? $domElementProto.replaceChildren : null;
const $domGetAttribute = $domPage ? $domElementProto.getAttribute : null;
const $domSetAttribute = $domPage ? $domElementProto.setAttribute : null;
const $domLocalName = $domPage ? $findGetter($domElementProto, "localName") : undefined;
const $domNamespace = $domPage ? $findGetter($domElementProto, "namespaceURI") : undefined;
const $domScriptSrc = $domPage ? $findGetter($domScriptProto, "src") : undefined;
const $domListLength = $domPage ? $findGetter($domNodeListProto, "length") : undefined;
const $domListItem = $domPage ? $domNodeListProto.item : null;
const $domConsole = globalThis.console;
const $domConsoleError =
  $domConsole !== null && typeof $domConsole === "object" && typeof $domConsole.error === "function"
    ? $domConsole.error
    : null;
const $domModuleUrl = import.meta.url;

// The roots `main` lists (`$grantRoots`), its script, its root, and where
// it is: 0 before it runs, 1 while it runs, 2 once it ended, 3 once it
// failed.
let $domWanted = false;
let $domScript = null;
let $domRoot = null;
let $domState = 0;
// The grant readers `$pageOpen` runs, in its order. The entry
// (src/jsgen/entry.rs, `PAGE_OPENERS`) names only those of the parts
// `main` lists, so a page keeps no reader, and nothing only a reader
// reaches, for a part it never holds. What a failed root must end too:
// `net`'s requests and bodies (`$pageAbortAll`), the one hook, which
// `$openNet` sets.
let $pageOpeners = [];
let $pageOnFail = null;

// A runtime error that stops the scheduler names the page's target, not
// node's (jsgen-runtime-library.js, `$abortTarget`).
$abortTarget = "dom";

// One line on the console, as `console.error` writes it; dropped where the
// page has no console.
function $domConsoleLine(line) {
  if ($domConsoleError === null) return;
  try {
    $apply($domConsoleError, $domConsole, [line]);
  } catch (e) {
    // A console that throws loses the line; the mark still says it.
  }
}

// Sets `data-lsc-host` on the root, or on the script with no root.
function $domMark(state) {
  const at = $domRoot !== null ? $domRoot : $domScript;
  if (at === null) return;
  try {
    $apply($domSetAttribute, at, ["data-lsc-host", state]);
  } catch (e) {
    // The mark is best effort; the console line is written first.
  }
}

// `main` failed, or cannot start: one line, then the mark. Once only.
function $domFail(line) {
  if ($domState === 3) return;
  $domState = 3;
  $domConsoleLine(line);
  $domMark("failed");
  // U4, item 6: the records go, the listener wakes to end, and the
  // island stops.
  $islandStop();
}

// The entry: the roots that `main` lists. `dom` and its parts need the
// page's root, and `net` a path; `task`, `log`, `clock` and
// `random` need none.
function $grantRoots(names) {
  const n = names.length;
  for (let i = 0; i < n; i++) {
    const name = names[i];
    if (
      name === "dom" ||
      name === "dom.tree" ||
      name === "dom.links" ||
      name === "dom.title" ||
      name === "dom.keys" ||
      name === "dom.status" ||
      name === "dom.notify" ||
      name === "dom.html" ||
      name === "dom.rtc"
    ) {
      $domWanted = true;
    }
    if (name === "dom" || name === "dom.links") $pageWantsLinks = true;
    // F27: a part `main` names must have its grant; `dom` whole need not.
    if (name === "dom" || name === "dom.status") $pageWantsStatus = true;
    if (name === "dom.title") $pageWantsTitle = true;
    if (name === "dom.notify") $pageWantsNotify = true;
    // F25: so too `dom.html`, `dom.rtc`, `storage.local` and `storage.session`.
    if (name === "dom.html") $pageWantsHtml = true;
    if (name === "dom.rtc") $pageWantsRtc = true;
    if (name === "dom") {
      if (!$pageWantsTitle) $pageWantsTitle = null;
      if (!$pageWantsNotify) $pageWantsNotify = null;
      if (!$pageWantsHtml) $pageWantsHtml = null;
      if (!$pageWantsRtc) $pageWantsRtc = null;
    }
    if (name === "net") $pageWantsNet = true;
    if (name === "storage") {
      $pageWantsStorage = true;
      if (!$pageWantsShared) $pageWantsShared = null;
    }
    if (name === "storage.local" || name === "storage.session") {
      $pageWantsShared = true;
      $sharedNamed = $sharedNamed === "" ? "`" + name + "`" : $sharedNamed + " and `" + name + "`";
    }
  }
}

// The one `<script type="module">` whose `src` is this module's URL, or
// `null` when there is none, or more than one.
function $domOwnScript() {
  const all = $apply($domQueryAll, $domDocument, ['script[type="module"]']);
  const n = $apply($domListLength, all, []);
  let found = null;
  for (let i = 0; i < n; i++) {
    const s = $apply($domListItem, all, [i]);
    if ($apply($domScriptSrc, s, []) !== $domModuleUrl) continue;
    if (found !== null) return null;
    found = s;
  }
  return found;
}

// Several islands on one page (item 5). The page-wide grants, each of
// which the page gives to one island.
const $islandsPageWide = ["data-lsc-title", "data-lsc-html", "data-lsc-history"];
// Whether another island's script is on the page, read at `main`, and
// the other islands' roots then.
let $islandsSeveral = false;
let $islandsRoots = null;
// This island's name in the record: its root's id.
let $islandsName = null;
// Why this island may not start beside the others, or "".
function $islandsProblem(script, root) {
  $islandsName = $apply($domGetAttribute, root, ["id"]);
  const all = $apply($domQueryAll, $domDocument, ['script[type="module"][data-lsc-root]']);
  const n = $apply($domListLength, all, []);
  const history = $apply($domGetAttribute, script, ["data-lsc-history"]);
  if (history !== null && history !== "") {
    return "data-lsc-history holds \"" + history + "\": it takes no value, as data-lsc-history=\"\"";
  }
  for (let i = 0; i < n; i++) {
    const s = $apply($domListItem, all, [i]);
    if (s === script) continue;
    $islandsSeveral = true;
    const src = $apply($domScriptSrc, s, []);
    const id = $apply($domGetAttribute, s, ["data-lsc-root"]);
    const other = typeof id === "string" && id !== "" ? $apply($domById, $domDocument, [id]) : null;
    if (other !== null) {
      // A Map-kept list: an index set on an array would reach a setter
      // the page planted on Array.prototype.
      if ($islandsRoots === null) $islandsRoots = $mList();
      $mAdd($islandsRoots, other);
      if (other === root) {
        return "this island's root is also the root of another island's script, " + src + ": give each island a root of its own";
      }
      if ($mInside(root, other) || $mInside(other, root)) {
        return (
          "this island's root " +
          ($mInside(root, other) ? "holds" : "is inside") +
          " the root of another island's script, " +
          src +
          ": two islands' roots sit apart, neither inside the other"
        );
      }
    }
    // A script the page unmounted before its island started holds no
    // page-wide part (item 6): one that carries data-lsc-unmount and
    // whose island is not running (its mark, on its script or else its
    // root, is neither `running` nor `ended`; an island unmounted early
    // over another island's root marks its script). An island that runs
    // keeps its parts until the event unmounts it.
    if ($apply($domGetAttribute, s, ["data-lsc-unmount"]) !== null) {
      const own = $apply($domGetAttribute, s, ["data-lsc-host"]);
      const mark = own !== null || other === null ? own : $apply($domGetAttribute, other, ["data-lsc-host"]);
      if (mark !== "running" && mark !== "ended") continue;
    }
    for (let j = 0; j < $islandsPageWide.length; j++) {
      const attr = $islandsPageWide[j];
      if ($apply($domGetAttribute, script, [attr]) !== null && $apply($domGetAttribute, s, [attr]) !== null) {
        return attr + " is granted to this island and to another island's script, " + src + ": the page grants it to one island";
      }
    }
  }
  // Beside others, read the record now, so a page's own record shows at
  // load.
  if ($islandsSeveral) $islandsShared();
  return "";
}
// The record the islands of one page share (item 5): lsc's brand,
// counts, each island's newest open layer's order and the overflow the
// first lock found, on the document under a registered
// symbol, made by the first island and neither writable nor
// configurable. A page script can reach it, so each field is checked
// before use (`$islandsCount`, `$islandsWas`, `$islandsTops`). One the
// page made itself that is not lsc's (`brand`) is not shared: this
// island then keeps a record of its own, as a page with one island
// does, and says so once.
const $islandsKey = typeof Symbol === "function" ? Symbol.for("lsc.islands") : null;
const $islandsDescribe = Object.getOwnPropertyDescriptor;
const $islandsDefine = Object.defineProperty;
const $islandsProtoOf = Object.getPrototypeOf;
const $islandsBrand = "lsc.islands/1";
let $islandsRec = null;
// The order in which this island's newest open layer opened, counted
// over the page, or 0 with none open.
let $islandsTop = 0;
function $islandsFresh() {
  return { __proto__: null, brand: $islandsBrand, locks: 0, was: null, seq: 0, tops: { __proto__: null } };
}
function $islandsShared() {
  if ($islandsRec !== null) return $islandsRec;
  let rec = null;
  try {
    if ($islandsKey !== null && $domPage) {
      const d = $islandsDescribe($domDocument, $islandsKey);
      if (d === undefined) {
        rec = $islandsFresh();
        $islandsDefine($domDocument, $islandsKey, { value: rec, writable: false, enumerable: false, configurable: false });
      } else {
        const v = d.value;
        if (v !== null && typeof v === "object" && $islandsProtoOf(v) === null && v.brand === $islandsBrand) rec = v;
      }
    }
  } catch (e) {
    rec = null;
  }
  if (rec === null) {
    $domConsoleLine("lsc: the page holds a record of its islands that is not lsc's: this island keeps its scroll lock and layers to itself");
    rec = $islandsFresh();
  }
  $islandsRec = rec;
  return rec;
}
// A count the record holds, as a number of 0 or more.
function $islandsCount(n) {
  return typeof n === "number" && n > 0 ? n : 0;
}
// The record's tops, the newest open layer's order by island (its root's
// id), as an object of our own making, or a fresh one in its place.
function $islandsTops(rec) {
  const t = rec.tops;
  if (t !== null && typeof t === "object" && $islandsProtoOf(t) === null) return t;
  rec.tops = { __proto__: null };
  return rec.tops;
}
// The saved overflow, as `$mLock` wrote it, or null: two pairs of
// strings and a boolean. Another shape is dropped, with one line.
function $islandsWas(was) {
  const pair = (p) => p !== null && typeof p === "object" && typeof p[0] === "string" && typeof p[1] === "string";
  if (was === null || was === undefined) return null;
  if (typeof was === "object" && pair(was.overflow) && pair(was.gutter) && typeof was.bar === "boolean") {
    return { __proto__: null, overflow: [was.overflow[0], was.overflow[1]], gutter: [was.gutter[0], was.gutter[1]], bar: was.bar };
  }
  $domConsoleLine("lsc: the islands' record holds an overflow that is not lsc's: the scroll lock leaves the page's overflow as it is");
  return null;
}
// The next order of an opening layer.
function $islandsNext() {
  const rec = $islandsShared();
  rec.seq = $islandsCount(rec.seq) + 1;
  return rec.seq;
}
// Notes this island's newest open layer in the record, after each open
// and close.
function $islandsSync() {
  let top = 0;
  for (let i = 0; i < $mStack.n; i++) {
    const x = $mStackAt(i);
    // A manual popover is no island's newest layer: Escape passes it by ($mTop).
    if (x !== undefined && x.layer.open && !x.layer.manual && typeof x.layer.seq === "number" && x.layer.seq > top) top = x.layer.seq;
  }
  if (top === $islandsTop || typeof $islandsName !== "string") return;
  $islandsTop = top;
  const tops = $islandsTops($islandsShared());
  if (top > 0) tops[$islandsName] = top;
  else delete tops[$islandsName];
}
// The newest open layer's order among the other islands, or 0.
function $islandsOthersTop() {
  if (!$islandsSeveral) return 0;
  const tops = $islandsTops($islandsShared());
  let most = 0;
  const names = $textKeys(tops);
  for (let i = 0; i < names.length; i++) {
    if (names[i] === $islandsName) continue;
    const n = $islandsCount(tops[names[i]]);
    if (n > most) most = n;
  }
  return most;
}
// Whether another island on the page has a layer open.
function $islandsOthersOpen() {
  return $islandsOthersTop() > 0;
}
// Whether `el` is in another island's root (read at `main`).
function $islandsElsewhere(el) {
  if ($islandsRoots === null) return false;
  for (let i = 0; i < $islandsRoots.n; i++) {
    if ($mInside($mGet($islandsRoots.m, i), el)) return true;
  }
  return false;
}

// What this island registered to end with it (item 6), taken off when it
// stops: the listeners `$islandListen` added, and the end hooks of
// `$islandOnEnd`. A drag's root listeners are not here: they come off as
// the membrane forgets the drag nodes (`$gRun.drop`).
// Map-kept lists (`$mList`), made at the first use: an index set on an
// array would reach a setter the page planted on Array.prototype.
let $islandOwn = null;
let $islandEnds = null;
let $islandStopped = false;
// Whether the page unmounted this island (item 6), not a failure.
let $domUnmounted = false;
// The server's paint, copied before the first view replaced it, and the
// root's own values then of the style properties the membrane sets on it
// (`$mMount`), put back through the CSSOM, which a CSP without
// 'unsafe-inline' allows, as a `style` attribute it does not.
let $islandPaint = null;
let $islandStyle = null;
const $islandRootProps = ["transition", "display", "contain", "overflow-clip-margin", "filter", "-webkit-box-reflect", "clip-path"];
// `main`'s root call.
let $domMainRoot = null;
// Adds a listener that goes when the island stops.
function $islandListen(target, type, fn, capture) {
  const args = capture === undefined ? [type, fn] : [type, fn, capture];
  $apply($mListen, target, args);
  if ($islandStopped) {
    $apply($mUnlisten, target, args);
    return;
  }
  if ($islandOwn === null) $islandOwn = $mList();
  $mAdd($islandOwn, [target, args]);
}
// Runs `fn` once when the island stops, the newest first; at once if it
// has stopped already.
function $islandOnEnd(fn) {
  if ($islandStopped) {
    $islandEnd(fn);
    return;
  }
  if ($islandEnds === null) $islandEnds = $mList();
  $mAdd($islandEnds, fn);
}
function $islandEnd(fn) {
  try {
    fn();
  } catch (e) {
    $domConsoleLine("lsc: a part of the stopped island did not end: " + $errorText(e));
  }
}
// Why a stopped island refuses a call.
function $domStoppedWhy() {
  return $domUnmounted ? "the page unmounted this island" : "the page's root failed";
}
// The server's paint, copied once the island may start (item 6).
function $islandKeep(root) {
  try {
    const st = $apply($mStyle, root, []);
    const was = $mList();
    for (let i = 0; i < $islandRootProps.length; i++) $mAdd(was, $mProp(st, $islandRootProps[i]));
    $islandStyle = was;
    // An array-like of null prototype, so no index set reaches a setter
    // the page planted, for `replaceChildren`'s arguments.
    const kept = { __proto__: null, length: 0 };
    for (let c = $apply($mFirst, root, []); c !== null; c = $apply($mNext, c, [])) {
      kept[kept.length] = $apply($mClone, c, [true]);
      kept.length++;
    }
    $islandPaint = kept;
  } catch (e) {
    $islandPaint = null;
  }
  $islandOnEnd($islandRestore);
}
// At an unmount (not a failure), the server's paint and the root's own
// style values come back: the first end hook registered, so the last to
// run.
function $islandRestore() {
  if (!$domUnmounted || $domRoot === null) return;
  try {
    $apply($domReplaceChildren, $domRoot, $islandPaint === null ? [] : $islandPaint);
    if ($islandStyle !== null) {
      const st = $apply($mStyle, $domRoot, []);
      for (let i = 0; i < $islandRootProps.length; i++) $mPutBack(st, $islandRootProps[i], $mGet($islandStyle.m, i));
    }
  } catch (e) {
    $domConsoleLine("lsc: the unmounted island's root: " + $errorText(e));
  }
}
// Stops the island (item 6), once: after `$domFail`'s mark, or as the
// page unmounts it (`$domUnmounted`, which `$islandRestore` reads).
function $islandStop() {
  if ($islandStopped) return;
  $islandStopped = true;
  // 1. Records, requests, notifications and tasks.
  while ($mHead < $mTail) {
    $mDrop($mQueue, $mHead);
    $mHead++;
  }
  if ($pageOnFail !== null) $pageOnFail();
  $notifyCloseAll();
  $pageWake();
  const root = $domMainRoot;
  if (root !== null) {
    try {
      if (root.task !== null) $cancelTask(root.task);
    } catch (e) {
      $domConsoleLine("lsc: the stopped island's tasks: " + $errorText(e));
    }
  }
  // 2. Its layers, the newest first, giving focus back; its views' nodes.
  if ($domRoot !== null && $mMounted) {
    try {
      if ($hRun !== null) $hRun.hideNow();
      for (let i = $mStack.n - 1; i >= 0; i--) {
        const x = $mStackAt(i);
        if (x !== undefined && x.layer.open) $mShut(x, true, false);
      }
      $mUnmount(false);
    } catch (e) {
      $domConsoleLine("lsc: the stopped island's layers: " + $errorText(e));
    }
  }
  // Its layers leave the islands' record, whatever closed them.
  if ($islandsTop > 0 && $islandsRec !== null && typeof $islandsName === "string") {
    $islandsTop = 0;
    delete $islandsTops($islandsRec)[$islandsName];
  }
  // 3. What the parts registered, the newest first, then the listeners.
  const ends = $islandEnds;
  const own = $islandOwn;
  $islandEnds = null;
  $islandOwn = null;
  for (let i = ends === null ? -1 : ends.n - 1; i >= 0; i--) $islandEnd($mGet(ends.m, i));
  for (let i = 0; own !== null && i < own.n; i++) {
    const x = $mGet(own.m, i);
    try {
      $apply($mUnlisten, x[0], x[1]);
    } catch (e) {
      // A target gone from the page hears nothing either way.
    }
  }
  $domIdleRemove();
}
// The page's `lsc-unmount` on the island's script (item 6).
function $islandUnmount() {
  if ($domState !== 1 && $domState !== 2) return;
  $domState = 3;
  $domUnmounted = true;
  $islandStop();
  $domMark("unmounted");
}
// An island the page unmounted before its module loaded (item 6): its
// script carries data-lsc-unmount when `main` would start. It never
// starts: `main` does not run, nothing is registered, its root keeps the
// server's paint as it is, and the root (the script, when `main` holds no
// `dom`, names no root that shows text, or names a root that is, holds or
// sits inside another island's root) is marked `unmounted`.
function $islandUnmountedEarly() {
  $domState = 3;
  $domUnmounted = true;
  $islandStopped = true;
  if ($domWanted) {
    const id = $apply($domGetAttribute, $domScript, ["data-lsc-root"]);
    const root = typeof id === "string" && id !== "" ? $apply($domById, $domDocument, [id]) : null;
    if (root !== null && $domShowsText(root) && !$islandsOverlap($domScript, root)) $domRoot = root;
  }
  $domMark("unmounted");
}
// Whether `root` is the root of another island's script, or holds one or
// sits inside one. An island unmounted early marks its script then, not
// the root, so a running island's mark stays as it is (item 6).
function $islandsOverlap(script, root) {
  const all = $apply($domQueryAll, $domDocument, ['script[type="module"][data-lsc-root]']);
  const n = $apply($domListLength, all, []);
  for (let i = 0; i < n; i++) {
    const s = $apply($domListItem, all, [i]);
    if (s === script) continue;
    const id = $apply($domGetAttribute, s, ["data-lsc-root"]);
    const other = typeof id === "string" && id !== "" ? $apply($domById, $domDocument, [id]) : null;
    if (other !== null && ($mInside(root, other) || $mInside(other, root))) return true;
  }
  return false;
}

// Whether `element` may be the root (item 1): an HTML element whose text
// the page shows, rather than runs, applies as style, keeps inert, or
// makes its title (`dom.title` grants the title, in U4).
function $domShowsText(element) {
  if ($apply($domNamespace, element, []) !== "http://www.w3.org/1999/xhtml") return false;
  const name = $apply($domLocalName, element, []);
  return name !== "script" && name !== "style" && name !== "template" && name !== "title";
}

// Page-visible idle hook (`globalThis.__lscIdle()`): returns a Promise
// resolving at the first point where every mounted LightScript island on
// the page has an empty task queue, no slice scheduled or running, and
// pending DOM writes and `$flush` settled. Each island adds one registry
// node when `$domOpen` runs; waiters and promises are allocated only when
// it is called.
const $domIdleKey = typeof Symbol === "function" ? Symbol.for("lsc.idle") : null;
const $domIdleBrand = "lsc.idle/1";
let $idleHead = null;
let $idleTail = null;
let $domIdleReg = null;
let $domIdleNode = null;

function $domIsIdle() {
  return $qHead === null && !$sliceScheduled && !$inSlice && !$sliceHeld && $deferredQueued === 0;
}

function $domIdleDrain() {
  $onIdle = null;
  let w = $idleHead;
  $idleHead = null;
  $idleTail = null;
  while (w !== null) {
    const next = w.next;
    w.next = null;
    $settle(w.cb, undefined);
    w = next;
  }
}

function $domIdleOn(cb) {
  if ($domIsIdle()) return false;
  const w = { __proto__: null, cb, next: null };
  if ($idleTail === null) $idleHead = w;
  else $idleTail.next = w;
  $idleTail = w;
  $onIdle = $domIdleDrain;
  return true;
}

function $domIdleAll(reg) {
  for (let n = reg.head; n !== null; n = n.next) {
    if (!n.idle()) {
      return new $Promise((resolve) => {
        const step = () => {
          for (let m = reg.head; m !== null; m = m.next) {
            if (m.on(step)) return;
          }
          $settle(resolve, undefined);
        };
        step();
      });
    }
  }
  return new $Promise((resolve) => {
    resolve(undefined);
  });
}

function $domIdleInstall() {
  if (!$domPage || $domIdleNode !== null) return;
  let reg = null;
  try {
    if ($domIdleKey !== null) {
      const d = $islandsDescribe(globalThis, $domIdleKey);
      if (d === undefined) {
        reg = { __proto__: null, brand: $domIdleBrand, head: null };
        $islandsDefine(globalThis, $domIdleKey, {
          __proto__: null,
          value: reg,
          writable: false,
          enumerable: false,
          configurable: false,
        });
      } else {
        const v = d.value;
        if (v !== null && typeof v === "object" && $islandsProtoOf(v) === null && v.brand === $domIdleBrand) {
          reg = v;
        }
      }
    }
  } catch (e) {
    reg = null;
  }
  if (reg === null) reg = { __proto__: null, brand: $domIdleBrand, head: null };
  const node = { __proto__: null, idle: $domIsIdle, on: $domIdleOn, prev: null, next: reg.head };
  if (reg.head !== null) reg.head.prev = node;
  reg.head = node;
  $domIdleReg = reg;
  $domIdleNode = node;
  try {
    if ($islandsDescribe(globalThis, "__lscIdle") === undefined) {
      $islandsDefine(globalThis, "__lscIdle", {
        __proto__: null,
        value: () => $domIdleAll(reg),
        writable: false,
        enumerable: false,
        configurable: true,
      });
    }
  } catch (e) {
    // A page with a frozen globalThis still runs its island.
  }
}

function $domIdleRemove() {
  const node = $domIdleNode;
  const reg = $domIdleReg;
  $domIdleNode = null;
  $domIdleReg = null;
  if (node !== null && reg !== null) {
    if (node.prev !== null) node.prev.next = node.next;
    else if (reg.head === node) reg.head = node.next;
    if (node.next !== null) node.next.prev = node.prev;
    node.prev = null;
    node.next = null;
  }
  if ($idleHead !== null) $domIdleDrain();
}

// Reads the page's grant (item 1). `true` when `main` may run.
function $domOpen() {
  if (
    !$domPage ||
    typeof $domScriptSrc !== "function" ||
    typeof $domListLength !== "function" ||
    typeof $domLocalName !== "function" ||
    typeof $domNamespace !== "function"
  ) {
    $domFail("lsc: this module is a page's entry (`--target dom`): load it in a page, from a <script type=\"module\">");
    return false;
  }
  try {
    $domScript = $domOwnScript();
    if ($domScript === null) {
      $domFail(
        "lsc: load this module from one <script type=\"module\"> whose src is its own URL, " + $domModuleUrl
      );
      return false;
    }
    if ($apply($domGetAttribute, $domScript, ["data-lsc-unmount"]) !== null) {
      $islandUnmountedEarly();
      return false;
    }
    if ($domWanted) {
      const id = $apply($domGetAttribute, $domScript, ["data-lsc-root"]);
      const root = typeof id === "string" && id !== "" ? $apply($domById, $domDocument, [id]) : null;
      if (root === null) {
        $domFail(
          "lsc: `main` lists `dom`, and the page grants it no root: give this module's script data-lsc-root=\"<id>\", the id of the element it may write under"
        );
        return false;
      }
      if (!$domShowsText(root)) {
        $domFail(
          "lsc: data-lsc-root names a <" +
            $apply($domLocalName, root, []) +
            ">, which is no root: name an HTML element that shows its text, such as a <div>, not a <script>, <style>, <template> or <title>, or an SVG or MathML element"
        );
        return false;
      }
      const apart = $islandsProblem($domScript, root);
      if (apart !== "") {
        $domFail("lsc: " + apart);
        return false;
      }
      const refused = $mReadGrants($domScript, root);
      if (refused !== "") {
        $domFail("lsc: " + refused);
        return false;
      }
      $domRoot = root;
      $islandKeep(root);
    }
    const more = $pageOpen($domScript);
    if (more !== "") {
      $domFail("lsc: " + more);
      return false;
    }
    const offline = $offlineOpen($domScript);
    if (offline !== "") {
      $domFail("lsc: " + offline);
      return false;
    }
  } catch (e) {
    $domFail("lsc: the page's grant cannot be read: " + $errorText(e));
    return false;
  }
  $domState = 1;
  $domMark("running");
  $domIdleInstall();
  if ($domRoot !== null) $islandListen($domScript, "lsc-unmount", $islandUnmount);
  return true;
}

// `main`'s root task ended (its root's `resolve`).
function $domEnded() {
  if ($domState !== 1) return;
  $domState = 2;
  $domMark("ended");
}

// `main`'s root call failed: a deadlock, a stop, or a runtime error (its
// root's `reject`, from `$deliver` and `$flush`).
function $domFailed(e) {
  $domFail("lsc: " + $errorText(e));
}

// `main`'s result (`$mainResult`, src/jsgen/entry.rs): a status other than
// 0, or an error, as native writes it to standard error.
function $mainStatus(code) {
  if (code !== 0) $domFail("main: status " + $String(code));
}

function $mainError(name, message, fields) {
  let line = name;
  if (message !== null) line += ": " + message;
  if (fields !== undefined) {
    for (let i = 0; i < fields.length; i++) {
      const text = fields[i][1];
      line += "\n  " + fields[i][0] + (text === "" ? ":" : ": " + text);
    }
  }
  $domFail(line);
}

// A page has no Writers (`stdio`), so their status never counts.
function $writersStatus(w) {}

// The entry of a `main` that waits: the root task of one root call, as
// `$runExport` starts an export's, with the page's own settling functions.
function $runMain(gen) {
  // In the page's service worker, `main` never runs (offline, item 2).
  if ($swScope) return;
  if (!$domOpen()) return;
  try {
    const root = new $Root("main", null, $domEnded, $domFailed);
    $domMainRoot = root;
    $rootLink(root);
    const t = $newTask(gen, root);
    root.task = t;
    t.qnext = null;
    if ($qTail === null) $qHead = t;
    else $qTail.qnext = t;
    $qTail = t;
    root.queued += 1;
    // The first slice runs here; the rest through the slice channel.
    $runSlice();
    if ($qHead !== null && !$sliceScheduled && !$inSlice && $deferredQueued === 0 && $unusable === null) {
      $scheduleSlice();
    }
  } catch (e) {
    $stopNow();
    $domFailed(e);
  }
  $flush();
  $sliceIdle();
}

// The entry of a `main` that does not wait.
function $runMainPlain(f) {
  if ($swScope) return;
  if (!$domOpen()) return;
  try {
    f();
  } catch (e) {
    $domFail("lsc: main: runtime error on the dom target: " + $errorText(e));
    return;
  }
  $domEnded();
}

// `dom.writeText(text)` (item 3). The membrane forgets what it mounted, and
// its next patch list mounts afresh.
function $domWriteText(text) {
  if ($domRoot === null) throw new $ErrorCtor("internal error: `main` does not hold `dom`");
  const node = $apply($domCreateText, $domDocument, [text]);
  $mUnmount(true);
  $apply($domReplaceChildren, $domRoot, [node]);
}

// ---------------------------------------------------------------------
// The loop's side of a page (M6 U4):
// what lib/page (`lsc/page`) calls, `dom.links`, and a page's `net`.
//
// 1. A record waits in the membrane's queue until `page.next` takes it by
//    its place (`$pageTake`), and the listener waits for one more
//    (`$pageWait`), woken through the run queue only, never inside an
//    event or a patch list. Each wait counts as a host
//    operation, so a loop that waits for the user is no deadlock, and a
//    stop ends it. A keydown alone runs the listener's and the loop's
//    steps in its dispatch, before the membrane reads its bindings
//    (`$pageCatchUp`).
// 2. `net.get(path)` and `net.post(path, body)`: `fetch` of a
//    declared same-origin path, written whole against the document's URL,
//    with `mode: "same-origin"`, `credentials: "same-origin"`,
//    `redirect: "manual"` and `cache: "no-store"`; a stop aborts it. A
//    path no pattern grants makes no request. At most 16 MiB of strict
//    UTF-8 comes back.
// 3. `dom.links`: `pushState` and `replaceState` to a declared link
//    path, after which each `#id` link names the new URL; Back and
//    Forward to a declared path wait for `dom.links.next()`, at most 16.
// 4. `net.request(...)`, lsc/page's `page.send` (F26): item 2's request, with a JSON or form
//    body and the request headers the script's `data-lsc-headers` names.
//    Every HTTP answer, whatever its status, is the record `[status,
//    body, name, value, ...]`, with each reply header that
//    `data-lsc-reply-headers` names and the reply carries; no other
//    header reaches the page's code. A header name the browser would drop
//    without a word, or one that would turn a declared method into
//    another, is refused at load. `net.requestBytes(...)`, lsc/page's
//    `page.sendBytes`, is the same request through the same code, whose
//    body comes back as `Bytes`, not decoded: `([status, name, value,
//    ...], body)`.
// ---------------------------------------------------------------------

const $pageHistory = globalThis.history;
const $pageHistoryP = typeof globalThis.History === "function" ? globalThis.History.prototype : null;
const $pagePush = $pageHistoryP === null ? null : $pageHistoryP.pushState;
const $pageReplace = $pageHistoryP === null ? null : $pageHistoryP.replaceState;
const $pageUrlP = typeof globalThis.URL === "function" ? globalThis.URL.prototype : null;
const $pageUrlPath = $pageUrlP === null ? undefined : $findGetter($pageUrlP, "pathname");
const $pageUrlSearch = $pageUrlP === null ? undefined : $findGetter($pageUrlP, "search");
const $pageUrlParams = $pageUrlP === null ? undefined : $findGetter($pageUrlP, "searchParams");
const $pageParamsP = typeof globalThis.URLSearchParams === "function" ? globalThis.URLSearchParams.prototype : null;
const $pageParamGet = $pageParamsP === null ? null : $pageParamsP.get;
const $pageParamsCtor = $pageParamsP === null ? null : globalThis.URLSearchParams;
const $pageParamAppend = $pageParamsP === null ? null : $pageParamsP.append;
const $pageParamText = $pageParamsP === null ? null : $pageParamsP.toString;
const $pageAbortCtor = typeof globalThis.AbortController === "function" ? globalThis.AbortController : null;
const $pageAbortP = $pageAbortCtor === null ? null : $pageAbortCtor.prototype;
const $pageAbort = $pageAbortP === null ? null : $pageAbortP.abort;
const $pageSignal = $pageAbortP === null ? undefined : $findGetter($pageAbortP, "signal");
const $pageResType = typeof globalThis.Response === "function" ? $findGetter(globalThis.Response.prototype, "type") : undefined;
const $pageResBody = typeof globalThis.Response === "function" ? $findGetter(globalThis.Response.prototype, "body") : undefined;
const $pageStreamP = typeof globalThis.ReadableStream === "function" ? globalThis.ReadableStream.prototype : null;
const $pageGetReader = $pageStreamP === null ? null : $pageStreamP.getReader;
const $pageReaderP =
  typeof globalThis.ReadableStreamDefaultReader === "function" ? globalThis.ReadableStreamDefaultReader.prototype : null;
const $pageRead = $pageReaderP === null ? null : $pageReaderP.read;
// F11: a body's piece past 64 KiB, kept for the next read.
const $pageSubarray = $Uint8ArrayCtor.prototype.subarray;
const $pageReaderCancel = $pageReaderP === null ? null : $pageReaderP.cancel;

// What `main` lists that the page must grant, and the grants.
let $pageWantsNet = false;
let $pageWantsLinks = false;
let $pagePosts = null;
// F20: the paths a page may send a `PATCH` or a `DELETE` to, each from its own attribute.
let $pagePatches = null;
let $pageDeletes = null;
// F26: the request headers the page may set and the reply headers it may
// read, as its script names them (item 4).
let $pageSendHeaders = null;
let $pageReplyHeaders = null;
// A wait on the page: the task, and what a stop does first; `seen` is the
// answer a `dom.media` wait already has.
function $PageWait(task, cancel) {
  this.task = task;
  this.cancel = cancel;
  this.abort = null;
  this.safe = false;
  this.seen = -1;
  // A storage call's deadline timer (`$idbDeadline`), until it is cleared.
  this.deadline = null;
}
$PageWait.prototype = $NoProto;
// The listener's wait for a record (`$pageWait`), and Back and Forward's.
let $pageWaiter = null;
let $linksWaiter = null;
// Item 5: the page has several islands, and history is another's.
let $linksElsewhere = false;
const $linksQueue = $mMap();
// The requests in flight, so that a failed root aborts them all.
const $pageFetches = $mMap();
let $linksHead = 0;
let $linksTail = 0;
// The record `page.next` took last, until `$pageKnown` or the next take.
let $pageTaken = null;
// An id `page.focus` named, for after the next list.
let $pageFocusId = null;
// The value of a page's `net` (`net.page()` is the same: it narrows
// nothing yet).
const $pageNetValue = $ObjectFreeze({ __proto__: null });
function $pageNet() {
  return $pageNetValue;
}

function $pageCount(n, safe) {
  return safe ? n : $BigInt(n);
}
function $pageNumber(x) {
  return typeof x === "bigint" ? $Number(x) : x;
}

// The task parks at `w` until `$pageResume`; a stop runs `w.cancel` and
// wakes it with nothing.
function $pagePark(w) {
  const t = w.task;
  $hostStart(t, false);
  t.input = null;
  t.onCancel = $pageCancelWait;
  t.cancelOn = w;
  return $PARK;
}
function $pageResume(w, value) {
  const t = w.task;
  if (t === null) return;
  w.task = null;
  $hostEnd(t, false);
  if ($unusable !== null || t.root.live === 0) return;
  t.input = value;
  $enqueue(t);
}
function $pageCancelWait(t, w) {
  w.task = null;
  $hostEnd(t, false);
  if (w.cancel !== null) w.cancel(w);
  t.input = null;
  $enqueue(t);
}

// `n <= dom.wait(sent)`: the count of records queued so far once it is
// more than `sent`, or -1 once the root failed.
function $pageWait(sent, safe) {
  const t = $current;
  $pageListener = t;
  $domWake = $pageWake;
  const n = $pageNumber(sent);
  if ($domState === 3) {
    t.input = $pageCount(-1, safe);
    return $RESUME;
  }
  if ($mTail > n) {
    t.input = $pageCount($mTail, safe);
    return $RESUME;
  }
  if ($pageWaiter !== null) {
    $domFail("lsc: page.listen runs once for a page: start one listener, with `task page.listen(s)`");
    t.input = $pageCount(-1, safe);
    return $RESUME;
  }
  const w = new $PageWait(t, () => {
    $pageWaiter = null;
  });
  w.safe = safe;
  $pageWaiter = w;
  return $pagePark(w);
}
// A record was queued, or the root failed: the listener wakes through
// the run queue.
function $pageWake() {
  const w = $pageWaiter;
  if (w === null) return;
  $pageWaiter = null;
  $pageResume(w, $pageCount($domState === 3 ? -1 : $mTail, w.safe));
}
// A key's default is decided in its dispatch, from the bindings the last
// list set. A record the app has not taken yet, such as an ArrowDown whose
// render binds Enter, would leave them a step behind for a key that comes
// before the next slice (an address field's ArrowDown then Enter, and the
// form submitted). So before the membrane's key listeners read them, the
// key's dispatch runs the listener's and the loop's steps alone, each
// moved to the head of the run queue (`$pageListener`, the task that
// waits in `$pageWait`; `$pageLoop`, the one that last took a record or
// applied a list), until neither is in the run queue: the listener waits
// for a record again, and the loop has drawn what it took and waits too.
// A list the loop renders meanwhile applies at once. Every other task
// waits for the next slice, and so does work the loop waits on (the
// network, a timer): the key then goes on with the bindings it finds, as
// before. 50 ms bounds a loop whose own steps keep it queued. A keydown
// inside a slice (none of ours dispatches one) leaves the queue to it.
let $pageListener = null;
let $pageLoop = null;
function $pageQueued(t) {
  return t !== null && (t.qnext !== null || $qTail === t);
}
function $pageCatchUp() {
  if ($inSlice || $dead) return;
  const start = $now();
  while (!$dead && $now() - start < 50) {
    const t = $pageQueued($pageLoop) ? $pageLoop : $pageQueued($pageListener) ? $pageListener : null;
    if (t === null) break;
    if ($qHead !== t) {
      let p = $qHead;
      while (p.qnext !== t) p = p.qnext;
      p.qnext = t.qnext;
      if ($qTail === t) $qTail = p;
      t.qnext = $qHead;
      $qHead = t;
    }
    $runSlice(true);
  }
  $flush();
  $sliceIdle();
}

// `m <= dom.media(query, last)`, lsc/page's `page.media`: 1 while the page
// matches the CSS media query `query` and 0 while it does not, once that is
// not `last` (-1 before its first answer), or -1 once the root failed. The
// checker takes `query` only as a literal at `page.media`'s call, so a page
// asks only the queries its source names, and each has one MediaQueryList
// for the island's life, whatever tasks wait on it: its `change` listener
// comes off as the island stops (item 6, step 3). A browser with no
// `matchMedia` matches nothing, and says so once on the console.
const $pageMedias = $mMap();
let $pageMediaWaits = 0;
function $pageMedia(query, last, safe) {
  const t = $current;
  if ($domState === 3) {
    t.input = $pageCount(-1, safe);
    return $RESUME;
  }
  let q = $mGet($pageMedias, query);
  if (q === undefined) {
    q = { __proto__: null, list: null, waiters: $mMap() };
    if ($mMatchMedia !== null && $mMediaMatches !== undefined) {
      try {
        q.list = $apply($mMatchMedia, $mGlobal, [query]);
        $islandListen(q.list, "change", () => $pageMediaChanged(q));
      } catch (e) {
        q.list = null;
      }
    }
    if (q.list === null) $domConsoleLine("lsc: page.media: this browser has no matchMedia, so " + query + " matches nothing");
    $mPut($pageMedias, query, q);
  }
  const now = $pageMediaNow(q);
  if (now !== $pageNumber(last)) {
    t.input = $pageCount(now, safe);
    return $RESUME;
  }
  const key = $pageMediaWaits++;
  const w = new $PageWait(t, () => $mDrop(q.waiters, key));
  w.safe = safe;
  w.seen = now;
  $mPut(q.waiters, key, w);
  return $pagePark(w);
}
function $pageMediaNow(q) {
  if (q.list === null) return 0;
  try {
    return $apply($mMediaMatches, q.list, []) === true ? 1 : 0;
  } catch (e) {
    return 0;
  }
}
// The query's `change`: each task that waits on it, where its answer
// changed, wakes with it through the run queue.
function $pageMediaChanged(q) {
  if ($domState === 3) return;
  const now = $pageMediaNow(q);
  const woken = [];
  $apply($mapForEachFn, q.waiters, [
    (w, key) => {
      if (w.seen !== now) $listPush(woken, [key, w]);
    },
  ]);
  for (let i = 0; i < woken.length; i++) {
    $mDrop(q.waiters, woken[i][0]);
    $pageResume(woken[i][1], $pageCount(now, woken[i][1].safe));
  }
}

// `dom.take(place)`: the record at `place` as Strings, `[type, id, value,
// checked, key, shift, alt, ctrl, meta, render, text]`, where `text` says
// that its message comes from the tree shown now (a text field's edit),
// then, for a text field's input record on a page that carries the caret
// runtime, `[sel_start, sel_end, sel_backward, input_type]`, the selection
// in UTF-8 bytes of `value`; none when it is gone. Records before it that
// wait lost their token, and go.
function $pageTake(place) {
  $pageTaken = null;
  $pageLoop = $current;
  $mAskSweep();
  const at = $pageNumber(place);
  if ($domState === 3 || at < $mHead || at >= $mTail) return [];
  while ($mHead < at) {
    $mDrop($mQueue, $mHead);
    $mHead++;
  }
  const e = $mGet($mQueue, at);
  $mDrop($mQueue, at);
  $mHead = at + 1;
  if (e === undefined || e.info.dead) return [];
  $pageTaken = e;
  // F27: the newest click the loop took lets the app ask once, until 5 s
  // after the user made it, as a browser's transient activation does.
  if (e.type === "click") $pageClickAt = e.at;
  const info = e.info;
  const text = info.ctl !== null && (e.type === "input" || e.type === "change") && $mIsText(info);
  const b = (v) => (v ? "true" : "false");
  const r = [e.type, $String(e.id), e.value, b(e.checked), e.key, b(e.shift), b(e.alt), b(e.ctrl), b(e.meta), $String(e.render), b(text)];
  // A text field's input record adds its selection, in bytes, and inputType
  // (jsgen-runtime-caret.js's `take`).
  return e.sel ? $cRun.take(r, e) : r;
}
// `dom.known()`: the app's model has the record `page.next` took, so its
// control's text (or box) is what the app knows (U2's item 7).
function $pageKnown() {
  const e = $pageTaken;
  $pageTaken = null;
  if (e === null || e.info.dead) return;
  const info = e.info;
  if (info.ctl !== null && (e.type === "input" || e.type === "change")) {
    if ($mIsBox(info)) info.ctl.knownChecked = e.checked ? "true" : "false";
    else info.ctl.known = e.value;
  } else if (info.ctl !== null && e.type === "blur" && !$mIsBox(info)) {
    // A blur hands the app the field's text as a change does, so what it
    // sends next is its answer, even the text it sent before.
    info.ctl.known = e.value;
  }
}
// `dom.oldest()`: the render of the oldest record that waits, or the
// lists applied when none does.
function $pageOldest(safe) {
  for (let i = $mHead; i < $mTail; i++) {
    const e = $mGet($mQueue, i);
    if (e !== undefined && !e.info.dead) return $pageCount(e.render, safe);
  }
  return $pageCount($mRenders, safe);
}
function $pageLists(safe) {
  return $pageCount($mRenders, safe);
}
// `dom.reset()`: the membrane forgets what it mounted, leaving the page as
// it is but for its open layers, which close with no record, so the next
// list mounts afresh and keeps the typed text (U2's item 9).
function $pageReset() {
  $mUnmount(false);
}
// `dom.patch(list)`: "" when the list applied whole, else what stopped it.
function $pagePatch(patches) {
  $pageLoop = $current;
  const r = $domPatch(patches);
  if (r !== null) return r;
  const id = $pageFocusId;
  $pageFocusId = null;
  if (id !== null && $mIdOk(id)) {
    const node = $apply($domById, $domDocument, [$mPrefix + id]);
    if (node !== null && $mInside($domRoot, node) && $mFocusFree()) $mFocusOn(node);
  }
  return "";
}
function $pageFocus(id) {
  $pageFocusId = id;
}
function $pageFailed() {
  return $domState === 3;
}
function $pageFail(why) {
  $domFail("lsc: " + why);
}
// `dom.grants(name)`: the page's grants as `lsc/ui`'s `Grants` holds them.
function $pageGrants(name) {
  const list = (l) => {
    const out = [];
    for (let i = 0; i < l.n; i++) $listPush(out, $mGet(l.m, i));
    return out;
  };
  if (name === "root") return $mRootName === null ? [] : [$mRootName];
  if (name === "reads") return list($mReads);
  if (name === "images") return list($mImages);
  if (name === "links") return list($mLinks);
  if (name === "saves") return list($mSaves);
  if (name === "form-posts") return list($mFormPosts);
  if (name === "outbound") {
    const out = list($mOutbound);
    if ($mAnyHost) $listPush(out, "*");
    return out;
  }
  return [];
}

// A page's `net` (item 2). `cap` is the value `main` gave; `body` is null
// for a read.
function $pageFetch(cap, path, body) {
  const t = $current;
  const read = body === null;
  const what = read ? "net.get" : "net.post";
  const list = read ? $mReads : $pagePosts;
  const attr = read ? "data-lsc-reads" : "data-lsc-posts";
  if ($domState === 3) {
    t.input = $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox", path);
    return $RESUME;
  }
  if (cap !== $pageNetValue || list === null || typeof path !== "string" || !$mPatternOk(path) || !$mGranted(list, path)) {
    t.input = $ioErrorMake(what + ": " + path + " is not a path the page declares in " + attr, "sandbox", path);
    return $RESUME;
  }
  if ($mFetch === null || $pageAbortCtor === null || $pageGetReader === null) {
    t.input = $ioErrorMake(what + ": this browser lacks fetch or AbortController", "unsupported", path);
    return $RESUME;
  }
  const headers = read ? null : [["Content-Type", "application/json"]];
  return $pageStart(t, read ? "GET" : "POST", path, headers, read ? null : body, what, $pageReply);
}
// The request item 2 describes, sent; `t` parks until its reply, which
// `reply` reads. `orphan`, when given, takes a reply that came after `t`
// stopped waiting (F11: an open body, which it closes).
function $pageStart(t, method, path, headers, body, what, reply, orphan) {
  let controller;
  let p;
  try {
    controller = new $pageAbortCtor();
    const init = {
      __proto__: null,
      method: method,
      mode: "same-origin",
      credentials: "same-origin",
      redirect: "manual",
      cache: "no-store",
      referrerPolicy: "same-origin",
      signal: $apply($pageSignal, controller, []),
    };
    if (headers !== null) init.headers = headers;
    if (body !== null) init.body = body;
    p = $apply($mFetch, $mGlobal, [$mAbsolute(path), init]);
  } catch (e) {
    t.input = $ioErrorMake(what + " " + path + ": " + $errorText(e), "unreachable", path);
    return $RESUME;
  }
  const w = new $PageWait(t, $pageAbortOne);
  w.abort = controller;
  $mPut($pageFetches, w, true);
  $pageFetched(w, p, what, path, reply, orphan === undefined ? null : orphan);
  return $pagePark(w);
}

// `net.request(method, path, kind, body, form, headers)` (item 4), which
// only lsc/page calls, from `page.send` and from `run` for a `ui.upload`
// (src/check/page.rs): `kind` is
// "none", "json" (`body` as `application/json`) or "form" (`form`'s
// names and values, in turn, as `application/x-www-form-urlencoded`), or,
// for lsc/page's `run` of a `ui.upload`, "files": the files runtime's
// `multipart/form-data` body of the files the file input whose id is
// `body` holds, then `form` (jsgen-runtime-files.js, `$fBody`);
// `headers` holds names and values in turn. Anything the page does not
// grant makes no request. `raw`, from lsc/page's `page.sendBytes`
// (`net.requestBytes`), is the one difference: the body comes back as
// `Bytes`, with no UTF-8 check, beside the record (`$pageReplyAll`).
function $pageRequest(cap, method, path, kind, body, form, headers, raw) {
  return raw === true
    ? $pageSend(cap, method, path, kind, body, form, headers, "page.sendBytes", $pageReplyBytes, null)
    : $pageSend(cap, method, path, kind, body, form, headers, "page.send", $pageReplyAll, null);
}
// The checks every request of `page.send` and `page.stream` passes before
// it is sent, then the request, whose reply `reply` reads.
function $pageSend(cap, method, path, kind, body, form, headers, what, reply, orphan) {
  const t = $current;
  if ($domState === 3) {
    t.input = $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox", path);
    return $RESUME;
  }
  const grant = $pageMethodGrant(method);
  if (cap !== $pageNetValue || typeof path !== "string" || grant === null) {
    t.input = $ioErrorMake(
      what + ": " + method + " is not a method a page sends: GET (data-lsc-reads), POST (data-lsc-posts), PATCH (data-lsc-patches) or DELETE (data-lsc-deletes)",
      "sandbox",
      path,
    );
    return $RESUME;
  }
  if (grant.list === null || !$mPatternOk(path) || !$mGranted(grant.list, path)) {
    t.input = $ioErrorMake(what + ": " + method + " " + path + " is not a path the page declares in " + grant.attr, "sandbox", path);
    return $RESUME;
  }
  if ($mFetch === null || $pageAbortCtor === null || $pageGetReader === null || $pageParamsCtor === null) {
    t.input = $ioErrorMake(what + ": this browser lacks fetch, AbortController or URLSearchParams", "unsupported", path);
    return $RESUME;
  }
  const init = [];
  let sent = null;
  if (kind === "json") {
    $listPush(init, ["Content-Type", "application/json"]);
    sent = body;
  } else if (kind === "form") {
    if (form.length % 2 !== 0) {
      t.input = $ioErrorMake(what + " " + path + ": a form's fields come as names and values in turn", "invalid", path);
      return $RESUME;
    }
    for (let i = 0; i < form.length; i += 2) {
      if ($mLower(form[i]) === "_method") {
        t.input = $ioErrorMake(what + " " + path + ": a form field named " + form[i] + " would send a method the page does not declare", "sandbox", path);
        return $RESUME;
      }
    }
    $listPush(init, ["Content-Type", "application/x-www-form-urlencoded"]);
    try {
      const params = new $pageParamsCtor();
      for (let i = 0; i < form.length; i += 2) {
        $apply($pageParamAppend, params, [$pageCrlf(form[i]), $pageCrlf(form[i + 1])]);
      }
      sent = $apply($pageParamText, params, []);
    } catch (e) {
      t.input = $ioErrorMake(what + " " + path + ": " + $errorText(e), "invalid", path);
      return $RESUME;
    }
  } else if (kind === "files") {
    sent = $fRun ? $fRun.body(body, form) : "the page draws no file input";
    if (typeof sent === "string") {
      t.input = $ioErrorMake(what + " " + path + ": " + sent, "invalid", path);
      return $RESUME;
    }
  } else if (kind !== "none") {
    t.input = $ioErrorMake(what + " " + path + ": a body is JSON, a form, files or none", "invalid", path);
    return $RESUME;
  }
  if (sent !== null && (method === "GET" || method === "DELETE")) {
    t.input = $ioErrorMake(what + ": a " + method + " of " + path + " carries no body", "invalid", path);
    return $RESUME;
  }
  const bad = $pageHeadersProblem(headers, init);
  if (bad !== null) {
    t.input = $ioErrorMake(what + " " + path + ": " + bad.why, bad.kind, path);
    return $RESUME;
  }
  return $pageStart(t, method, path, init, sent, what, reply, orphan);
}
// A form field's name or value with each line break as CRLF, as a
// browser's form submission and host v2's in-place send write it
// (platform/browser-host/v2/host.mjs, `crlf`), so a server that compares
// a resent text with the one it has sees the same text from either.
function $pageCrlf(text) {
  let out = "";
  let from = 0;
  for (let i = 0; i < text.length; i++) {
    const c = $mCodeAt(text, i);
    if (c !== 13 && c !== 10) continue;
    out += $mCut(text, from, i) + "\r\n";
    if (c === 13 && i + 1 < text.length && $mCodeAt(text, i + 1) === 10) i++;
    from = i + 1;
  }
  return from === 0 ? text : out + $mCut(text, from);
}
// The grant of each method a page sends: its paths and their attribute.
// A path one attribute grants is never sent with another's method, and a
// method with no attribute (PUT, HEAD, OPTIONS and the rest) is none.
// Names are exact: fetch uppercases only some, so `patch` would go out
// as written.
function $pageMethodGrant(method) {
  if (method === "GET") return { __proto__: null, list: $mReads, attr: "data-lsc-reads" };
  if (method === "POST") return { __proto__: null, list: $pagePosts, attr: "data-lsc-posts" };
  if (method === "PATCH") return { __proto__: null, list: $pagePatches, attr: "data-lsc-patches" };
  if (method === "DELETE") return { __proto__: null, list: $pageDeletes, attr: "data-lsc-deletes" };
  return null;
}
// The request headers `pairs` names, checked against the page's grant and
// added to `init`: null when all is well, else the error's kind and what
// is wrong: `sandbox` for a header the page does not declare, `invalid`
// for one no page may send.
function $pageHeadersProblem(pairs, init) {
  const no = (kind, why) => ({ __proto__: null, kind: kind, why: why });
  if (pairs.length % 2 !== 0) return no("invalid", "a request's headers come as names and values in turn");
  const seen = $mMap();
  for (let i = 0; i < pairs.length; i += 2) {
    const name = pairs[i];
    const value = pairs[i + 1];
    // A token first, so that its lowercase is ASCII's alone.
    if (name.length < 1 || name.length > 64 || !$mAll(name, $pageTokenChar)) {
      return no("invalid", "\"" + name + "\" is not a header name");
    }
    const low = $mLower(name);
    if (!$pageHeaderListed($pageSendHeaders, low)) {
      return no("sandbox", "header " + name + " is not one the page declares in data-lsc-headers");
    }
    if ($mGet(seen, low) !== undefined) return no("invalid", "the request names header " + name + " twice");
    $mPut(seen, low, true);
    if (value.length > 4096) return no("invalid", "header " + name + "'s value is over 4096 characters");
    // fetch strips them without a word.
    const first = value.length > 0 ? $mCodeAt(value, 0) : 0;
    const last = value.length > 0 ? $mCodeAt(value, value.length - 1) : 0;
    if (first === 32 || first === 9 || last === 32 || last === 9) {
      return no("invalid", "header " + name + "'s value starts or ends with a space or tab, which fetch would strip");
    }
    if (!$pagePrintable(value)) {
      return no("invalid", "header " + name + "'s value holds more than printable ASCII, space and tab");
    }
    $listPush(init, [name, value]);
  }
  return null;
}
// Whether `value` holds only printable ASCII, space and tab: what a
// header value may hold both ways, since fetch reads a reply's bytes as
// one character each, so UTF-8 would arrive as other text.
function $pagePrintable(value) {
  for (let k = 0; k < value.length; k++) {
    const c = $mCodeAt(value, k);
    if (c !== 9 && (c < 32 || c > 126)) return false;
  }
  return true;
}
// Whether the lowercase header name `low` is on `list`, a grant.
function $pageHeaderListed(list, low) {
  if (list === null) return false;
  for (let i = 0; i < list.n; i++) if ($mLower($mGet(list.m, i)) === low) return true;
  return false;
}
function $pageAbortOne(w) {
  $mDrop($pageFetches, w);
  try {
    $apply($pageAbort, w.abort, []);
  } catch (e) {
    // The request ends either way; its settlement is ignored.
  }
}
function $pageAbortAll() {
  const all = [];
  $apply($mapForEachFn, $pageFetches, [(v, w) => $listPush(all, w)]);
  for (let i = 0; i < all.length; i++) $pageAbortOne(all[i]);
  const open = [];
  $apply($mapForEachFn, $pageStreams, [(rec) => $listPush(open, rec)]);
  for (let i = 0; i < open.length; i++) $pageStreamEnd(open[i], $domStoppedWhy());
}

// F11: the bodies `page.stream`
// opened, by name, each read as `net.chunk` asks, so a page that stops
// reading holds no growing buffer. A body ends when the task that opened
// it ends (`$endOwned`), by its end or a stop, when a reader is stopped,
// at `page.close`, and when the root fails; a read of one that ended is
// an `IoError`, never its end.
const $pageStreams = $mMap();
let $pageStreamCount = 0;
const $pageStreamMax = 16;
const $pageStreamPiece = 65536;
function $PageStream(name, owner, controller, reader) {
  this.name = name;
  this.owner = owner;
  this.controller = controller;
  this.reader = reader;
  this.taken = false;
  this.done = reader === null;
  // What the last read gave past 64 KiB, given out first.
  this.rest = null;
  // The task parked on a read, as a `$PageWait`.
  this.waiter = null;
}
$PageStream.prototype = $NoProto;
// A body's name: 128 random bits as hex, so only code that was handed its
// reply reaches it. A serial would let any code that holds the page's
// `net` guess the name of a body another task opened, and close or read it.
const $pageHexDigits = "0123456789abcdef";
function $pageStreamName() {
  const words = new $Uint32ArrayCtor(4);
  let name;
  do {
    $apply($getRandomValuesFn, $cryptoObject, [words]);
    name = "b";
    for (let i = 0; i < 4; i++) {
      for (let s = 28; s >= 0; s -= 4) name += $pageHexDigits[(words[i] >>> s) & 15];
    }
  } while ($mGet($pageStreams, name) !== undefined);
  return name;
}
// `net.open(...)`, `net.request`'s operands (lsc/page's `page.stream`):
// once the head comes, `[body, status, content type, name, value, ...]`.
// A 17th open body makes no request.
function $pageStreamOpen(cap, method, path, kind, body, form, headers) {
  const t = $current;
  if ($pageStreamCount >= $pageStreamMax) {
    t.input = $ioErrorMake(
      "page.stream " + path + ": the page has 16 bodies open, the most it holds: close one with page.close, or end the task that opened it",
      "sandbox",
      path,
    );
    return $RESUME;
  }
  const head = (res, what, at, controller) => $pageStreamHead(t, res, what, at, controller);
  return $pageSend(cap, method, path, kind, body, form, headers, "page.stream", head, $pageStreamOrphan);
}
async function $pageStreamHead(t, res, what, path, controller) {
  if ($apply($pageResType, res, []) === "opaqueredirect") {
    return $ioErrorMake(what + " " + path + ": the server redirected, which a page's net never follows", "sandbox", path);
  }
  const status = $apply($mResStatus, res, []);
  const type = $apply($mHeaderGet, $apply($mResHeaders, res, []), ["content-type"]);
  const stream = $apply($pageResBody, res, []);
  const reader = stream === null ? null : $apply($pageGetReader, stream, []);
  const drop = () => {
    try {
      $apply($pageAbort, controller, []);
    } catch (e) {
      // The request ends either way.
    }
  };
  if (t.settled || t.stop || $domState === 3 || $pageStreamCount >= $pageStreamMax) {
    drop();
    return $ioErrorMake(what + " " + path + ": the task that opened it ended, or the page holds 16 bodies", "sandbox", path);
  }
  const name = $pageStreamName();
  const out = [name, $String(status), typeof type === "string" ? type : ""];
  const bad = $pageDeclaredHeaders(res, what, path, out);
  if (bad !== null) {
    drop();
    return bad;
  }
  const rec = new $PageStream(name, t, controller, reader);
  $mPut($pageStreams, name, rec);
  $pageStreamCount++;
  if (t.owns === null) t.owns = [];
  else if (t.owns.length >= 2 * $pageStreamMax) {
    // A task that opens bodies all its life keeps only the open ones.
    const open = [];
    for (let i = 0; i < t.owns.length; i++) {
      if ($mGet($pageStreams, t.owns[i]) !== undefined) $listPush(open, t.owns[i]);
    }
    t.owns = open;
  }
  $listPush(t.owns, name);
  return out;
}
// A head that came after its task stopped waiting: its body goes.
function $pageStreamOrphan(out) {
  if (!$isArray(out)) return;
  const rec = $mGet($pageStreams, out[0]);
  if (rec !== undefined) $pageStreamEnd(rec, "the task that opened it stopped");
}
// Ends body `rec`: its request is aborted, and a task that waits on a read
// of it wakes to an `IoError` that says `why`.
function $pageStreamEnd(rec, why) {
  if ($mGet($pageStreams, rec.name) !== rec) return;
  $mDrop($pageStreams, rec.name);
  $pageStreamCount--;
  rec.done = true;
  rec.rest = null;
  try {
    if (rec.reader !== null) $pageSettle($apply($pageReaderCancel, rec.reader, []));
  } catch (e) {
    // The body goes with the request either way.
  }
  try {
    $apply($pageAbort, rec.controller, []);
  } catch (e) {
    // As above.
  }
  const w = rec.waiter;
  rec.waiter = null;
  if (w !== null && w.task !== null) {
    $pageResume(w, $ioErrorMake("page.events: the body ended: " + why, "invalid", null));
  }
}
// Waits for `p` and drops its outcome.
async function $pageSettle(p) {
  try {
    await p;
  } catch (e) {
    // Dropped on purpose.
  }
}
// `$endOwned`, which `$openNet` sets: a task's bodies end with it.
function $pageEndOwned(t) {
  const names = t.owns;
  t.owns = null;
  for (let i = 0; i < names.length; i++) {
    const rec = $mGet($pageStreams, names[i]);
    if (rec !== undefined && rec.owner === t) $pageStreamEnd(rec, "the task that opened it ended");
  }
}
// The body `cap` and `name` name, open, or undefined.
function $pageStreamAt(cap, name) {
  if (cap !== $pageNetValue || typeof name !== "string") return undefined;
  return $mGet($pageStreams, name);
}
// `net.take(body)`: whether this reader claimed the body, which no reader
// had before.
function $pageStreamTake(cap, name) {
  const rec = $pageStreamAt(cap, name);
  if (rec === undefined || rec.taken) return false;
  rec.taken = true;
  return true;
}
// `net.close(body)`: whether it was open; it is not now.
function $pageStreamClose(cap, name) {
  const rec = $pageStreamAt(cap, name);
  if (rec === undefined) return false;
  $pageStreamEnd(rec, "page.close closed it");
  return true;
}
// A piece of at most 64 KiB of `u8`, as `Bytes`; the rest stays for the
// next read.
function $pageStreamGive(rec, u8) {
  if (u8.length > $pageStreamPiece) {
    rec.rest = $apply($pageSubarray, u8, [$pageStreamPiece, u8.length]);
    return $bytesFromU8(u8, $pageStreamPiece);
  }
  rec.rest = null;
  return $bytesFromU8(u8, u8.length);
}
// `piece <= net.chunk(body)`: the body's next piece, empty at its end.
function $pageStreamChunk(cap, name) {
  const t = $current;
  const rec = $pageStreamAt(cap, name);
  if (rec === undefined) {
    t.input = $ioErrorMake("page.events: the body is closed, or ended with the task that opened it", "invalid", null);
    return $RESUME;
  }
  // Only a reader that `net.take` let in reads: an `Events` made by hand
  // takes no piece of a body that `page.events` or `page.text` reads.
  if (!rec.taken) {
    t.input = $ioErrorMake("page.events: no reader took this body: read it with page.events or page.text", "invalid", null);
    return $RESUME;
  }
  if (rec.waiter !== null) {
    t.input = $ioErrorMake("page.events: another task reads this body", "invalid", null);
    return $RESUME;
  }
  if (rec.rest !== null) {
    t.input = $pageStreamGive(rec, rec.rest);
    return $RESUME;
  }
  if (rec.done) {
    $pageStreamEnd(rec, "it ended");
    t.input = $bytesFromU8(new $Uint8ArrayCtor(0), 0);
    return $RESUME;
  }
  // A stop of the reader ends the body: a read in flight cannot be undone.
  const w = new $PageWait(t, () => $pageStreamEnd(rec, "its reader stopped"));
  rec.waiter = w;
  $pageStreamRead(rec, w);
  return $pagePark(w);
}
async function $pageStreamRead(rec, w) {
  let out;
  try {
    const r = await $apply($pageRead, rec.reader, []);
    if ($mGet($pageStreams, rec.name) !== rec) return;
    if (r.done) {
      // Read to its end, the body no longer counts as open.
      rec.waiter = null;
      $pageStreamEnd(rec, "it ended");
      out = $bytesFromU8(new $Uint8ArrayCtor(0), 0);
    } else {
      out = $pageStreamGive(rec, r.value);
    }
  } catch (e) {
    if ($mGet($pageStreams, rec.name) !== rec) return;
    rec.waiter = null;
    $pageStreamEnd(rec, "the connection broke");
    out = $ioErrorMake("page.events: the body broke off: " + $errorText(e), "unreachable", null);
  }
  if (rec.waiter === w) rec.waiter = null;
  try {
    if (w.task !== null) $pageResume(w, out);
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}
// The reply, read in its own microtasks with no task current: its status
// as an `IoError`'s kind, or its body as strict UTF-8.
async function $pageFetched(w, p, what, path, reply, orphan) {
  let out;
  try {
    const res = await p;
    // Offline, item 3: a sign-out clears before the program sees it.
    await $offlineSignedOut(res);
    out = await reply(res, what, path, w.abort);
  } catch (e) {
    out = $ioErrorMake(what + " " + path + ": no answer", "unreachable", path);
  }
  $mDrop($pageFetches, w);
  try {
    if (w.task !== null) $pageResume(w, out);
    else if (orphan !== null) orphan(out);
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}
const $pageMaxBody = 16777216;
async function $pageReply(res, what, path) {
  if ($apply($pageResType, res, []) === "opaqueredirect") {
    return $ioErrorMake(what + " " + path + ": the server redirected, which a page's net never follows", "sandbox", path);
  }
  const status = $apply($mResStatus, res, []);
  if (!$apply($mResOk, res, [])) {
    const kind =
      status === 401 || status === 403 ? "permission" : status === 404 || status === 410 ? "notFound" : status === 413 ? "tooLarge" : "other";
    // The body is not read: its transfer stops.
    try {
      const body = $apply($pageResBody, res, []);
      if (body !== null) await $apply($pageReaderCancel, $apply($pageGetReader, body, []), []);
    } catch (e) {
      // It goes with the response either way.
    }
    return $ioErrorMake(what + " " + path + ": status " + $String(status), kind, path);
  }
  return $pageBody(res, what, path);
}
// Item 4's reply: any status, its body, and the declared reply headers it
// carries, in the order the page's script names them. A declared header
// whose value is not printable ASCII makes the reply an `invalidData`
// error, never other text. With `raw` (`page.sendBytes`), the body is
// the reply's bytes as they came, at most 16 MiB, and the reply is the
// tuple `([status, name, value, ...], body)`.
async function $pageReplyAll(res, what, path, controller, raw) {
  if ($apply($pageResType, res, []) === "opaqueredirect") {
    return $ioErrorMake(what + " " + path + ": the server redirected, which a page's net never follows", "sandbox", path);
  }
  const status = $apply($mResStatus, res, []);
  const body = await $pageBody(res, what, path, raw === true);
  if ($isIoError(body)) return body;
  const out = raw === true ? [$String(status)] : [$String(status), body];
  const bad = $pageDeclaredHeaders(res, what, path, out);
  if (bad !== null) return bad;
  return raw === true ? $tuple({ __proto__: $NoProto, 0: out, 1: body }) : out;
}
function $pageReplyBytes(res, what, path, controller) {
  return $pageReplyAll(res, what, path, controller, true);
}
// Pushes onto `out` the name and value of each reply header the page's
// `data-lsc-reply-headers` names and `res` carries, in that order: null,
// or the `invalidData` error of a value that is not printable ASCII.
function $pageDeclaredHeaders(res, what, path, out) {
  const list = $pageReplyHeaders;
  if (list === null || list.n === 0) return null;
  const headers = $apply($mResHeaders, res, []);
  for (let i = 0; i < list.n; i++) {
    const name = $mGet(list.m, i);
    const value = $apply($mHeaderGet, headers, [name]);
    if (typeof value === "string") {
      if (!$pagePrintable(value)) {
        return $ioErrorMake(what + " " + path + ": reply header " + name + "'s value holds more than printable ASCII, space and tab", "invalidData", path);
      }
      $listPush(out, name);
      $listPush(out, value);
    }
  }
  return null;
}
// A reply's body as strict UTF-8, at most 16 MiB, or an `IoError`; with
// `raw`, the same bytes as `Bytes`, never decoded.
async function $pageBody(res, what, path, raw) {
  const stream = $apply($pageResBody, res, []);
  const chunks = [];
  let total = 0;
  if (stream !== null) {
    const reader = $apply($pageGetReader, stream, []);
    for (;;) {
      const r = await $apply($pageRead, reader, []);
      if (r.done) break;
      const v = r.value;
      total += v.length;
      if (total > $pageMaxBody) {
        try {
          await $apply($pageReaderCancel, reader, []);
        } catch (e) {
          // The body is dropped either way.
        }
        return $ioErrorMake(what + " " + path + ": the reply is over 16 MiB", "tooLarge", path);
      }
      $listPush(chunks, v);
    }
  }
  // Straight into the `Bytes` buffer: one copy of the body, not two.
  const buf = $bytesBuffer(total, total);
  const u8 = buf.u8;
  let at = 0;
  for (let i = 0; i < chunks.length; i++) {
    const c = chunks[i];
    for (let k = 0; k < c.length; k++) u8[at + k] = c[k];
    at += c.length;
  }
  const bytes = $bytesMake(buf, total);
  if (raw === true) return bytes;
  const text = $bytesText(bytes);
  if (typeof text !== "string") return $ioErrorMake(what + " " + path + ": the reply is not UTF-8", "invalidData", path);
  if ($mAnyHost && what === "net.get" && $mGranted($mFrom, path)) $mSawReply(text, $mSee);
  // F23: the URLs a leave-from post's reply held, kept apart.
  if ($leaveFrom !== null && what === "net.post" && $mGranted($leaveFrom, path)) $mSawReply(text, $leaveSee);
  // The strings a text-from read's reply, or a
  // text-from-posts post's, held whole.
  const texts = what === "net.get" ? $textFrom : what === "net.post" ? $textFromPosts : null;
  if (texts !== null && $mGranted(texts, path)) {
    try {
      $textSawReply(text);
    } catch (e) {
      // A reply that cannot be walked holds no text; the read stands.
    }
  }
  if ($rtcFromPosts !== null && $rtcOnReply !== null && what === "net.post" && $mGranted($rtcFromPosts, path)) {
    $rtcOnReply(text);
  }
  return text;
}

// F26 (item 4): the header names the script's attribute `name` grants,
// into `list`: "", or what is wrong. A name is an HTTP token (RFC 9110)
// of 1 to 64 bytes, given once; `refused` says why one may not be.
function $pageReadHeaders(script, name, list, refused) {
  const text = $apply($domGetAttribute, script, [name]);
  if (text === null || text === "") return "";
  let bad = "";
  $mEachWord(text, (w) => {
    if (w === "") return true;
    if (w.length > 64 || !$mAll(w, $pageTokenChar)) {
      bad = name + " holds \"" + w + "\", which is not a header name: 1 to 64 of A-Z a-z 0-9 and ! # $ % & ' * + - . ^ _ ` | ~";
      return false;
    }
    const low = $mLower(w);
    const why = refused(low);
    if (why !== "") {
      bad = name + " holds \"" + w + "\", " + why;
      return false;
    }
    if ($pageHeaderListed(list, low)) {
      bad = name + " holds \"" + w + "\" twice";
      return false;
    }
    $mAdd(list, w);
    return true;
  });
  return bad;
}
function $pageTokenChar(c) {
  return $mIsLetter(c) || $mIsDigit(c) || c === 33 || (c >= 35 && c <= 39) || c === 42 || c === 43 || c === 45 ||
    c === 46 || c === 94 || c === 95 || c === 96 || c === 124 || c === 126;
}
// Why a page may not set request header `low` (lowercase): the fetch
// standard's forbidden names, which a browser drops without a word;
// `content-type`, which the body sets; the method overrides, which some
// servers honour, so a declared method never becomes another; and the
// path and proxy overrides, for the same reason with paths.
const $pageForbiddenRequest = $ObjectFreeze([
  "accept-charset", "accept-encoding", "connection", "content-length", "cookie", "cookie2", "date", "dnt",
  "expect", "host", "keep-alive", "origin", "referer", "set-cookie", "te", "trailer", "transfer-encoding",
  "upgrade", "via",
]);
function $pageRefusedRequest(low) {
  for (let i = 0; i < $pageForbiddenRequest.length; i++) {
    if (low === $pageForbiddenRequest[i]) return "which the browser sets itself and a page cannot";
  }
  if ($mStarts(low, "proxy-") || $mStarts(low, "sec-") || $mStarts(low, "access-control-request-")) {
    return "which the browser sets itself and a page cannot";
  }
  if (low === "content-type") return "which the body sets: page.Json or page.Form";
  if (low === "x-http-method" || low === "x-http-method-override" || low === "x-method-override") {
    return "which would send a method the page does not declare";
  }
  if (low === "x-original-url" || low === "x-rewrite-url" || low === "forwarded" || low === "x-real-ip" ||
    $mStarts(low, "x-forwarded-")) {
    return "which some servers route by, so it would reach a path or origin the page does not declare";
  }
  return "";
}
// Why a page may not read reply header `low`: a cookie, which the browser
// never shows a page.
function $pageRefusedReply(low) {
  if (low === "set-cookie" || low === "set-cookie2") return "which the browser never shows a page";
  return "";
}

// `dom.links` (item 3).
function $linksDocPath() {
  const u = new $mUrl($apply($mDocUrl, $domDocument, []));
  return $apply($pageUrlPath, u, []) + $apply($pageUrlSearch, u, []);
}
function $linksMove(push, path) {
  const what = push ? "dom.links.push" : "dom.links.replace";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox", path);
  if ($linksElsewhere) {
    return $ioErrorMake(
      what + ": this page has several islands, and history is the one's whose script has data-lsc-history",
      "sandbox",
      path
    );
  }
  // F23: a push's `navigate` event would end a leaving load's.
  if ($loadLeaving) return $ioErrorMake(what + ": the page is already leaving", "sandbox", path);
  if (typeof path !== "string" || !$mPatternOk(path) || !$mGranted($mLinks, path)) {
    return $ioErrorMake(what + ": " + path + " is not a path the page declares in data-lsc-links", "sandbox", path);
  }
  try {
    $apply(push ? $pagePush : $pageReplace, $pageHistory, [null, "", $mAbsolute(path)]);
  } catch (e) {
    return $ioErrorMake(what + " " + path + ": " + $errorText(e), "other", path);
  }
  $linksRehash();
  return null;
}
// A `#id` link names the URL it was written against: the document's now,
// after a push, a replace, Back or Forward.
function $linksRehash() {
  $apply($mapForEachFn, $mById, [
    (info) => {
      if (info.hash !== undefined && !info.dead) $apply($domSetAttribute, info.node, ["href", $mAbsolute(info.hash)]);
    },
  ]);
}
function $linksPush(path) {
  return $linksMove(true, path);
}
function $linksReplace(path) {
  return $linksMove(false, path);
}
function $linksPath() {
  return $linksDocPath();
}
function $linksQuery(name) {
  const u = new $mUrl($apply($mDocUrl, $domDocument, []));
  const v = $apply($pageParamGet, $apply($pageUrlParams, u, []), [name]);
  return typeof v === "string" ? v : null;
}
// Back or Forward: a declared path waits for `dom.links.next()`, at most
// 16, the oldest going first.
function $linksPopped() {
  try {
    $linksRehash();
    const p = $linksDocPath();
    if (!$mGranted($mLinks, p)) return;
    if ($linksWaiter !== null) {
      const w = $linksWaiter;
      $linksWaiter = null;
      $pageResume(w, p);
      return;
    }
    $mPut($linksQueue, $linksTail, p);
    $linksTail++;
    if ($linksTail - $linksHead > 16) {
      $mDrop($linksQueue, $linksHead);
      $linksHead++;
    }
  } catch (e) {
    $domConsoleLine("lsc: the page dropped a Back or Forward: " + $errorText(e));
  }
}
function $linksNext() {
  const t = $current;
  if ($linksHead !== $linksTail) {
    t.input = $mGet($linksQueue, $linksHead);
    $mDrop($linksQueue, $linksHead);
    $linksHead++;
    return $RESUME;
  }
  if ($linksWaiter !== null) {
    // A second task's wait: the page fails, loudly, and the task waits
    // until it is stopped, as the first does once the root failed.
    $domFail("lsc: dom.links.next waits in one task at a time: start one subscription to Back and Forward");
    return $pagePark(new $PageWait(t, null));
  }
  const w = new $PageWait(t, () => {
    $linksWaiter = null;
  });
  $linksWaiter = w;
  return $pagePark(w);
}

// ---------------------------------------------------------------------
// Full loads, which leave the page: ReadyGo sends a signed-out user to its sign-in
// page on a 401, and its reconnect to the URL a post's reply gave, an
// identity provider's page on another host. `dom.links.push` keeps the
// page; these two leave it.
//
// 1. `dom.links.load(path)` loads a same-origin path the script's
//    `data-lsc-loads` names whole: no `*`, so typed text cannot ride in
//    the path into the server's logs or the browser's history.
// 2. `dom.links.leave(url)` loads an `https:` URL with a plain host that
//    the script's `data-lsc-leave-to` names (no `*`), and that a reply to
//    a `net.post` of one of its `data-lsc-leave-from` paths held whole:
//    the newest 64 such URLs, found as a link source's is
//    (`$mSawReply`), and kept apart from them. Each grant needs the
//    other, and naming a host here lets no link reach it.
// 3. Anything else is a `SandboxError` that names the rule, never the
//    path or URL, and nothing loads. A page whose script grants none
//    refuses each call, and starts as before.
// 4. Through `Location`'s own `assign`, captured at load and called with
//    `$apply`. Once the browser has the URL the call gives null, and the
//    page is leaving: it runs on until the browser unloads it, so records
//    and replies may still reach the loop, which stops its own work.
// 5. The latch: once a load starts, each later `load`, `leave`, `push`
//    and `replace` is a `SandboxError` ("the page is already leaving"), so
//    a loop of calls cannot pick one held URL or path a call. A page back
//    from the back/forward cache (`pageshow` with `persisted`), or a load
//    the browser dropped (the Navigation API's `navigateerror`, after the
//    call: a cancel inside `assign` comes before the latch is set), clears
//    it. `push` and `replace` wait too: their `navigate` event would end
//    the leaving load's with a `navigateerror`.
// ---------------------------------------------------------------------
const $loadPlace = globalThis.location;
const $loadAssign =
  $loadPlace !== null && typeof $loadPlace === "object" && typeof $loadPlace.assign === "function" ? $loadPlace.assign : null;
const $loadNavigation = globalThis.navigation;
const $loadPersisted =
  typeof globalThis.PageTransitionEvent === "function" ? $findGetter(globalThis.PageTransitionEvent.prototype, "persisted") : undefined;
let $loadLeaving = false;
let $loadPaths = null;
let $leaveFrom = null;
let $leaveHosts = null;
const $leaveSeen = $mMap();
const $leaveSlots = $mMap();
let $leaveNext = 0;
// A URL a leave-from post's reply held, into a ring of 64.
function $leaveSee(url) {
  if (url.length > 2048 || !$mStarts(url, "https://")) return;
  const at = $leaveNext;
  const old = $mGet($leaveSlots, at);
  if (old !== undefined && $mGet($leaveSeen, old) === at) $mDrop($leaveSeen, old);
  $mPut($leaveSlots, at, url);
  $mPut($leaveSeen, url, at);
  $leaveNext = (at + 1) % 64;
}
// The paths the script's `attr` names into `list`, each one the page
// posts to, named as its data-lsc-posts names it, or no reply of it could
// ever count: "", or what is wrong (F23's leave-from, and the
// text-from-posts).
function $pagePostPaths(script, attr, list) {
  const bad = $mReadPaths(script, attr, list);
  if (bad !== "") return bad;
  for (let i = 0; i < list.n; i++) {
    const p = $mGet(list.m, i);
    let posted = false;
    for (let k = 0; $pagePosts !== null && k < $pagePosts.n; k++) if ($mGet($pagePosts.m, k) === p) posted = true;
    if (!posted) return attr + " holds \"" + p + "\", which data-lsc-posts does not grant: name each such path as data-lsc-posts names it";
  }
  return "";
}
// The script's three grants (item 1 and 2): "" when all is well, else
// what is wrong, which stops `main` before it runs.
function $loadRead(script) {
  if ($apply($domGetAttribute, script, ["data-lsc-loads"]) !== null) {
    const paths = $mList();
    const bad = $mReadPaths(script, "data-lsc-loads", paths);
    if (bad !== "") return bad;
    for (let i = 0; i < paths.n; i++) {
      const p = $mGet(paths.m, i);
      if ($pageFind(p, 42) >= 0) return "data-lsc-loads holds \"" + p + "\", a pattern: name each path a full load may go to whole";
    }
    $loadPaths = paths;
  }
  const from = $mList();
  const bad = $pagePostPaths(script, "data-lsc-leave-from", from);
  if (bad !== "") return bad;
  const hosts = $mList();
  let wrong = "";
  $mEachWord($apply($domGetAttribute, script, ["data-lsc-leave-to"]) || "", (w) => {
    if (w === "") return true;
    if ($mHostOk(w)) {
      $mAdd(hosts, w);
      return true;
    }
    wrong =
      $pageFind(w, 42) >= 0
        ? "data-lsc-leave-to holds \"" + w + "\", a pattern: name each host a page may leave to whole"
        : "data-lsc-leave-to holds \"" + w + "\", which is not a lowercase host name: name each host a page may leave to";
    return false;
  });
  if (wrong !== "") return wrong;
  if ((hosts.n > 0) !== (from.n > 0)) return "data-lsc-leave-to and data-lsc-leave-from need each other";
  if (hosts.n > 0) {
    $leaveHosts = hosts;
    $leaveFrom = from;
  }
  // The latch's two ways back (item 5), heard only on a page that grants a
  // full load.
  if ($loadPaths !== null || $leaveHosts !== null) {
    $islandListen($mGlobal, "pageshow", $loadShown);
    if ($loadNavigation !== null && typeof $loadNavigation === "object") {
      $islandListen($loadNavigation, "navigateerror", $loadDropped);
    }
  }
  return "";
}
function $loadShown(e) {
  try {
    if (typeof $loadPersisted === "function" && $apply($loadPersisted, e, []) === true) $loadLeaving = false;
  } catch (err) {
    // An event that is no page transition's leaves the latch as it was.
  }
}
function $loadDropped() {
  $loadLeaving = false;
}
function $loadRefused(what, why) {
  return $ioErrorMake(what + ": " + why + ", so nothing loads", "sandbox");
}
// The full load itself, of a path written whole against the document's
// URL, or of a URL as it is.
function $loadGo(what, target, path) {
  if ($loadAssign === null) return $ioErrorMake(what + ": this browser cannot load a page", "unsupported");
  try {
    $apply($loadAssign, $loadPlace, [path ? $mAbsolute(target) : target]);
  } catch (e) {
    return $ioErrorMake(what + ": the browser refused the load", "other");
  }
  $loadLeaving = true;
  return null;
}
function $linksLoad(path) {
  const what = "dom.links.load";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if ($loadLeaving) return $loadRefused(what, "the page is already leaving");
  if ($loadPaths === null) return $loadRefused(what, "the page grants no full load: give this module's script data-lsc-loads=\"<paths>\"");
  if (typeof path !== "string" || !$mPatternOk(path) || !$mGranted($loadPaths, path)) {
    return $loadRefused(what, "the path is not one the page's data-lsc-loads names");
  }
  return $loadGo(what, path, true);
}
function $linksLeave(url) {
  const what = "dom.links.leave";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if ($loadLeaving) return $loadRefused(what, "the page is already leaving");
  if ($leaveHosts === null) {
    return $loadRefused(what, "the page grants no leaving: give this module's script data-lsc-leave-to=\"<hosts>\" and data-lsc-leave-from=\"<post paths>\"");
  }
  if (typeof url !== "string" || !$mStarts(url, "https://")) return $loadRefused(what, "the URL is not an https: URL");
  const host = $mHostOf(url);
  if (!$mHostOk(host) || !$mAll($mCut(url, 8 + host.length), (k) => k > 32 && k < 127 && k !== 92)) {
    return $loadRefused(what, "the URL has no plain host name, or holds a space, a control character, a backslash or a non-ASCII character");
  }
  let named = false;
  for (let i = 0; i < $leaveHosts.n; i++) if ($mGet($leaveHosts.m, i) === host) named = true;
  if (!named) return $loadRefused(what, "the URL's host is not one the page's data-lsc-leave-to names");
  if ($mGet($leaveSeen, url) === undefined) {
    return $loadRefused(what, "the URL is not one that a reply to a post to a data-lsc-leave-from path held whole");
  }
  return $loadGo(what, url, false);
}

// A page's `storage`: keys under `lsc:<prefix>:`, where the script's
// `data-lsc-storage` names the prefix, kept in IndexedDB ("`storage` on
// IndexedDB", below), moved from `localStorage` where they lived
// before. A value of `storage` is a frozen object whose names
// (`storage.under`) the runtime keeps; at most 4,096 keys and 67,108,864
// UTF-16 units of names and values under one prefix, and 4,194,304
// units a value. `localStorage` itself serves `storage.local`, the move
// and the sign-out's clear.
const $storageP = typeof globalThis.Storage === "function" ? globalThis.Storage.prototype : null;
const $storageGet = $storageP === null ? null : $storageP.getItem;
const $storageSet = $storageP === null ? null : $storageP.setItem;
const $storageRemove = $storageP === null ? null : $storageP.removeItem;
const $storageKey = $storageP === null ? null : $storageP.key;
const $storageLength = $storageP === null ? undefined : $findGetter($storageP, "length");
let $pageWantsStorage = false;
let $storagePrefix = null;
let $storageRoot = null;
const $storageNames = new $WeakMapCtor();
function $storageMake(under) {
  const v = $ObjectFreeze({ __proto__: null });
  $apply($weakMapSetFn, $storageNames, [v, under]);
  return v;
}
function $pageStorage() {
  if ($storageRoot === null) $storageRoot = $storageMake("");
  return $storageRoot;
}
function $storageNameOk(name, most, colon) {
  return (
    typeof name === "string" &&
    name.length >= 1 &&
    name.length <= most &&
    $mAll(name, (c) => $mIsWord(c) || c === 46 || (colon && c === 58))
  );
}
// `storage.under(name)`: the keys under `name:`. A name that is not 1 to
// 64 of `A-Z a-z 0-9 _ . -` gives a value that reaches none.
function $storageUnder(parent, name) {
  const at = $apply($weakMapGetFn, $storageNames, [parent]);
  return $storageMake(typeof at !== "string" || !$storageNameOk(name, 64, false) ? null : at + name + ":");
}
// Each call is checked here, at once, then runs on IndexedDB with its
// task parked ("`storage` on IndexedDB", below). Kinds: 0 get, 1 set,
// 2 remove, 3 setIf (`expected`, the text the key must hold, or null for
// none).
function $storageOp(cap, kind, key, value, expected) {
  const t = $current;
  const what = $storageWhat(kind);
  const checked = $storageCheck(cap, kind, key, value, what);
  if (typeof checked !== "string") {
    t.input = checked;
    return $RESUME;
  }
  if (kind === 3 && expected !== null && typeof expected !== "string") {
    t.input = $ioErrorMake(what + " " + key + ": the text it expects is not a string or null", "invalid");
    return $RESUME;
  }
  const w = new $PageWait(t, null);
  $idbDeadline(w, kind, what, key);
  $idbRun(w, kind, $storagePrefix + checked, checked, value, what, key, expected);
  return $pagePark(w);
}
function $storageWhat(kind) {
  return kind === 0 ? "storage.get" : kind === 1 ? "storage.set" : kind === 2 ? "storage.remove" : "storage.setIf";
}
// The call's name under the prefix, or the `IoError` that refuses it.
function $storageCheck(cap, kind, key, value, what) {
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if ($offlineSignedOutHere) return $ioErrorMake(what + ": this page saw a sign-out, so its storage is closed until it loads again", "sandbox");
  const under = $apply($weakMapGetFn, $storageNames, [cap]);
  if (typeof under !== "string" || $storagePrefix === null) {
    return $ioErrorMake(what + ": this storage reaches no key", "sandbox");
  }
  if (!$idbUsable()) return $ioErrorMake(what + ": this browser has no IndexedDB", "unsupported");
  const name = under + key;
  if (!$storageNameOk(key, 128, true) || name.length > 128) {
    return $ioErrorMake(what + ": the key \"" + key + "\" is not 1 to 128 of A-Z a-z 0-9 _ . : - with its names", "invalid");
  }
  if ((kind === 1 || kind === 3) && value.length > $idbMostValue) {
    return $ioErrorMake(what + " " + key + ": the value is over 4,194,304 UTF-16 units", "tooLarge");
  }
  return name;
}

// ---------------------------------------------------------------------
// `storage` on IndexedDB (docs/j1-js-backend.md, "The app loop", item
// 8). `storage.get`, `set` and `remove` keep their names, types and
// waits; under them:
//
// 1. One database per origin, `lsc-storage`, with three stores: `kv`,
//    each value under its `localStorage`-style key (`lsc:<prefix>:<name>`);
//    `sizes`, each prefix's key count and UTF-16 units of names and
//    values, kept in the same read-write transaction as each set or
//    remove, so the caps need no scan; and `moved` (item 3).
// 2. Caps per prefix: 4,096 keys, 64 Mi (67,108,864) units, 4 Mi units a
//    value. The browser evicts an origin's stored data all at once when
//    it runs short, so a program that filled the quota would cost every
//    page of the origin its data; a hit is a `tooLarge` `IoError`.
// 3. The move. On a prefix's first call in a page's life, before any
//    other, one read-write transaction copies into `kv` each
//    `lsc:<prefix>:` key of `localStorage` whose value differs from its
//    `moved` entry, recording it there, and drops from `kv` and `moved`
//    each `moved` key `localStorage` no longer holds. Nothing leaves
//    `localStorage` in this release but by a sign-out's clear, so a tab on the runtime before this
//    one keeps working, and its writes arrive at the next open. After a
//    sign-out's clear, the mark `!cleared` in `moved` stops the move for
//    good.
// 4. Each call parks its task (`$pagePark`) and resumes from the
//    transaction's callbacks (`$pageResume`); one task's calls run in
//    order, and IndexedDB runs read-write transactions on a store in the
//    order they were made.
// 5. No IndexedDB, or one that will not open (some private modes): each
//    call gives an `IoError`, and the console says why once.
// 6. Every IndexedDB built-in is captured at load and called through
//    `$apply`, as the rest of the page tail does.
// 7. A page holding the database fails its root on the connection's
//    `close`, which the browser sends when it clears the site's storage
//    (a form sign-out's `Clear-Site-Data: "storage"`), so its program
//    cannot write back what it held.
// 8. A sign-out by the runtime before this one leaves `lsc!signed-out`
//    in `localStorage`; the first open after it empties the database,
//    writes the stop mark and removes the key.
// 9. The page opens the database as `main` starts, and holds it; when
//    another context deletes it or opens a later version
//    (`versionchange`), the page closes it at once and fails its root,
//    so neither waits on the other.
// 10. The island's end (an unmount, or its root failing: the dom
//    runtime's header, item 6) closes the connection too, so a stopped
//    island holds none for another context's delete or later version to
//    close and fail, and a page that unmounted an island has no
//    connection of it left over. A sign-out ends the island before it
//    clears (offline, item 3), so an end while a clear runs waits for
//    that clear, which closes the connection once it is done.
// 11. `storage.setIf(key, expected, value)` writes `value` only while the
//    key holds `expected` (null: no value), reading and writing in one
//    read-write transaction, so of two pages that read the same text
//    and both write over it, one is told `false` and writes nothing
//    (lsc/page's `saveQueue` then reads again and merges). The caps are
//    `set`'s.
// 12. Each call has a deadline, `$idbDeadlineMs` (5 s) of the page's
//    clock from its start, counted while IndexedDB still answers the
//    page's other questions: one that IndexedDB holds back that long (an
//    open queued behind another page's delete or upgrade, which that
//    page's held connection blocks for good, fires no `success`, `error`
//    or `blocked`; or a transaction behind another page's that never
//    ends) gives a `timedOut` `IoError`, and the console says so once.
//    The deadline runs in steps with a question to IndexedDB (its list of
//    databases) between them, so a browser that runs timers ahead of the
//    wall clock does not time out a call that is only slow, and an
//    IndexedDB that answers nothing at all holds the call as it holds
//    every other (`$idbDeadlineSteps`). A set,
//    setIf or remove that timed out may still be done later: its message
//    says so. The call's late answer is dropped.
// ---------------------------------------------------------------------

const $idbFactory =
  typeof globalThis.indexedDB === "object" && globalThis.indexedDB !== null && typeof globalThis.document === "object"
    ? globalThis.indexedDB
    : null;
const $idbFactoryP = $mProto("IDBFactory");
const $idbOpenFn = $mMethod($idbFactoryP, "open");
const $idbDbP = $mProto("IDBDatabase");
const $idbTransactionFn = $mMethod($idbDbP, "transaction");
const $idbCreateStoreFn = $mMethod($idbDbP, "createObjectStore");
const $idbTxP = $mProto("IDBTransaction");
const $idbObjectStoreFn = $mMethod($idbTxP, "objectStore");
const $idbTxComplete = $mSetter($idbTxP, "oncomplete");
const $idbTxAbort = $mSetter($idbTxP, "onabort");
const $idbTxError = $mGetter($idbTxP, "error");
const $idbStoreP = $mProto("IDBObjectStore");
const $idbGetFn = $mMethod($idbStoreP, "get");
const $idbPutFn = $mMethod($idbStoreP, "put");
const $idbDeleteFn = $mMethod($idbStoreP, "delete");
const $idbClearFn = $mMethod($idbStoreP, "clear");
const $idbAllKeysFn = $mMethod($idbStoreP, "getAllKeys");
const $idbAllFn = $mMethod($idbStoreP, "getAll");
const $idbRequestP = $mProto("IDBRequest");
const $idbOnSuccess = $mSetter($idbRequestP, "onsuccess");
const $idbOnError = $mSetter($idbRequestP, "onerror");
const $idbResult = $mGetter($idbRequestP, "result");
const $idbRequestError = $mGetter($idbRequestP, "error");
const $idbOpenP = $mProto("IDBOpenDBRequest");
const $idbOnUpgrade = $mSetter($idbOpenP, "onupgradeneeded");
const $idbOnClose = $mSetter($idbDbP, "onclose");
const $idbOnVersionChange = $mSetter($idbDbP, "onversionchange");
const $idbCloseFn = $mMethod($idbDbP, "close");
const $idbOnBlocked = $mSetter($idbOpenP, "onblocked");
const $idbNewVersion = $mGetter($mProto("IDBVersionChangeEvent"), "newVersion");
const $idbKeyRange = typeof globalThis.IDBKeyRange === "function" ? globalThis.IDBKeyRange : null;
const $idbBoundFn = $idbKeyRange === null ? null : $idbKeyRange.bound;
const $idbMostKeys = 4096;
const $idbMostUnits = 67108864;
const $idbMostValue = 4194304;
const $idbCleared = "!cleared";
// The open database, once a call opened it; why it cannot open, once
// that is known; and the prefixes moved in this page's life.
let $idbDb = null;
let $idbWhyNot = null;
let $idbOpening = null;
// Why the browser took this page's connection (items 7 and 9), "" while
// it has not: "closed" (a `close`, sent when the site's storage is cleared
// but also on a lost disk or a permission change, so the values may
// remain), "deleted" (another context deleted the database), "upgraded"
// (another context opened a later version, which still holds the values)
// or "ended" (the island ended and let go of it, item 10). Once set, the
// database is never opened again in this page's life.
let $idbGone = "";
// What a call the lost connection caught answers (a forced close that
// has not yet sent its `close` counts as the browser's).
function $idbGoneWhy() {
  if ($idbGone === "ended") return $domStoppedWhy();
  return $idbGone === "deleted" || $idbGone === "upgraded"
    ? "another page of this site deleted or upgraded this page's storage, so it is closed until the page loads again"
    : "this page's storage was closed by the browser, so it is closed until the page loads again";
}
// The calls waiting for `$idbGone` to be set (`$idbWhenGone`).
let $idbGoneWaiters = null;
// Settles once `$idbGone` is set.
function $idbWhenGone() {
  return new $Promise((ok) => {
    if ($idbGone !== "") {
      ok(null);
      return;
    }
    if ($idbGoneWaiters === null) $idbGoneWaiters = $mList();
    $mAdd($idbGoneWaiters, ok);
  });
}
// Sets `$idbGone` to `why` and settles every wait for it.
function $idbSetGone(why) {
  $idbGone = why;
  const waiting = $idbGoneWaiters;
  $idbGoneWaiters = null;
  for (let i = 0; waiting !== null && i < waiting.n; i++) $mGet(waiting.m, i)(null);
}
const $idbMovedHere = $mMap();

function $idbUsable() {
  return (
    $idbFactory !== null &&
    $idbOpenFn !== null &&
    $idbTransactionFn !== null &&
    $idbObjectStoreFn !== null &&
    $idbGetFn !== null &&
    typeof $idbOnSuccess === "function" &&
    typeof $idbResult === "function" &&
    $idbBoundFn !== null
  );
}

// A request's result, or its error thrown.
function $idbAsk(request) {
  return new $Promise((ok, no) => {
    $apply($idbOnSuccess, request, [() => ok($apply($idbResult, request, []))]);
    $apply($idbOnError, request, [() => no($apply($idbRequestError, request, []))]);
  });
}

// A transaction's end: its commit, or its abort thrown.
function $idbDone(tx) {
  return new $Promise((ok, no) => {
    $apply($idbTxComplete, tx, [() => ok(null)]);
    $apply($idbTxAbort, tx, [() => no($apply($idbTxError, tx, []))]);
  });
}

// A transaction on `names`. Durability is "relaxed", as `localStorage`'s
// writes always were: a set is done once the browser has it, not once
// the disk does, which is what lets a page store thousands of keys
// without a disk flush for each; a power cut can lose the last writes.
function $idbStores(db, names, mode) {
  const tx = $apply($idbTransactionFn, db, [names, mode, { durability: "relaxed" }]);
  const out = { __proto__: null, tx: tx, done: $idbDone(tx) };
  for (let i = 0; i < names.length; i++) out[names[i]] = $apply($idbObjectStoreFn, tx, [names[i]]);
  return out;
}

// Item 10: the clears under way (`$idbHold`, from a sign-out's start,
// before it fails the root); an island that ends while one runs sets
// `$idbEndAfterClear`, and the last to finish, done or not, lets go of
// the connection (`$idbRelease`).
let $idbClearing = 0;
let $idbEndAfterClear = false;
function $idbHold() {
  $idbClearing++;
}
function $idbRelease() {
  $idbClearing--;
  if ($idbClearing === 0 && $idbEndAfterClear && $idbDb !== null) $idbLetGo($idbDb);
}
// Item 10: closes `db`, this page's connection, for the island's end.
function $idbLetGo(db) {
  $idbDb = null;
  $idbOpening = null;
  $idbSetGone("ended");
  try {
    $apply($idbCloseFn, db, []);
  } catch (e) {
    // Closed either way once this page ends.
  }
}

// The database, opened once in a page's life (item 1).
function $idbOpen() {
  if ($idbGone !== "") return $Promise.reject(new $ErrorCtor("this page's storage was closed by the browser"));
  if ($idbDb !== null) return $Promise.resolve($idbDb);
  if ($idbOpening !== null) return $idbOpening;
  $idbOpening = new $Promise((ok, no) => {
    let request;
    try {
      request = $apply($idbOpenFn, $idbFactory, ["lsc-storage", 1]);
    } catch (e) {
      no(e);
      return;
    }
    $apply($idbOnUpgrade, request, [
      () => {
        const db = $apply($idbResult, request, []);
        for (const name of ["kv", "sizes", "moved"]) $apply($idbCreateStoreFn, db, [name]);
      },
    ]);
    $apply($idbOnBlocked, request, [() => no(new $ErrorCtor("another page of this site holds an older lsc-storage open"))]);
    $apply($idbOnSuccess, request, [
      () => {
        $idbDb = $apply($idbResult, request, []);
        // Item 7: the browser closes the connection when it clears the
        // site's storage (a form sign-out's `Clear-Site-Data`).
        $apply($idbOnClose, $idbDb, [
          () => {
            $idbDb = null;
            $idbOpening = null;
            $idbSetGone("closed");
            $offlineSignedOutHere = true;
            $domFail("lsc: the browser closed this site's storage (a sign-out's Clear-Site-Data, a cleared site or a lost disk), so this page stopped: load it again to go on");
          },
        ]);
        // Item 9: another context deletes the database or opens a later
        // version of it: this page lets go at once, and stops.
        const db = $idbDb;
        $apply($idbOnVersionChange, db, [
          (e) => {
            let newer = null;
            try {
              newer = $idbNewVersion === undefined ? 1 : $apply($idbNewVersion, e, []);
            } catch (err) {
              newer = 1;
            }
            try {
              $apply($idbCloseFn, db, []);
            } catch (e) {
              // Closed either way once this page ends.
            }
            $idbDb = null;
            $idbOpening = null;
            // A version that cannot be read counts as an upgrade: the values
            // may still be there.
            $idbSetGone(newer === null ? "deleted" : "upgraded");
            $offlineSignedOutHere = true;
            $domFail("lsc: another page of this site deleted or upgraded this page's storage, so this page stopped: load it again to go on");
          },
        ]);
        // Item 10: the island's end lets go of the connection. A
        // sign-out ends the island before it clears (offline, item 3),
        // and that clear needs the connection: it lets go once done.
        $islandOnEnd(() => {
          if ($idbDb !== db) return;
          if ($idbClearing > 0) {
            $idbEndAfterClear = true;
            return;
          }
          $idbLetGo(db);
        });
        // The hook above runs at once for an island that already ended,
        // so the open answers by what is left, never with a null database.
        if ($idbGone !== "") no(new $ErrorCtor($idbGoneWhy()));
        else ok(db);
      },
    ]);
    $apply($idbOnError, request, [() => no($apply($idbRequestError, request, []))]);
  });
  return $idbOpening;
}

// Item 8: a sign-out by the runtime before this one left
// `lsc!signed-out` in `localStorage`; the database goes too, once.
let $idbKeyChecked = false;
async function $idbSignedOutBefore() {
  if ($idbKeyChecked) return;
  $idbKeyChecked = true;
  let left = false;
  try {
    left = $storageP !== null && $apply($storageGet, globalThis.localStorage, [$offlineSignedOutKey]) !== null;
  } catch (e) {
    left = false;
  }
  if (!left) return;
  if (!(await $idbClear())) return;
  try {
    $apply($storageRemove, globalThis.localStorage, [$offlineSignedOutKey]);
  } catch (e) {
    // The next open clears again, which finds nothing more to clear.
  }
}

// Item 3, for `prefix` (`lsc:<prefix>:`), once in a page's life.
async function $idbMove(db, prefix) {
  if ($mHas($idbMovedHere, prefix)) return;
  const s = $idbStores(db, ["kv", "sizes", "moved"], "readwrite");
  if ((await $idbAsk($apply($idbGetFn, s.moved, [$idbCleared]))) !== undefined) {
    await s.done;
    $mPut($idbMovedHere, prefix, true);
    return;
  }
  const found = $mMap();
  const names = [];
  try {
    const area = globalThis.localStorage;
    if ($storageP !== null && $storageKey !== null && typeof $storageLength === "function" && area !== null && area !== undefined) {
      const n = $apply($storageLength, area, []);
      for (let i = 0; i < n; i++) {
        const k = $apply($storageKey, area, [i]);
        if (typeof k === "string" && $mStarts(k, prefix) && k.length > prefix.length) {
          const v = $apply($storageGet, area, [k]);
          if (typeof v === "string") {
            $mPut(found, k, v);
            names.push(k);
          }
        }
      }
    }
  } catch (e) {
    // A page with no `localStorage` has nothing to move.
  }
  // All of it read in a few requests, issued together: the `moved`
  // record whole (its values are what `localStorage` held, at most its
  // own small quota), and `kv` only for the keys that change.
  const range = $apply($idbBoundFn, $idbKeyRange, [prefix, prefix + "\uffff"]);
  const [size, movedKeys, movedValues] = await $Promise.all([
    $idbAsk($apply($idbGetFn, s.sizes, [prefix])),
    $idbAsk($apply($idbAllKeysFn, s.moved, [range])),
    $idbAsk($apply($idbAllFn, s.moved, [range])),
  ]);
  const was = $mMap();
  for (let i = 0; i < movedKeys.length; i++) $mPut(was, movedKeys[i], movedValues[i]);
  const copy = [];
  for (let i = 0; i < names.length; i++) if ($mGet(was, names[i]) !== $mGet(found, names[i])) copy.push(names[i]);
  const drop = [];
  for (let i = 0; i < movedKeys.length; i++) if (!$mHas(found, movedKeys[i])) drop.push(movedKeys[i]);
  const olds = await $Promise.all(copy.concat(drop).map((k) => $idbAsk($apply($idbGetFn, s.kv, [k]))));
  let keys = size === undefined ? 0 : size.keys;
  let units = size === undefined ? 0 : size.units;
  for (let i = 0; i < copy.length; i++) {
    const k = copy[i];
    const v = $mGet(found, k);
    const old = olds[i];
    const name = k.length - prefix.length;
    if (typeof old === "string") units -= name + old.length;
    else keys += 1;
    units += name + v.length;
    $apply($idbPutFn, s.kv, [v, k]);
    $apply($idbPutFn, s.moved, [v, k]);
  }
  for (let i = 0; i < drop.length; i++) {
    const k = drop[i];
    const old = olds[copy.length + i];
    if (typeof old === "string") {
      keys -= 1;
      units -= k.length - prefix.length + old.length;
      $apply($idbDeleteFn, s.kv, [k]);
    }
    $apply($idbDeleteFn, s.moved, [k]);
  }
  $apply($idbPutFn, s.sizes, [{ keys: keys, units: units }, prefix]);
  await s.done;
  $mPut($idbMovedHere, prefix, true);
}

// One call (kind 0 get, 1 set, 2 remove, 3 setIf) on the database: its
// value, or an `IoError` for a cap; a setIf gives whether it wrote.
async function $idbDo(db, kind, full, name, value, what, key, expected) {
  if (kind === 0) {
    const s = $idbStores(db, ["kv"], "readonly");
    const v = await $idbAsk($apply($idbGetFn, s.kv, [full]));
    await s.done;
    return typeof v === "string" ? v : null;
  }
  const s = $idbStores(db, ["kv", "sizes"], "readwrite");
  const old = await $idbAsk($apply($idbGetFn, s.kv, [full]));
  // Item 11: in the same transaction as the write, so no other page's
  // write comes between the compare and the put.
  if (kind === 3 && (typeof old === "string" ? old : null) !== expected) {
    await s.done;
    return false;
  }
  const size = await $idbAsk($apply($idbGetFn, s.sizes, [$storagePrefix]));
  let keys = size === undefined ? 0 : size.keys;
  let units = size === undefined ? 0 : size.units;
  if (typeof old === "string") {
    keys -= 1;
    units -= name.length + old.length;
  }
  if (kind === 1 || kind === 3) {
    keys += 1;
    units += name.length + value.length;
    if (keys > $idbMostKeys) {
      await s.done;
      return $ioErrorMake(what + " " + key + ": the page's storage holds 4,096 keys already", "tooLarge");
    }
    if (units > $idbMostUnits) {
      await s.done;
      return $ioErrorMake(what + " " + key + ": the page's storage would pass 67,108,864 UTF-16 units", "tooLarge");
    }
    $apply($idbPutFn, s.kv, [value, full]);
  } else if (typeof old === "string") {
    $apply($idbDeleteFn, s.kv, [full]);
  }
  $apply($idbPutFn, s.sizes, [{ keys: keys, units: units }, $storagePrefix]);
  await s.done;
  return kind === 3 ? true : null;
}

// Item 12: how long a call may wait for IndexedDB, of the page's clock,
// in `$idbDeadlineSteps` steps. Between two steps the page asks
// IndexedDB for its list of databases and arms the next step only once
// that answers. A call that waits on another page does not hold the list
// back: an open queued behind another page's delete, or a transaction
// behind another page's (tests/dom_queue.rs, `blocked` and `held`, time
// both out). The list does come after the IndexedDB work this page
// queued before it, so in a browser that runs the page's timers ahead of
// the wall clock (headless Chrome's virtual time, which leaps to the next
// timer when the page is idle) a slow first open slows the steps with it
// and is not counted as a hang (tests/dom_target.rs's Chrome pages, which
// a single 5 s timer timed out). A browser whose IndexedDB answers
// nothing at all, not even the list, holds the call, as it holds every
// IndexedDB call. The timers are the library runtime's (`$timeoutArm`).
const $idbDeadlineMs = 5000;
const $idbDeadlineSteps = 20;
const $idbDatabasesFn = $mMethod($idbFactoryP, "databases");
let $idbSaidLate = false;
// Item 12: resumes `w`'s task with a `timedOut` `IoError` once the last
// step passes with no answer; the answer, when it comes, stops the
// current step's timer (`$idbRun`), and `$pageResume` drops whichever
// comes second.
function $idbDeadline(w, kind, what, key) {
  $idbDeadlineStep(w, kind, what, key, 1);
}
function $idbDeadlineStep(w, kind, what, key, step) {
  w.deadline = $timeoutArm($now() + $idbDeadlineMs / $idbDeadlineSteps, () => {
    w.deadline = null;
    if (w.task === null) return;
    if (step < $idbDeadlineSteps) $idbDeadlineNext(w, kind, what, key, step);
    else $idbTimedOut(w, kind, what, key);
  });
}
async function $idbDeadlineNext(w, kind, what, key, step) {
  if ($idbFactory !== null && $idbDatabasesFn !== null) {
    try {
      await $apply($idbDatabasesFn, $idbFactory, []);
    } catch (e) {
      // A refused list says nothing about the call: the next step runs.
    }
  }
  if (w.task !== null && w.deadline === null) $idbDeadlineStep(w, kind, what, key, step + 1);
}
function $idbTimedOut(w, kind, what, key) {
  const why = $idbDb === null
    ? "IndexedDB did not open lsc-storage in 5 s: another page of this site may hold it open while it is deleted or upgraded"
    : "IndexedDB gave no answer in 5 s: another page of this site may hold lsc-storage in a long transaction";
  const maybe = kind === 0 ? "" : kind === 2 ? "; it may still be removed" : "; the value may still be written";
  if (!$idbSaidLate) {
    $idbSaidLate = true;
    $domConsoleLine("lsc: storage: " + why);
  }
  try {
    $pageResume(w, $ioErrorMake(what + " " + key + ": " + why + maybe, "timedOut"));
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}

// Whether the browser is closing `db`: a forced close (a clear of the
// site's storage, say) aborts the connection's transactions before its
// `close` event comes, and from then on refuses a new transaction.
function $idbClosing(db) {
  try {
    $apply($idbTransactionFn, db, [["kv"], "readonly"]);
    return false;
  } catch (e) {
    return true;
  }
}

// A parked call's whole run, with no task current: open, move, then the
// call; its outcome resumes the task.
async function $idbRun(w, kind, full, name, value, what, key, expected) {
  let out;
  let db = null;
  try {
    db = await $idbOpen();
    await $idbSignedOutBefore();
    await $idbMove(db, $storagePrefix);
    // A lost connection names its own cause (a delete or later version
    // that let this call's move finish), ahead of the sign-out flag it
    // also sets.
    out = $idbGone !== ""
      ? $ioErrorMake(what + ": " + $idbGoneWhy(), "sandbox")
      : $offlineSignedOutHere
        ? $ioErrorMake(what + ": this page saw a sign-out, so its storage is closed until it loads again", "sandbox")
        : $domState === 3
          ? $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox")
          : await $idbDo(db, kind, full, name, value, what, key, expected);
  } catch (e) {
    // A forced close (a clear of the site's storage, say) aborts the
    // connection's transactions before its `close` comes: a call that
    // failed on an open connection waits up to 250 ms for it.
    if ($idbGone === "" && db !== null) await $Promise.race([$idbWhenGone(), $offlineAfter(250)]);
    if ($idbGone !== "" || (db !== null && $idbClosing(db))) {
      // The browser or another context took the connection (items 7 and
      // 9): the page has stopped and said why, and this call says the same.
      out = $ioErrorMake(what + ": " + $idbGoneWhy(), "sandbox");
    } else {
      if ($idbWhyNot === null) {
        $idbWhyNot = $errorText(e);
        $domConsoleLine("lsc: storage: IndexedDB refused: " + $idbWhyNot);
      }
      out = $ioErrorMake(what + " " + key + ": the browser refused: " + $errorText(e), "other");
    }
  }
  if (w.deadline !== null) {
    $timeoutStop(w.deadline);
    w.deadline = null;
  }
  try {
    if (w.task !== null) $pageResume(w, out);
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}

// The sign-out's clear of the database (offline, item 3): every store
// emptied, then the mark that stops the move. True once this page's clear
// committed with the connection still held; false once the connection
// went, before or during the clear, whatever took it, so
// `lsc!signed-out` stays and the next open empties what is left and
// writes the stop mark (after a delete, the fresh database would
// otherwise have no mark, and the move would read an old tab's later
// `localStorage` writes into the next person's store).
async function $idbClear() {
  if (!$idbUsable()) return true;
  if ($idbGone !== "") return false;
  // Counted from here, before the first wait (a sign-out holds from its
  // own start, before it fails the root: offline's `$offlineHeard`).
  $idbHold();
  try {
    const db = await $idbOpen();
    const s = $idbStores(db, ["kv", "sizes", "moved"], "readwrite");
    $apply($idbClearFn, s.kv, []);
    $apply($idbClearFn, s.sizes, []);
    $apply($idbClearFn, s.moved, []);
    $apply($idbPutFn, s.moved, [true, $idbCleared]);
    await s.done;
    // Another context's delete or later version that arrived while this
    // clear ran waits for it to commit, then may take the stop mark with
    // the database: the key stays, so the next open writes the mark again.
    return $idbGone === "";
  } finally {
    // Item 10: an island that ended while this clear ran lets go now,
    // done or not.
    $idbRelease();
  }
}

// ---------------------------------------------------------------------
// A page's title, its status and its desktop notifications, the page
// operations `/live` has from browser host v2 today.
//
// 1. `dom.title.get()` reads the document's title, and
//    `dom.title.set(text)` writes it, if the script grants
//    `data-lsc-title`; text over 1,024 UTF-16 units is clipped, never
//    inside a surrogate pair, and ends with an ellipsis, as v2 does.
// 2. `dom.status.visible()`, `dom.status.online()` and
//    `dom.status.focused()` read whether the page is shown, whether the
//    browser says it is online, and whether its document has the focus
//    (`document.hasFocus()`), and `c <= dom.status.next()` gives each
//    change, "visible", "hidden", "online", "offline", "focused" or
//    "unfocused" (the window's own focus and blur), oldest first, 16
//    waiting at most. They need no grant: they reach nothing outside the
//    page.
// 3. `dom.notify`, if the script grants `data-lsc-notify`:
//    `permission()`; `p <= dom.notify.ask()`, the browser's prompt, only
//    within 5 s of a click the loop took, once a click, as a browser's
//    transient activation goes; `show(title, body, tag)`, text only (no
//    icon, image or badge, each a URL the browser would fetch), at most
//    10 in 60 s; and `t <= dom.notify.next()`, the tag of a notification
//    the user clicked, which focuses the page first, 16 waiting at most.
//    The app opens a path with `dom.links.push`, declared paths only.
// 4. F27b: `dom.title.set` and `dom.notify.show` take only text
//    from the page's own server or its HTML, so what the user typed
//    reaches neither: `""`, a JSON string that a `net.get` reply (up to
//    1 MiB) from one of the script's `data-lsc-text-from` paths held
//    whole, or one of the templates `data-lsc-title` or `data-lsc-notify`
//    holds (between `|`), where `#` stands for 1 to 9 digits, so `#`
//    alone lets a bare count through. Else a `SandboxError` that names
//    the rule, not the text. Since text-from-posts,
//    a successful `net.post` reply from one of the script's
//    `data-lsc-text-from-posts` paths (each one `data-lsc-posts` names,
//    as written there, or the page does not start) holds text too, in
//    the same ring: ReadyGo's claim link, which a post mints.
// ---------------------------------------------------------------------
const $pagePerfNow = typeof globalThis.Performance === "function" ? globalThis.Performance.prototype.now : null;
const $pagePerf = globalThis.performance;
const $pageFocusWindow = typeof globalThis.focus === "function" ? globalThis.focus : null;
const $titleRead = $domDocumentProto === null ? undefined : $findGetter($domDocumentProto, "title");
const $titleWrite = $domDocumentProto === null ? undefined : $findSetter($domDocumentProto, "title");
const $statusShown = $domDocumentProto === null ? undefined : $findGetter($domDocumentProto, "visibilityState");
const $statusHasFocus =
  $domDocumentProto === null || typeof $domDocumentProto.hasFocus !== "function" ? null : $domDocumentProto.hasFocus;
const $statusNavigator = globalThis.navigator;
const $statusOnLine =
  typeof globalThis.Navigator === "function" ? $findGetter(globalThis.Navigator.prototype, "onLine") : undefined;
const $notifyCtor = typeof globalThis.Notification === "function" ? globalThis.Notification : null;
const $notifyAllowed = $notifyCtor === null ? undefined : $findGetter($notifyCtor, "permission");
const $notifyRequest = $notifyCtor === null || typeof $notifyCtor.requestPermission !== "function" ? null : $notifyCtor.requestPermission;
const $notifyClose =
  $notifyCtor === null || $notifyCtor.prototype === null || typeof $notifyCtor.prototype.close !== "function"
    ? null
    : $notifyCtor.prototype.close;
// What `main` lists, and what the page's script grants.
let $pageWantsStatus = false;
let $pageWantsTitle = false;
let $pageWantsNotify = false;
let $titleGranted = false;
let $notifyGranted = false;
// F27b: the templates each grant holds, the paths whose replies
// hold text, and the newest 2,048 strings those replies held, each 1 to
// 4,096 UTF-16 units, in a ring. A copy's text may be longer, up to 65,536
// units: the newest 32 of those are kept apart, for a copy alone.
let $titleShapes = [];
let $notifyShapes = [];
let $textFrom = null;
// The post paths whose `net.post` replies hold text too, into
// the same rings.
let $textFromPosts = null;
function $TextRing(cap) {
  this.cap = cap;
  this.seen = $mMap();
  this.slots = $mMap();
  this.next = 0;
}
$TextRing.prototype = $NoProto;
function $ringKeep(r, text) {
  const at = r.next;
  const old = $mGet(r.slots, at);
  if (old !== undefined && $mGet(r.seen, old) === at) $mDrop(r.seen, old);
  $mPut(r.slots, at, text);
  $mPut(r.seen, text, at);
  r.next = (at + 1) % r.cap;
}
function $ringHas(r, text, refresh) {
  const at = $mGet(r.seen, text);
  if (at === undefined) return false;
  if (refresh && (r.next - at + r.cap) % r.cap > r.cap / 2) $ringKeep(r, text);
  return true;
}
const $textRing = new $TextRing(2048);
const $textLongRing = new $TextRing(32);
const $textJson = globalThis.JSON;
const $textParse = typeof $textJson === "object" && $textJson !== null ? $textJson.parse : null;
const $textKeys = Object.keys;
// The time of the newest click the loop took, until an ask uses it.
let $pageClickAt = -1;
// The notifications shown and not yet closed, and the times of the last
// 10 shown.
const $notifyOpen = $mMap();
const $notifyTimes = [];

// The page's clock in ms, which never goes back: `performance.now()`
// until it fails once, then `Date.now()` for good, so that two times
// never mix clocks and a window measured on it closes.
let $pageClockDate = false;
let $pageClockLast = 0;
function $pageNowMs() {
  let t = -1;
  if ($pagePerfNow !== null && !$pageClockDate) {
    try {
      t = $apply($pagePerfNow, $pagePerf, []);
    } catch (e) {
      t = -1;
    }
  }
  if (typeof t !== "number" || !(t >= 0)) {
    $pageClockDate = true;
    t = $dateNow();
  }
  if (t < $pageClockLast) t = $pageClockLast;
  $pageClockLast = t;
  return t;
}
// v2's `clip`: at most `most` UTF-16 units, the last an ellipsis.
function $pageClip(text, most) {
  if (text.length <= most) return text;
  let cut = $mCut(text, 0, most - 1);
  const last = $mCodeAt(cut, cut.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) cut = $mCut(cut, 0, cut.length - 1);
  return cut + "…";
}

// F27b, F19: where the title's, a notification's and a copy's text may come
// from; a text of 4,097 to 65,536 units is kept for a copy alone, and only on
// a page that grants a clipboard.
function $textKeep(text) {
  if (text.length > 4096) {
    if (!$copyGranted || text.length > 65536) return;
    $ringKeep($textLongRing, text);
    return;
  }
  if (text.length === 0) return;
  $ringKeep($textRing, text);
}
// Each string value of a JSON reply up to 1 MiB, once a reply, in
// order, at most 65,536 values; a reply that is not JSON holds none.
// `keep` defaults to `$textKeep`; `dom.rtc` passes its own ring keeper.
function $textSawReply(text, keep) {
  if ($textParse === null || text.length > 1048576) return;
  let v;
  try {
    v = $apply($textParse, $textJson, [text]);
  } catch (e) {
    return;
  }
  const onString = keep || $textKeep;
  const once = $mMap();
  const stack = [v];
  for (let n = 0; stack.length > 0; n++) {
    const x = stack[stack.length - 1];
    stack.length--;
    if (typeof x === "string") {
      if (!$mHas(once, x)) {
        $mPut(once, x, true);
        onString(x);
      }
    } else if (x !== null && typeof x === "object") {
      const keys = $isArray(x) ? null : $textKeys(x);
      const count = keys === null ? x.length : keys.length;
      if (n + stack.length + count > 65536) return;
      for (let i = count - 1; i >= 0; i--) stack[stack.length] = keys === null ? x[i] : x[keys[i]];
    }
  }
}
function $textDigits(text, a, b) {
  if (b <= a) return false;
  for (let i = a; i < b; i++) {
    const c = $mCodeAt(text, i);
    if (c < 48 || c > 57) return false;
  }
  return true;
}
function $textFits(text, shapes, long) {
  if (text === "") return true;
  if (long === true && $ringHas($textLongRing, text, false)) return true;
  if ($ringHas($textRing, text, true)) return true;
  for (let i = 0; i < shapes.length; i++) {
    const t = shapes[i];
    const hole = $apply($mIndexOf, t, ["#"]);
    if (hole < 0) {
      if (text === t) return true;
      continue;
    }
    const pre = $mCut(t, 0, hole);
    const post = $mCut(t, hole + 1);
    const end = text.length - post.length;
    if (end - hole >= 1 && end - hole <= 9 && $mCut(text, 0, hole) === pre && $mCut(text, end) === post && $textDigits(text, hole, end)) {
      return true;
    }
  }
  return false;
}
// The templates a grant holds: "" or between `|`, each 1 to 256 UTF-16
// units with at most one `#`, at most 16; else what is wrong.
function $textShapes(attr, v, into) {
  if (v === "") return "";
  let start = 0;
  for (let i = 0; i <= v.length; i++) {
    if (i < v.length && $mCodeAt(v, i) !== 124) continue;
    const t = $mCut(v, start, i);
    start = i + 1;
    const hole = $apply($mIndexOf, t, ["#"]);
    if (t.length === 0 || t.length > 256 || into.length >= 16 || (hole >= 0 && $apply($mIndexOf, t, ["#", hole + 1]) >= 0)) {
      return attr + " holds \"" + t + "\", which is not 1 to 256 UTF-16 units with at most one #, one of at most 16 between |";
    }
    into[into.length] = t;
  }
  return "";
}
function $textRefused(what, grant) {
  return $ioErrorMake(
    what + ": the text is not from the page's own server: give it text a data-lsc-text-from reply held whole, or a " + grant + " template",
    "sandbox"
  );
}

// A queue of changes the app's subscription takes in turn, at most `cap`
// (default 16, as Back and Forward's), the oldest going first. When `dropTag`
// is non-empty, each discarded item is counted and reported as `dropTag + n`
// before the next queued item.
function $PageFeed(what, cap, dropTag) {
  this.what = what;
  this.cap = cap || 16;
  this.dropTag = dropTag || "";
  this.queue = $mMap();
  this.head = 0;
  this.tail = 0;
  this.dropped = 0;
  this.waiter = null;
}
$PageFeed.prototype = $NoProto;
const $statusFeed = new $PageFeed("dom.status.next");
const $notifyFeed = new $PageFeed("dom.notify.next");
function $feedPut(f, v) {
  if ($domState === 3) return;
  if (f.waiter !== null) {
    const w = f.waiter;
    f.waiter = null;
    $pageResume(w, v);
    return;
  }
  $mPut(f.queue, f.tail, v);
  f.tail++;
  if (f.tail - f.head > f.cap) {
    $mDrop(f.queue, f.head);
    f.head++;
    if (f.dropTag !== "") f.dropped++;
  }
}
function $feedClear(f) {
  while (f.head < f.tail) {
    $mDrop(f.queue, f.head);
    f.head++;
  }
  f.dropped = 0;
}
function $feedNext(f) {
  const t = $current;
  if (f.dropped > 0 && f.dropTag !== "") {
    const n = f.dropped;
    f.dropped = 0;
    t.input = f.dropTag + n;
    return $RESUME;
  }
  if (f.head !== f.tail) {
    t.input = $mGet(f.queue, f.head);
    $mDrop(f.queue, f.head);
    f.head++;
    return $RESUME;
  }
  if (f.waiter !== null) {
    // A second task's wait fails the page, as `dom.links.next`'s does.
    $domFail("lsc: " + f.what + " waits in one task at a time: start one subscription to it");
    return $pagePark(new $PageWait(t, null));
  }
  const w = new $PageWait(t, () => {
    if (f.waiter === w) f.waiter = null;
  });
  f.waiter = w;
  return $pagePark(w);
}

// 1. The title.
function $titleGet() {
  if (typeof $titleRead !== "function") return "";
  const v = $apply($titleRead, $domDocument, []);
  return typeof v === "string" ? v : "";
}
function $titleSet(text) {
  const what = "dom.title.set";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if (!$titleGranted) {
    return $ioErrorMake(what + ": the page grants no title: give this module's script data-lsc-title", "sandbox");
  }
  if (!$textFits(text, $titleShapes)) return $textRefused(what, "data-lsc-title");
  if (typeof $titleWrite !== "function") return $ioErrorMake(what + ": this browser has no document title", "unsupported");
  try {
    $apply($titleWrite, $domDocument, [$pageClip(text, 1024)]);
  } catch (e) {
    return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
  }
  return null;
}

// 2. The status.
function $statusVisible() {
  if (typeof $statusShown !== "function") return true;
  return $apply($statusShown, $domDocument, []) !== "hidden";
}
function $statusOnline() {
  if (typeof $statusOnLine !== "function" || $statusNavigator === undefined) return true;
  return $apply($statusOnLine, $statusNavigator, []) !== false;
}
// Whether the document has the focus; a browser without `hasFocus` says
// it has.
function $statusFocused() {
  if ($statusHasFocus === null) return true;
  return $apply($statusHasFocus, $domDocument, []) === true;
}
function $statusChanged(e) {
  try {
    const type = $apply($mType, e, []);
    if (type === "focus" || type === "blur") {
      // The window's own focus and blur, not an element's: a browser's
      // element focus does not bubble, but a script can dispatch one that
      // does, and the window's listener then sees it with the element as
      // its target.
      if ($apply($mTarget, e, []) !== $mGlobal) return;
      $feedPut($statusFeed, type === "focus" ? "focused" : "unfocused");
      return;
    }
    $feedPut($statusFeed, type === "visibilitychange" ? ($statusVisible() ? "visible" : "hidden") : type);
  } catch (err) {
    $domConsoleLine("lsc: the page dropped a change of its status: " + $errorText(err));
  }
}
function $statusNext() {
  return $feedNext($statusFeed);
}

// 3. Notifications.
function $notifyPermission() {
  if (!$notifyGranted) return "denied";
  if ($notifyCtor === null || typeof $notifyAllowed !== "function") return "unsupported";
  try {
    const p = $apply($notifyAllowed, $notifyCtor, []);
    return p === "granted" || p === "denied" ? p : "default";
  } catch (e) {
    return "unsupported";
  }
}
function $notifyAsk() {
  const t = $current;
  const what = "dom.notify.ask";
  const clickAt = $pageClickAt;
  $pageClickAt = -1;
  if ($domState === 3) {
    t.input = $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
    return $RESUME;
  }
  if (!$notifyGranted) {
    t.input = $ioErrorMake(what + ": the page grants no notifications: give this module's script data-lsc-notify", "sandbox");
    return $RESUME;
  }
  const since = $pageNowMs() - clickAt;
  if (clickAt < 0 || !(since >= 0 && since <= 5000)) {
    t.input = $ioErrorMake(
      what + ": the browser asks only for a click: ask within 5 s of a click the loop took, once a click",
      "sandbox"
    );
    return $RESUME;
  }
  if ($notifyCtor === null || $notifyRequest === null) {
    t.input = "unsupported";
    return $RESUME;
  }
  let p;
  try {
    p = $apply($notifyRequest, $notifyCtor, []);
  } catch (e) {
    t.input = $ioErrorMake(what + ": the browser refused: " + $errorText(e), "other");
    return $RESUME;
  }
  const w = new $PageWait(t, null);
  $notifyAsked(w, p);
  return $pagePark(w);
}
// The browser's answer, in its own microtasks with no task current.
async function $notifyAsked(w, p) {
  // The prompt's own answer when it is granted or denied; else, for default,
  // a rejection or anything else, the permission after it. A browser may
  // settle the promise before it updates `Notification.permission`.
  let answer = null;
  try {
    answer = await p;
  } catch (e) {
    // The permission says what came of it.
  }
  try {
    const named = answer === "granted" || answer === "denied" ? answer : $notifyPermission();
    if (w.task !== null) $pageResume(w, named);
  } catch (e) {
    $stop(e, null, "lsc");
    $flush();
    $sliceIdle();
  }
}
function $notifyShow(title, body, tag) {
  const what = "dom.notify.show";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if (!$notifyGranted) {
    return $ioErrorMake(what + ": the page grants no notifications: give this module's script data-lsc-notify", "sandbox");
  }
  if (!$textFits(title, $notifyShapes) || !$textFits(body, $notifyShapes)) return $textRefused(what, "data-lsc-notify");
  if ($notifyCtor === null) return $ioErrorMake(what + ": this browser has no desktop notifications", "unsupported");
  if (tag !== "" && !$storageNameOk(tag, 128, true)) {
    return $ioErrorMake(what + ": the tag \"" + tag + "\" is not \"\" or 1 to 128 of A-Z a-z 0-9 _ . : -", "invalid");
  }
  if ($notifyPermission() !== "granted") return $ioErrorMake(what + ": the user has not allowed notifications", "permission");
  const now = $pageNowMs();
  let kept = 0;
  for (let i = 0; i < $notifyTimes.length; i++) if (now - $notifyTimes[i] < 60000) $notifyTimes[kept++] = $notifyTimes[i];
  $notifyTimes.length = kept;
  if ($notifyTimes.length >= 10) return $ioErrorMake(what + ": the page showed 10 notifications in the last 60 s", "tooLarge");
  let notice;
  try {
    const options = { __proto__: null, body: $pageClip(body, 4096) };
    if (tag !== "") options.tag = tag;
    notice = new $notifyCtor($pageClip(title, 1024), options);
  } catch (e) {
    return $ioErrorMake(what + ": the browser refused: " + $errorText(e), "unsupported");
  }
  $listPush($notifyTimes, now);
  $mPut($notifyOpen, notice, true);
  try {
    $apply($mListen, notice, ["click", () => $notifyClicked(notice, tag)]);
    $apply($mListen, notice, ["close", () => $mDrop($notifyOpen, notice)]);
  } catch (e) {
    // A notice the page cannot hear: its click focuses the browser only.
  }
  return null;
}
function $notifyClicked(notice, tag) {
  $mDrop($notifyOpen, notice);
  try {
    if ($notifyClose !== null) $apply($notifyClose, notice, []);
    if ($pageFocusWindow !== null) $apply($pageFocusWindow, $mGlobal, []);
  } catch (e) {
    // The click reaches the app either way.
  }
  $feedPut($notifyFeed, tag);
}
function $notifyNext() {
  return $feedNext($notifyFeed);
}
// A failed root closes what it showed.
function $notifyCloseAll() {
  const all = [];
  $apply($mapForEachFn, $notifyOpen, [(v, n) => $listPush(all, n)]);
  for (let i = 0; i < all.length; i++) {
    $mDrop($notifyOpen, all[i]);
    try {
      if ($notifyClose !== null) $apply($notifyClose, all[i], []);
    } catch (e) {
      // It goes with the page either way.
    }
  }
}

// ---------------------------------------------------------------------
// A Copy button's clipboard write. lsc/ui's `ui.onCopy(text, msg)` is an event
// attribute named "lsc-copy", on a button only, whose `listen` patch
// holds the text (at most 65,536 UTF-16 units).
//
// 1. On the user's click on such a button, the membrane's click listener
//    calls `navigator.clipboard.writeText(text)` before it returns, so
//    the write is inside the click's dispatch: WebKit carries a user
//    gesture through timers and promise jobs, not through the message
//    port the page's slices run on, so a write from `update` would fail
//    there.
// 2. When the write settles, the button gets a record "lsc-copy" whose
//    value says what came of it, and the app's update gets the
//    `ui.onCopy` message with it: "copied"; "refused", the browser
//    rejected it; "unsupported", it has no async clipboard; or
//    "sandbox", nothing was written, as the page's script grants no
//    `data-lsc-clipboard`, or the text is not from the page's own server
//    (F27b's rule: `""`, a string a `data-lsc-text-from` reply, or a
//    `data-lsc-text-from-posts` post's, held whole, or one of the
//    grant's templates, between `|`, where `#`
//    stands for 1 to 9 digits). A sandbox writes one console line that
//    says why, never the text. The button's `ui.onClick` gives its own
//    record first, as before.
// ---------------------------------------------------------------------
const $copyBoard = $statusNavigator === undefined || $statusNavigator === null ? null : $statusNavigator.clipboard;
const $copyWrite =
  $copyBoard !== null && typeof $copyBoard === "object" && typeof $copyBoard.writeText === "function" ? $copyBoard.writeText : null;
let $copyGranted = false;
let $copyShapes = [];

// The problem with a `listen` or `unlisten` of "lsc-copy" on `tag`.
function $copyProblem(tag, value) {
  if (tag !== "button") return "lsc-copy is only for a button";
  return value.length > 65536 ? "lsc-copy holds more than 65,536 UTF-16 units" : "";
}
// A key's copy, `ui.onKeyCopy(chord, text, msg)`: the "lsc-keycopy" listen
// patch holds the chord, a line break and the text. A keydown that matches
// writes the text inside it (`$mOnKey`), unless a field or an editable
// element has focus or the page has text selected: the browser's own copy
// stands there.
function $keyCopyAt(v) {
  let i = 0;
  while (i < v.length && $mCodeAt(v, i) !== 10) i++;
  return i;
}
function $keyCopyProblem(v) {
  const at = $keyCopyAt(v);
  const k = at < v.length ? $mKeySpec($mCut(v, 0, at)) : null;
  if (k === null || k.take || k.page || !(k.ctrl || k.meta)) return "lsc-keycopy is a Ctrl, Meta or Mod chord, a newline, the text";
  return v.length - at - 1 > 65536 ? "lsc-keycopy text is over 65,536 UTF-16 units" : "";
}
const $keySel = $domDocumentProto === null ? undefined : $domDocumentProto.getSelection;
const $keySelEmpty = typeof globalThis.Selection === "function" ? $findGetter(globalThis.Selection.prototype, "isCollapsed") : undefined;
function $keyCopy(e, target, mods, key, code) {
  if ($domState !== 1) return;
  let v = "";
  let at = 0;
  const info = $mUp(target, (i) => {
    if (!$mListens(i, "lsc-keycopy")) return false;
    v = $mGet(i.events, "lsc-keycopy");
    at = $keyCopyAt(v);
    return $mKeyMatches($mKeySpec($mCut(v, 0, at)), mods, key, code);
  }, true);
  if (info === null) return;
  if ($apply($mClosest, target, ["input, textarea, select, [contenteditable]:not([contenteditable=false])"]) !== null) return;
  if (typeof $keySel === "function" && typeof $keySelEmpty === "function") {
    const sel = $apply($keySel, $domDocument, []);
    if (sel !== null && sel !== undefined && !$apply($keySelEmpty, sel, [])) return;
  }
  $apply($mPrevent, e, []);
  $copyDo(info, "lsc-keycopy", $mCut(v, at + 1));
}
// The click's hook: the button at or above `target` that copies, if any,
// writes its text now.
function $copyClick(target) {
  const info = $mUp(target, (i) => $mListens(i, "lsc-copy"), true);
  if (info !== null && $domState === 1) $copyDo(info, "lsc-copy", $mGet(info.events, "lsc-copy"));
}
// `text` goes to the clipboard for `info`'s `name` ("lsc-copy", or a
// key's "lsc-keycopy"), and its outcome comes back as that record.
function $copyDo(info, name, text) {
  let why = "";
  if (!$copyGranted) why = "the page grants no clipboard: give this module's script data-lsc-clipboard";
  else if (!$textFits(text, $copyShapes, true)) {
    why = "the text is not from the page's own server: give it text a data-lsc-text-from reply held whole, or a data-lsc-clipboard template";
  }
  if (why !== "") {
    $domConsoleLine("lsc: " + (name === "lsc-copy" ? "ui.onCopy" : "ui.onKeyCopy") + " wrote nothing: " + why);
    $mEnqueue(name, info, "sandbox", false, "", null, 0, "");
    return;
  }
  if ($copyWrite === null) {
    $mEnqueue(name, info, "unsupported", false, "", null, 0, "");
    return;
  }
  let p;
  try {
    p = $apply($copyWrite, $copyBoard, [text]);
  } catch (e) {
    $mEnqueue(name, info, "refused", false, "", null, 0, "");
    return;
  }
  $copySettled(info, name, p);
}
// The write's outcome, in its own microtasks; a button removed since
// gets none, as no record of a removed node is delivered.
async function $copySettled(info, name, p) {
  let outcome = "copied";
  try {
    await p;
  } catch (e) {
    outcome = "refused";
  }
  if (!info.dead) $mEnqueue(name, info, outcome, false, "", null, 0, "");
}

// ---------------------------------------------------------------------
// Reach outside the page's own space, each named in the page's grant.
//
// 1. `dom.html.set(name, value)` and `dom.html.remove(name)` set or
//    remove an attribute of `<html>`, which the page's CSS reads (a
//    theme, a text size). The script's `data-lsc-html` names each
//    attribute and its values, as `data-theme=light,dark`: a name is
//    `data-` and 1 to 58 of `a-z 0-9 -`, never `data-lsc-`; a value 1 to
//    32 of `A-Z a-z 0-9 _ . -`; at most 8 names, and 16 values a name.
//    Only a listed value is set, so no text of the app's reaches `<html>`.
// 2. `storage.local` and `storage.session`: `get`, `set` and `remove` on
//    keys of `localStorage` and `sessionStorage` outside `lsc:<prefix>:`,
//    which other code of the origin reads too. The script's
//    `data-lsc-storage-keys` names each key, as `local:rg.theme` or
//    `session:lsc-outbox`, or a prefix, as `local:rg.you.*`: at most 32;
//    a key 1 to 128 of `A-Z a-z 0-9 _ . : -`; a prefix 2 or more of them
//    that ends in `.`, `:`, `-` or `_`, and covers only longer keys; and
//    none under `lsc:`, the pages' own storage. A value is at most
//    1,048,576 UTF-16 units, and a prefix holds at most 256 keys and
//    1,048,576 units. A `storage.under` narrowing reaches none of them.
// ---------------------------------------------------------------------
// What `main` lists: true when it names `dom.html` (or `storage.local` or
// `storage.session`), null when it holds `dom` (or `storage`) whole,
// false otherwise.
let $pageWantsHtml = false;
let $pageWantsRtc = false;
let $rtcGranted = false;
let $rtcFromPosts = null;
let $rtcOnReply = null;
let $pageWantsShared = false;
let $sharedNamed = "";
// What the page's script grants: each attribute's values; each area's
// exact keys and prefixes. Null when it grants none.
let $htmlGrants = null;
let $sharedGrants = null;
let $sharedLocal = null;
let $sharedSession = null;
// The values of `storage.local` and of `storage.session` in a `main` that
// names them, each reaching its own area only, and no key under
// `lsc:<prefix>:`.
let $sharedRootLocal = null;
let $sharedRootSession = null;

// The index of the first UTF-16 unit `code` in `s`, or -1.
function $pageFind(s, code) {
  for (let i = 0; i < s.length; i++) if ($mCodeAt(s, i) === code) return i;
  return -1;
}
function $htmlNameOk(name) {
  return (
    name.length >= 6 &&
    name.length <= 63 &&
    $mStarts(name, "data-") &&
    !$mStarts(name, "data-lsc-") &&
    $mAll(name, (c) => $mIsLowerC(c) || $mIsDigit(c) || c === 45)
  );
}
// `data-lsc-html`'s words, into `$htmlGrants`: "" when all is well, else
// what is wrong.
function $htmlRead(text) {
  const grants = $mMap();
  let bad = "";
  let count = 0;
  $mEachWord(text, (w) => {
    if (w === "") return true;
    const eq = $pageFind(w, 61);
    const name = eq < 0 ? w : $mCut(w, 0, eq);
    if (!$htmlNameOk(name)) {
      bad = "data-lsc-html holds \"" + w + "\", whose name is not data- and 1 to 58 of a-z 0-9 -, or is data-lsc-";
      return false;
    }
    if (eq < 0) {
      bad = "data-lsc-html holds \"" + w + "\", which lists no value: write " + name + "=<value>,<value>";
      return false;
    }
    if ($mHas(grants, name)) {
      bad = "data-lsc-html names " + name + " twice";
      return false;
    }
    if (++count > 8) {
      bad = "data-lsc-html names more than 8 attributes";
      return false;
    }
    const values = $mMap();
    let n = 0;
    const ok = $mEachComma($mCut(w, eq + 1, w.length), (v) => {
      if (!$storageNameOk(v, 32, false) || ++n > 16) return false;
      $mPut(values, v, true);
      return true;
    });
    if (!ok) {
      bad = "data-lsc-html holds \"" + w + "\", whose values are not 1 to 16 of 1 to 32 of A-Z a-z 0-9 _ . -, between commas";
      return false;
    }
    $mPut(grants, name, values);
    return true;
  });
  if (bad === "" && count === 0) bad = "data-lsc-html names no attribute: write data-lsc-html=\"<name>=<value>,<value>\"";
  if (bad === "") $htmlGrants = grants;
  return bad;
}
// Calls `f` on each part of `s` between commas, "" included, until it
// gives false; gives whether every call gave true.
function $mEachComma(s, f) {
  let from = 0;
  for (let i = 0; i <= s.length; i++) {
    if (i === s.length || $mCodeAt(s, i) === 44) {
      if (!f($mCut(s, from, i))) return false;
      from = i + 1;
    }
  }
  return true;
}
// `dom.html.set(name, value)`, or `dom.html.remove(name)` with `value`
// null.
function $htmlOp(name, value) {
  const what = value === null ? "dom.html.remove" : "dom.html.set";
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  if ($htmlGrants === null) {
    return $ioErrorMake(
      what + ": the page grants no attribute of <html>: give this module's script data-lsc-html=\"<name>=<value>,<value>\"",
      "sandbox"
    );
  }
  if (!$mHas($htmlGrants, name)) {
    return $ioErrorMake(what + ": the page's data-lsc-html does not name the attribute \"" + $pageClip(name, 64) + "\"", "sandbox");
  }
  if (value !== null && !$mHas($mGet($htmlGrants, name), value)) {
    return $ioErrorMake(what + " " + name + ": the value is not one that the page's data-lsc-html lists for it", "sandbox");
  }
  if (typeof $mDocEl !== "function" || $mRemoveAttr === null) {
    return $ioErrorMake(what + " " + name + ": this page has no <html> to set", "unsupported");
  }
  try {
    const html = $apply($mDocEl, $domDocument, []);
    if (value === null) $apply($mRemoveAttr, html, [name]);
    else $apply($domSetAttribute, html, [name, value]);
    return null;
  } catch (e) {
    return $ioErrorMake(what + " " + name + ": the browser refused: " + $errorText(e), "other");
  }
}
function $htmlSet(name, value) {
  return $htmlOp(name, value);
}
function $htmlRemove(name) {
  return $htmlOp(name, null);
}

// `data-lsc-storage-keys`'s words, into `$sharedGrants`: "" when all is
// well, else what is wrong.
function $sharedRead(text) {
  const grants = {
    __proto__: null,
    local: { __proto__: null, exact: $mMap(), prefixes: $mList() },
    session: { __proto__: null, exact: $mMap(), prefixes: $mList() },
  };
  let bad = "";
  let count = 0;
  $mEachWord(text, (w) => {
    if (w === "") return true;
    const colon = $pageFind(w, 58);
    const area = colon < 0 ? "" : $mCut(w, 0, colon);
    const into = area === "local" ? grants.local : area === "session" ? grants.session : null;
    let key = colon < 0 ? "" : $mCut(w, colon + 1, w.length);
    const prefix = key.length > 0 && $mCodeAt(key, key.length - 1) === 42;
    if (prefix) key = $mCut(key, 0, key.length - 1);
    const end = key.length > 0 ? $mCodeAt(key, key.length - 1) : 0;
    const say = "data-lsc-storage-keys holds \"" + w + "\", ";
    if (into === null) {
      bad = say + "which is not local:<key> or session:<key>";
    } else if (!$storageNameOk(key, 128, true)) {
      bad = say + "whose key is not 1 to 128 of A-Z a-z 0-9 _ . : -";
    } else if (prefix && (key.length < 2 || !(end === 46 || end === 58 || end === 45 || end === 95))) {
      bad = say + "whose prefix is not 2 or more of them ending in . : - or _ before its *";
    } else if ($mStarts(key, "lsc:")) {
      bad = say + "a key under lsc:, which is the pages' own storage: reach it with storage and data-lsc-storage";
    } else if (prefix && $mStarts(key, "lsc-")) {
      bad = say + "a prefix under lsc-, which browser host v2 keeps its own keys under: name each key";
    } else if (++count > 32) {
      bad = "data-lsc-storage-keys names more than 32 keys";
    }
    if (bad !== "") return false;
    if (prefix) $mAdd(into.prefixes, key);
    else $mPut(into.exact, key, true);
    return true;
  });
  if (bad === "" && count === 0) {
    bad = "data-lsc-storage-keys names no key: write data-lsc-storage-keys=\"local:<key> session:<key>\"";
  }
  if (bad === "") bad = $sharedOverlap(grants.local, "local:") || $sharedOverlap(grants.session, "session:");
  if (bad === "") $sharedGrants = grants;
  return bad;
}
// "" when no granted key of `area` lies under another of its prefixes,
// so each key counts under one prefix at most, else what is wrong.
function $sharedOverlap(area, name) {
  let bad = "";
  for (let i = 0; i < area.prefixes.n && bad === ""; i++) {
    const p = $mGet(area.prefixes.m, i);
    for (let j = 0; j < area.prefixes.n && bad === ""; j++) {
      const q = $mGet(area.prefixes.m, j);
      if (i !== j && q.length >= p.length && $mStarts(q, p)) bad = name + q + "* lies under " + name + p + "*";
    }
    $apply($mapForEachFn, area.exact, [
      (v, k) => {
        if (bad === "" && k.length > p.length && $mStarts(k, p)) bad = name + k + " lies under " + name + p + "*";
      },
    ]);
  }
  return bad === "" ? "" : "data-lsc-storage-keys names " + bad + ": name each key once";
}
// The prefix of `grants` that covers `key`, "" for a key it names
// exactly, or null for none.
function $sharedCover(grants, key) {
  if ($mHas(grants.exact, key)) return "";
  for (let i = 0; i < grants.prefixes.n; i++) {
    const p = $mGet(grants.prefixes.m, i);
    if (key.length > p.length && $mStarts(key, p)) return p;
  }
  return null;
}
// One of the page's storage areas, or null where it has none.
function $sharedArea(session) {
  let area = null;
  try {
    area = session ? globalThis.sessionStorage : globalThis.localStorage;
  } catch (e) {
    area = null;
  }
  if (area === null || area === undefined || $storageGet === null || typeof $storageLength !== "function") return null;
  return area;
}
function $pageShared(session) {
  if (session) {
    if ($sharedRootSession === null) $sharedRootSession = $storageMake(null);
    return $sharedRootSession;
  }
  if ($sharedRootLocal === null) $sharedRootLocal = $storageMake(null);
  return $sharedRootLocal;
}
function $sharedOp(cap, session, kind, key, value) {
  $current.input = $sharedDo(cap, session, kind, key, value);
  return $RESUME;
}
function $sharedDo(cap, session, kind, key, value) {
  const part = session ? "storage.session" : "storage.local";
  const what = part + (kind === 0 ? ".get" : kind === 1 ? ".set" : ".remove");
  if ($domState === 3) return $ioErrorMake(what + ": " + $domStoppedWhy(), "sandbox");
  const own = session ? $sharedRootSession : $sharedRootLocal;
  if (cap === null || (cap !== own && $apply($weakMapGetFn, $storageNames, [cap]) !== "")) {
    return $ioErrorMake(what + ": this storage reaches no key of this area outside the page's own", "sandbox");
  }
  if ($sharedGrants === null) {
    return $ioErrorMake(
      what + ": the page grants no key outside its own: give this module's script data-lsc-storage-keys=\"" +
        (session ? "session" : "local") +
        ":<key>\"",
      "sandbox"
    );
  }
  if (!$storageNameOk(key, 128, true)) {
    return $ioErrorMake(what + ": the key \"" + $pageClip(key, 128) + "\" is not 1 to 128 of A-Z a-z 0-9 _ . : -", "invalid");
  }
  const cover = $sharedCover(session ? $sharedGrants.session : $sharedGrants.local, key);
  if (cover === null) {
    return $ioErrorMake(what + " " + key + ": the page's data-lsc-storage-keys does not name it", "sandbox");
  }
  const area = session ? $sharedSession : $sharedLocal;
  if (area === null) {
    return $ioErrorMake(what + " " + key + ": this page has no " + (session ? "sessionStorage" : "localStorage"), "unsupported");
  }
  try {
    if (kind === 0) {
      const v = $apply($storageGet, area, [key]);
      return typeof v === "string" ? v : null;
    }
    if (kind === 2) {
      $apply($storageRemove, area, [key]);
      return null;
    }
    if (value.length > 1048576) {
      return $ioErrorMake(what + " " + key + ": the value is over 1,048,576 UTF-16 units", "tooLarge");
    }
    if (cover !== "") {
      const n = $apply($storageLength, area, []);
      let keys = 0;
      let units = key.length + value.length;
      for (let i = 0; i < n; i++) {
        const k = $apply($storageKey, area, [i]);
        if (typeof k !== "string" || k === key || k.length <= cover.length || !$mStarts(k, cover)) continue;
        keys++;
        const v = $apply($storageGet, area, [k]);
        units += k.length + (typeof v === "string" ? v.length : 0);
      }
      if (keys >= 256) return $ioErrorMake(what + " " + key + ": " + cover + "* holds 256 keys already", "tooLarge");
      if (units > 1048576) {
        return $ioErrorMake(what + " " + key + ": " + cover + "* would pass 1,048,576 UTF-16 units", "tooLarge");
      }
    }
    $apply($storageSet, area, [key, value]);
    return null;
  } catch (e) {
    return $ioErrorMake(what + " " + key + ": the browser refused: " + $errorText(e), "other");
  }
}
// A grant whose value is "" or templates (F27b): `data-lsc-title`,
// `data-lsc-notify` or `data-lsc-clipboard` (F19). `named` says that
// `main` lists the part by name, so the page must grant it; with `dom`
// whole, a page without it refuses each call.
function $pageFlag(script, attr, named, part, shapes) {
  const v = $apply($domGetAttribute, script, [attr]);
  if (v === null) {
    return named ? "`main` lists `" + part + "`, and the page grants it none: give this module's script " + attr : "";
  }
  const bad = $textShapes(attr, v, shapes);
  return bad === "" ? null : bad;
}

// The grants `main`'s list needs beyond the root, read with it: each
// part's reader that the entry named (`$pageOpeners`), in turn,
// until one refuses. Each reader still checks that `main` holds its part.
function $pageOpen(script) {
  for (let i = 0; i < $pageOpeners.length; i++) {
    const bad = $pageOpeners[i](script);
    if (bad !== "") return bad;
  }
  return "";
}
// `storage`'s prefix of `localStorage`.
function $openStorage(script) {
  if (!$pageWantsStorage) return "";
  const prefix = $apply($domGetAttribute, script, ["data-lsc-storage"]);
  if (prefix === null) {
    return "`main` lists `storage`, and the page grants it none: give this module's script data-lsc-storage=\"<prefix>\", which names its keys";
  }
  if (!$storageNameOk(prefix, 64, false)) {
    return "data-lsc-storage holds \"" + prefix + "\", which is not 1 to 64 of A-Z a-z 0-9 _ . -";
  }
  if (!$idbUsable()) $domConsoleLine("lsc: this page has no IndexedDB, so each storage call gives an IoError");
  $storagePrefix = "lsc:" + prefix + ":";
  // Open the database now, so this page holds the connection whose
  // `close` stops it on a form sign-out (item 7) before its first call.
  if ($idbUsable()) $pageSettle($idbOpen());
  return "";
}
// `net`'s paths and headers. A failed root ends its requests and
// bodies, and a task its bodies (F11), only on a page that holds `net`.
function $openNet(script) {
  if (!$pageWantsNet) return "";
  $pageOnFail = $pageAbortAll;
  $endOwned = $pageEndOwned;
  const granted = (name) => $apply($domGetAttribute, script, [name]) !== null;
  if (!granted("data-lsc-reads") && !granted("data-lsc-posts") && !granted("data-lsc-patches") && !granted("data-lsc-deletes")) {
    return "`main` lists `net`, and the page grants it no path: give this module's script data-lsc-reads=\"<paths>\", data-lsc-posts, data-lsc-patches or data-lsc-deletes, the same-origin paths it may send each method to";
  }
  if (!$domWanted) {
    const bad = $mReadPaths(script, "data-lsc-reads", $mReads);
    if (bad !== "") return bad;
  }
  $pagePosts = $mList();
  $pagePatches = $mList();
  $pageDeletes = $mList();
  const bad =
    $mReadPaths(script, "data-lsc-posts", $pagePosts) ||
    $mReadPaths(script, "data-lsc-patches", $pagePatches) ||
    $mReadPaths(script, "data-lsc-deletes", $pageDeletes);
  if (bad !== "") return bad;
  $pageSendHeaders = $mList();
  $pageReplyHeaders = $mList();
  return $pageReadHeaders(script, "data-lsc-headers", $pageSendHeaders, $pageRefusedRequest) ||
    $pageReadHeaders(script, "data-lsc-reply-headers", $pageReplyHeaders, $pageRefusedReply);
}
// `dom.links`: Back and Forward, and F23's full loads' grants, each
// optional.
function $openLinks(script) {
  if (!$pageWantsLinks) return "";
  // Item 5: beside other islands, history is the one's whose script has
  // data-lsc-history.
  if ($islandsSeveral && $apply($domGetAttribute, script, ["data-lsc-history"]) === null) $linksElsewhere = true;
  else $islandListen($mGlobal, "popstate", $linksPopped);
  return $loadRead(script);
}
// F27: the title's and notifications' grants. `$pageWantsTitle` is
// true when `main` names `dom.title`, null when it holds `dom` whole,
// false otherwise; the same for `dom.notify`.
function $openTexts(script) {
  if ($pageWantsTitle !== false) {
    const title = $pageFlag(script, "data-lsc-title", $pageWantsTitle === true, "dom.title", $titleShapes);
    if (title !== null && title !== "") return title;
    $titleGranted = title === null;
  }
  if ($pageWantsNotify !== false) {
    const notify = $pageFlag(script, "data-lsc-notify", $pageWantsNotify === true, "dom.notify", $notifyShapes);
    if (notify !== null && notify !== "") return notify;
    $notifyGranted = notify === null;
  }
  // F19: a Copy button's grant, empty or templates, as the title's;
  // without it each `ui.onCopy` writes nothing.
  if ($domWanted) {
    const copy = $pageFlag(script, "data-lsc-clipboard", false, "", $copyShapes);
    if (copy !== null && copy !== "") return copy;
    $copyGranted = copy === null;
  }
  // F27b: the read paths whose replies hold the text they may show,
  // and (F19) copy.
  // And the post paths whose replies do, each one
  // data-lsc-posts names. Checked whenever `main` holds `dom` or a part of
  // it, granted anything or not, so a malformed value there is never
  // silently ignored. Kept only when the title,
  // notifications or copy, which read them, are granted: otherwise no reply
  // need be read for its strings.
  {
    const reads = $titleGranted || $notifyGranted || $copyGranted;
    const from = $mList();
    const bad = $mReadPaths(script, "data-lsc-text-from", from);
    if (bad !== "") return bad;
    if (from.n > 0 && reads) $textFrom = from;
    const posts = $mList();
    const unposted = $pagePostPaths(script, "data-lsc-text-from-posts", posts);
    if (unposted !== "") return unposted;
    if (posts.n > 0 && reads) $textFromPosts = posts;
  }
  return "";
}
// F27: the status's changes.
function $openStatus(script) {
  if (!$pageWantsStatus) return "";
  $islandListen($domDocument, "visibilitychange", $statusChanged);
  $islandListen($mGlobal, "online", $statusChanged);
  $islandListen($mGlobal, "offline", $statusChanged);
  $islandListen($mGlobal, "focus", $statusChanged);
  $islandListen($mGlobal, "blur", $statusChanged);
  return "";
}
// F25: the attributes of `<html>`, needed when `main` names
// `dom.html`, and read when it holds `dom` whole.
function $openHtml(script) {
  if ($pageWantsHtml === false) return "";
  const html = $apply($domGetAttribute, script, ["data-lsc-html"]);
  if (html === null && $pageWantsHtml === true) {
    return "`main` lists `dom.html`, and the page grants it none: give this module's script data-lsc-html=\"<name>=<value>,<value>\", as data-theme=light,dark";
  }
  return html === null ? "" : $htmlRead(html);
}
// `dom.rtc`: WebRTC, microphone and remote audio playback, needed when `main`
// names `dom.rtc`, and read when it holds `dom` whole. `data-lsc-rtc` names
// one or more same-origin `data-lsc-posts` paths whose `net.post` replies may
// supply answer SDPs to `dom.rtc.setAnswer`, pinning WebRTC egress to peers
// the server chose.
function $openRtc(script) {
  if ($pageWantsRtc === false) return "";
  const rtc = $apply($domGetAttribute, script, ["data-lsc-rtc"]);
  if (rtc === null) {
    if ($pageWantsRtc === true) {
      return "`main` lists `dom.rtc`, and the page grants it none: give this module's script data-lsc-rtc=\"<post paths>\" (each listed in data-lsc-posts)";
    }
    return "";
  }
  const paths = $mList();
  const bad = $pagePostPaths(script, "data-lsc-rtc", paths);
  if (bad !== "") return bad;
  if (paths.n === 0) {
    return "data-lsc-rtc names no path: give one or more same-origin paths listed in data-lsc-posts whose replies supply answer SDPs";
  }
  $rtcGranted = true;
  $rtcFromPosts = paths;
  return "";
}
// F25: the storage keys outside the page's own, needed when `main`
// names `storage.local` or `storage.session`, and read when it holds
// `storage` whole.
function $openShared(script) {
  if ($pageWantsShared === false) return "";
  const keys = $apply($domGetAttribute, script, ["data-lsc-storage-keys"]);
  if (keys === null && $pageWantsShared === true) {
    return "`main` lists " + $sharedNamed + ", and the page grants it no key: give this module's script data-lsc-storage-keys=\"local:<key> session:<key>\"";
  }
  if (keys !== null) {
    const bad = $sharedRead(keys);
    if (bad !== "") return bad;
    $sharedLocal = $sharedArea(false);
    $sharedSession = $sharedArea(true);
  }
  return "";
}

// ---------------------------------------------------------------------
// The membrane (M6 U2): the only code that
// touches the page under the root, and the security boundary of a view.
// `$domPatch` applies one list of `lsc/ui`'s patches, and `$domTake` hands
// out what the user did, as data. Its rules (node ids, the whole-list
// check, the grants, images and links, styles and the root's box, events,
// controlled values, layers, the first paint) are in docs/j1-js-backend.md,
// "The membrane": its Scope, and the takeaways "j1 item n" names below.
// ---------------------------------------------------------------------

function $mProto(name) {
  const c = globalThis[name];
  return typeof c === "function" && c.prototype !== null && typeof c.prototype === "object" ? c.prototype : null;
}
function $mMethod(p, name) {
  if (p === null) return null;
  const f = p[name];
  return typeof f === "function" ? f : null;
}
function $mGetter(p, name) {
  return p === null ? undefined : $findGetter(p, name);
}
function $mSetter(p, name) {
  return p === null ? undefined : $findSetter(p, name);
}

const $mGlobal = globalThis;
const $mNodeP = $mProto("Node");
const $mCharP = $mProto("CharacterData");
const $mHtmlP = $mProto("HTMLElement");
const $mTargetP = $mProto("EventTarget");
const $mEventP = $mProto("Event");
const $mKeyP = $mProto("KeyboardEvent");
const $mMouseP = $mProto("MouseEvent");
const $mFocusEvP = $mProto("FocusEvent");
const $mClipP = $mProto("ClipboardEvent");
const $mClipData = $mGetter($mClipP, "clipboardData");
const $mDataGet = $mMethod($mProto("DataTransfer"), "getData");
const $mDataFiles = $mGetter($mProto("DataTransfer"), "files");
const $mFilesLength = $mGetter($mProto("FileList"), "length");
const $mInputP = $mProto("HTMLInputElement");
const $mAreaP = $mProto("HTMLTextAreaElement");
const $mSelectP = $mProto("HTMLSelectElement");
const $mDialogP = $mProto("HTMLDialogElement");
const $mDetailsP = $mProto("HTMLDetailsElement");
const $mImgP = $mProto("HTMLImageElement");
const $mImgDone = $mGetter($mImgP, "complete");
const $mImgWidth = $mGetter($mImgP, "naturalWidth");
const $mCssP = $mProto("CSSStyleDeclaration");
const $mResponseP = $mProto("Response");
const $mHeadersP = $mProto("Headers");
const $mUrl = typeof globalThis.URL === "function" ? globalThis.URL : null;

const $mCreateEl = $mMethod($domDocumentProto, "createElement");
const $mCreateElNS = $mMethod($domDocumentProto, "createElementNS");
const $mActive = $mGetter($domDocumentProto, "activeElement");
const $mBody = $mGetter($domDocumentProto, "body");
const $mInsert = $mMethod($mNodeP, "insertBefore");
const $mRemoveChild = $mMethod($mNodeP, "removeChild");
const $mContains = $mMethod($mNodeP, "contains");
const $mCompareDoc = $mMethod($mNodeP, "compareDocumentPosition");
const $mParent = $mGetter($mNodeP, "parentNode");
const $mFirst = $mGetter($mNodeP, "firstChild");
const $mNext = $mGetter($mNodeP, "nextSibling");
const $mConnected = $mGetter($mNodeP, "isConnected");
const $mSetData = $mSetter($mCharP, "data");
const $mData = $mGetter($mCharP, "data");
const $mNodeType = $mGetter($mNodeP, "nodeType");
const $mRemoveAttr = $mMethod($domElementProto, "removeAttribute");
const $mQuery = $mMethod($domElementProto, "querySelector");
const $mQueryAll = $mMethod($domElementProto, "querySelectorAll");
const $mMatches = $mMethod($domElementProto, "matches");
const $mClosest = $mMethod($domElementProto, "closest");
const $mDocUrl = $mGetter($domDocumentProto, "URL");
const $mBaseUri = $mGetter($mNodeP, "baseURI");
const $mStyle = $mGetter($mHtmlP, "style");
// An svg's own style is SVGElement's, not HTMLElement's.
const $mSvgStyle = $mGetter($mProto("SVGElement"), "style");
function $mStyleOf(info) {
  return $apply(info.tag === "svg" ? $mSvgStyle : $mStyle, info.node, []);
}
const $mFocus = $mMethod($mHtmlP, "focus");
const $mShowPopover = $mMethod($mHtmlP, "showPopover");
const $mHidePopover = $mMethod($mHtmlP, "hidePopover");
// The state the browser reads a `popover` value as: "manual" for one it
// does not know (`hint` before Chrome 133).
const $mPopoverState = $mGetter($mHtmlP, "popover");
const $mPopoverApi = $mShowPopover !== null && $mHidePopover !== null;
const $mSetProp = $mMethod($mCssP, "setProperty");
const $mGetProp = $mMethod($mCssP, "getPropertyValue");
const $mRemoveProp = $mMethod($mCssP, "removeProperty");
const $mComputed = typeof globalThis.getComputedStyle === "function" ? globalThis.getComputedStyle : null;
const $mShowModal = $mMethod($mDialogP, "showModal");
const $mCloseDialog = $mMethod($mDialogP, "close");
const $mDialogOpen = $mGetter($mDialogP, "open");
const $mDetailsOpen = $mGetter($mDetailsP, "open");
const $mListen = $mMethod($mTargetP, "addEventListener");
const $mUnlisten = $mMethod($mTargetP, "removeEventListener");
const $mClone = $mMethod($mNodeP, "cloneNode");
const $mPrevent = $mMethod($mEventP, "preventDefault");
const $mType = $mGetter($mEventP, "type");
const $mTarget = $mGetter($mEventP, "target");
const $mKey = $mGetter($mKeyP, "key");
const $mCode = $mGetter($mKeyP, "code");
const $mKeyCode = $mGetter($mKeyP, "keyCode");
const $mComposing = $mGetter($mKeyP, "isComposing");
const $mRepeat = $mGetter($mKeyP, "repeat");
const $mKeyShift = $mGetter($mKeyP, "shiftKey");
const $mKeyAlt = $mGetter($mKeyP, "altKey");
const $mKeyCtrl = $mGetter($mKeyP, "ctrlKey");
const $mKeyMeta = $mGetter($mKeyP, "metaKey");
const $mButton = $mGetter($mMouseP, "button");
const $mMouseShift = $mGetter($mMouseP, "shiftKey");
const $mMouseAlt = $mGetter($mMouseP, "altKey");
const $mMouseCtrl = $mGetter($mMouseP, "ctrlKey");
const $mMouseMeta = $mGetter($mMouseP, "metaKey");
const $mRelated = $mGetter($mFocusEvP, "relatedTarget");
const $mInValue = $mGetter($mInputP, "value");
const $mInSetValue = $mSetter($mInputP, "value");
const $mInDefault = $mGetter($mInputP, "defaultValue");
const $mInChecked = $mGetter($mInputP, "checked");
const $mInSetChecked = $mSetter($mInputP, "checked");
const $mInIndet = $mGetter($mInputP, "indeterminate");
const $mInSetIndet = $mSetter($mInputP, "indeterminate");
const $mInType = $mGetter($mInputP, "type");
const $mInName = $mGetter($mInputP, "name");
const $mInForm = $mGetter($mInputP, "form");
const $mInRange = $mMethod($mInputP, "setSelectionRange");
const $mInStart = $mGetter($mInputP, "selectionStart");
const $mInEnd = $mGetter($mInputP, "selectionEnd");
const $mAreaValue = $mGetter($mAreaP, "value");
const $mAreaSetValue = $mSetter($mAreaP, "value");
const $mAreaDefault = $mGetter($mAreaP, "defaultValue");
const $mAreaRange = $mMethod($mAreaP, "setSelectionRange");
const $mAreaStart = $mGetter($mAreaP, "selectionStart");
const $mAreaEnd = $mGetter($mAreaP, "selectionEnd");
const $mSelValue = $mGetter($mSelectP, "value");
const $mSelSetValue = $mSetter($mSelectP, "value");
const $mFetch = typeof globalThis.fetch === "function" ? globalThis.fetch : null;
const $mResOk = $mGetter($mResponseP, "ok");
const $mResStatus = $mGetter($mResponseP, "status");
const $mResHeaders = $mGetter($mResponseP, "headers");
const $mResBlob = $mMethod($mResponseP, "blob");
const $mHeaderGet = $mMethod($mHeadersP, "get");
const $mMakeUrl = $mUrl !== null && typeof $mUrl.createObjectURL === "function" ? $mUrl.createObjectURL : null;
const $mDropUrl = $mUrl !== null && typeof $mUrl.revokeObjectURL === "function" ? $mUrl.revokeObjectURL : null;
const $mUrlP = $mUrl === null ? null : $mUrl.prototype;
const $mUrlHref = $mGetter($mUrlP, "href");
const $mUrlOrigin = $mGetter($mUrlP, "origin");
const $mUrlPath = $mGetter($mUrlP, "pathname");
const $mUrlSearch = $mGetter($mUrlP, "search");
const $mSubmitP = $mProto("SubmitEvent");
const $mSubmitter = $mGetter($mSubmitP, "submitter");
const $mFdEvP = $mProto("FormDataEvent");
const $mFdEvData = $mGetter($mFdEvP, "formData");
const $mFdP = $mProto("FormData");
const $mFdForEach = $mMethod($mFdP, "forEach");
const $mFdDelete = $mMethod($mFdP, "delete");
const $mFdAppend = $mMethod($mFdP, "append");
const $mCharCode = String.prototype.charCodeAt;
const $mLowerFn = String.prototype.toLowerCase;
const $mFromCharCode = String.fromCharCode;
const $mIndexOf = String.prototype.indexOf;
const $mWeakDelete = $WeakMapCtor.prototype.delete;
const $mFreeze = $ObjectFreeze;
// Layers (U5).
const $mRectP = $mProto("DOMRectReadOnly");
const $mToggleP = $mProto("ToggleEvent");
const $mHasAttr = $mMethod($domElementProto, "hasAttribute");
const $mRect = $mMethod($domElementProto, "getBoundingClientRect");
const $mScrollInto = $mMethod($domElementProto, "scrollIntoView");
const $mFirstEl = $mGetter($domElementProto, "firstElementChild");
const $mNextEl = $mGetter($domElementProto, "nextElementSibling");
const $mClientWidth = $mGetter($domElementProto, "clientWidth");
const $mOffsetWidth = $mGetter($mHtmlP, "offsetWidth");
const $mDocEl = $mGetter($domDocumentProto, "documentElement");
const $mInnerWidth = $findGetter($mGlobal, "innerWidth");
const $mInnerHeight = $findGetter($mGlobal, "innerHeight");
const $mRectTop = $mGetter($mRectP, "top");
const $mRectBottom = $mGetter($mRectP, "bottom");
const $mRectLeft = $mGetter($mRectP, "left");
const $mRectRight = $mGetter($mRectP, "right");
const $mClientX = $mGetter($mMouseP, "clientX");
const $mClientY = $mGetter($mMouseP, "clientY");
const $mPrevented = $mGetter($mEventP, "defaultPrevented");
const $mGetPriority = $mMethod($mCssP, "getPropertyPriority");
// Not in every engine, and not needed: a state-keeping move (Chrome 133),
// whether the page draws an element, and a toggle's new state.
const $mMoveBefore = $mMethod($domElementProto, "moveBefore");
const $mCheckVis = $mMethod($domElementProto, "checkVisibility");
const $mBoxes = $mMethod($domElementProto, "getClientRects");
const $mBoxCount = $mGetter($mProto("DOMRectList"), "length");
const $mNewState = $mGetter($mToggleP, "newState");
// Hints, which show on hover and focus:
// a pointer's kind (an engine without it shows a hint on focus alone),
// where a pointer went, and the frames their delays are counted in (a
// timer that can take a string of code is a sink the membrane never
// names, tests/dom_membrane.rs).
const $mFrame = typeof globalThis.requestAnimationFrame === "function" ? globalThis.requestAnimationFrame : null;

// Whether this page has every built-in the membrane calls. A page that
// lacks one takes no patch list, and says so.
const $mReady =
  $domPage &&
  [
    $mCreateEl, $mCreateElNS, $mInsert, $mRemoveChild, $mContains, $mCompareDoc, $mRemoveAttr, $mQuery,
    $mQueryAll,
    $mMatches, $mClosest, $mFocus, $mSetProp, $mGetProp, $mComputed, $mRemoveProp, $mShowModal, $mCloseDialog,
    $mListen, $mUnlisten, $mClone, $mPrevent,
    $mInRange, $mAreaRange, $mFetch, $mResBlob, $mHeaderGet, $mMakeUrl, $mDropUrl, $mUrl,
    $mHasAttr, $mRect, $mScrollInto, $mGetPriority, $mBoxes,
  ].every((f) => typeof f === "function") &&
  [
    $mActive, $mBody, $mParent, $mFirst, $mNext, $mConnected, $mSetData, $mStyle, $mSvgStyle, $mDialogOpen,
    $mDetailsOpen,
    $mType, $mTarget, $mKey, $mCode, $mKeyCode, $mComposing, $mRepeat, $mKeyShift, $mKeyAlt, $mKeyCtrl,
    $mKeyMeta, $mButton, $mMouseShift, $mMouseAlt, $mMouseCtrl, $mMouseMeta, $mRelated, $mInValue,
    $mInSetValue, $mInDefault, $mInChecked, $mInSetChecked, $mInIndet, $mInSetIndet, $mInType, $mInStart, $mInEnd, $mAreaValue,
    $mAreaSetValue, $mAreaDefault, $mAreaStart, $mAreaEnd, $mSelValue, $mSelSetValue, $mResOk, $mResStatus,
    $mResHeaders, $mDocUrl, $mUrlHref,
    $mFirstEl, $mNextEl, $mClientWidth, $mOffsetWidth, $mDocEl, $mInnerWidth, $mInnerHeight,
    $mRectTop, $mRectBottom, $mRectLeft, $mRectRight, $mClientX, $mClientY, $mPrevented, $mBoxCount,
  ].every((f) => typeof f === "function");

// The platform, at load: 1 on Apple's, where "Mod+" is Meta and Option
// types a layout's characters; 2 on Windows', where Ctrl and Alt (AltGr)
// do; else 0, as Linux, whose AltGr is its own. Chrome names it
// exactly; Safari and Firefox only by `navigator.platform`.
const $mOs = (() => {
  try {
    const nav = globalThis.navigator;
    const data = nav !== null && typeof nav === "object" ? nav.userAgentData : undefined;
    const p = data !== null && typeof data === "object" ? data.platform : undefined;
    if (typeof p === "string" && p !== "") return p === "macOS" || p === "iOS" ? 1 : p === "Windows" ? 2 : 0;
    const q = nav.platform;
    const at = (w) => typeof q === "string" && $mCut(q, 0, w.length) === w;
    return at("Mac") || at("iP") ? 1 : at("Win") ? 2 : 0;
  } catch (e) {
    return 0;
  }
})();
const $mApple = $mOs === 1;

const $mSvgNs = "http://www.w3.org/2000/svg";

// Small helpers over captured built-ins.
function $mCodeAt(s, i) {
  return $apply($mCharCode, s, [i]);
}
function $mCut(s, a, b) {
  return $apply($strSliceFn, s, b === undefined ? [a] : [a, b]);
}
function $mLower(s) {
  return $apply($mLowerFn, s, []);
}
function $mStarts(s, p) {
  return s.length >= p.length && $mCut(s, 0, p.length) === p;
}
function $mMap() {
  return new $MapCtor();
}
function $mGet(m, k) {
  return $apply($mapGetFn, m, [k]);
}
function $mHas(m, k) {
  return $apply($mapHasFn, m, [k]);
}
function $mPut(m, k, v) {
  $apply($mapSetFn, m, [k, v]);
}
function $mDrop(m, k) {
  $apply($mapDeleteFn, m, [k]);
}
// A set of names from one String of names between spaces.
function $mNames(text) {
  const m = $mMap();
  $mEachWord(text, (w) => {
    $mPut(m, w, true);
    return true;
  });
  return m;
}
// Calls `f` on each word of `s` between single HTML whitespace characters
// (space, tab, LF, FF and CR, as an HTML attribute's token list splits),
// "" included, until it gives false; gives whether every call gave true.
// A grant list written across lines reads as its words, not as one
// unknown word.
function $mEachWord(s, f) {
  let from = 0;
  for (let i = 0; i <= s.length; i++) {
    const c = i === s.length ? 32 : $mCodeAt(s, i);
    if (c === 32 || c === 9 || c === 10 || c === 12 || c === 13) {
      if (!f($mCut(s, from, i))) return false;
      from = i + 1;
    }
  }
  return true;
}
// A list of Strings, kept in a Map by index.
function $mList() {
  return { __proto__: null, m: $mMap(), n: 0 };
}
function $mAdd(list, x) {
  $mPut(list.m, list.n, x);
  list.n++;
}

// The checks: lib/ui/check.lsc, item for item. Bytes and UTF-16 units
// agree wherever a check counts, since each such check takes ASCII only.
function $mIsLetter(c) {
  return (c >= 65 && c <= 90) || (c >= 97 && c <= 122);
}
function $mIsDigit(c) {
  return c >= 48 && c <= 57;
}
function $mIsLowerC(c) {
  return c >= 97 && c <= 122;
}
function $mIsWord(c) {
  return $mIsLetter(c) || $mIsDigit(c) || c === 95 || c === 45;
}
function $mAll(s, ok) {
  for (let i = 0; i < s.length; i++) if (!ok($mCodeAt(s, i))) return false;
  return true;
}
function $mWordOf(s, low, high) {
  return s.length >= low && s.length <= high && $mAll(s, $mIsWord);
}

const $mHtmlTags = $mNames(
  "div span li a p button ul ol section article nav header footer aside main h1 h2 h3 h4 h5 h6 strong em b i small " +
    "code kbd mark abbr time s del ins pre blockquote figure figcaption dl dt dd br hr img details summary dialog " +
    "form fieldset legend label textarea input select option optgroup table caption thead tbody tfoot tr th td colgroup col svg"
);
const $mSvgInner = $mNames("path g circle rect line polyline polygon ellipse");
const $mVoid = $mNames("br hr img input col");
// The root's displays whose box `contain: paint` clips: not an inline,
// `contents`, `none`, or an internal table or ruby box.
const $mRootDisplays = $mNames(
  "block flow-root flex grid list-item table inline-block inline-flex inline-grid inline-table table-cell"
);
const $mAria = $mNames(
  "current hidden expanded selected live atomic busy haspopup pressed checked disabled invalid required modal " +
    "level posinset setsize sort valuenow valuemin valuemax valuetext orientation readonly multiselectable " +
    "multiline autocomplete keyshortcuts roledescription description colcount colindex rowcount rowindex"
);
const $mIdRefs = $mNames(
  "for popovertarget form aria-controls aria-activedescendant aria-labelledby aria-describedby aria-details " +
    "aria-errormessage aria-flowto aria-owns"
);
const $mStyleProps = $mNames(
  "width height min-width min-height max-width max-height aspect-ratio object-fit object-position flex flex-basis flex-grow flex-shrink " +
    "order gap row-gap column-gap grid-column grid-row grid-template-columns grid-template-rows margin " +
    "margin-top margin-right margin-bottom margin-left padding padding-top padding-right padding-bottom " +
    "padding-left opacity color background-color border-color font-size font-weight line-height " +
    "letter-spacing border-radius border-top-left-radius border-top-right-radius border-bottom-right-radius " +
    "border-bottom-left-radius border-width transition-duration transition-delay top right bottom left inset touch-action"
);
// The insets, which an anchored popover's placement owns.
const $mInsets = $mNames("top right bottom left inset");
const $mStyleFns = $mNames("var calc min max clamp repeat minmax rgb rgba hsl hsla oklch color-mix");
const $mSvgFns = $mNames("matrix translate scale rotate skewx skewy");
const $mSvgAttrs = $mNames(
  "viewBox width height d fill stroke stroke-width stroke-linecap stroke-linejoin fill-rule clip-rule " +
    "transform opacity fill-opacity stroke-opacity cx cy r rx ry x y x1 y1 x2 y2 points"
);
const $mSvgBoxRefused = $mNames("transform opacity fill-opacity stroke-opacity");
const $mControls = $mNames("input textarea select");

// A view's id: a letter, then up to 63 of `A-Z a-z 0-9 _ -`. Or one lsc/ui
// scoped to a component instance: its mount number, 1 to 19 digits with no
// leading 0, `-`, then a view's id.
function $mIdOk(v) {
  let i = 0;
  while (i < 20 && $mIsDigit($mCodeAt(v, i))) i++;
  const t = i === 0 ? v : i < 20 && $mCodeAt(v, 0) !== 48 && $mCodeAt(v, i) === 45 ? $mCut(v, i + 1) : "";
  return $mIsLetter($mCodeAt(t, 0)) && $mWordOf(t, 1, 64);
}
function $mIdListOk(v) {
  return $mEachWord(v, $mIdOk);
}
// An `anchor`, `popupof` or `hintfor`: an id, then `start`, `end` or `center` and a gap 0 to 64,
// then a side (`top`, `bottom`, `left`, `right`), and for a hint its delay 0 to 5000 and
// `open`, `shut` or `dopen`, then an optional boundary `@<id>`, and for `popupof` an optional
// placement target `^<id>`, or null.
function $mPlacement(v, kind) {
  const w = ["", "start", "0", "bottom", "300", "", ""];
  let n = 0;
  $mEachWord(v, (x) => {
    if (n < 7) w[n] = x;
    n++;
    return true;
  });
  // For `popupof`, a trailing `^<id>` names the placement target (`place_at:`).
  let at = "";
  if (kind === "popupof" && n > 4 && n < 7 && $mStarts(w[n - 1], "^")) {
    at = $mCut(w[--n], 1);
    if (!$mIdOk(at)) return null;
  }
  // A trailing `@<id>` names the element whose box bounds the placement.
  let bound = "";
  if (n > 4 && n < 8 && $mStarts(w[n - 1], "@")) {
    bound = $mCut(w[--n], 1);
    if (!$mIdOk(bound)) return null;
  }
  const end = w[1] === "end";
  const center = w[1] === "center";
  if (n !== 1 && (n < 3 || n > (kind === "hintfor" ? 6 : 4))) return null;
  if (!$mIdOk(w[0]) || (!end && !center && w[1] !== "start") || !$mWhole(w[2], 0, 64)) return null;
  const side = w[3];
  if (side !== "top" && side !== "bottom" && side !== "left" && side !== "right") return null;
  if (n >= 5 && !$mWhole(w[4], 0, 5000)) return null;
  if (n === 6 && w[5] !== "open" && w[5] !== "shut" && w[5] !== "dopen") return null;
  return { __proto__: null, id: w[0], end, center, gap: $Number(w[2]), side, top: side === "top", delay: n >= 5 ? $Number(w[4]) : 300, ctl: n === 6 ? w[5] : "", bound, at };
}
function $mWhole(v, low, high) {
  const n = v.length;
  if (n < 1 || n > 7 || !$mAll(v, $mIsDigit)) return false;
  if (n > 1 && $mCodeAt(v, 0) === 48) return false;
  const k = $Number(v);
  return k >= low && k <= high;
}
function $mRoleOk(v) {
  return v.length >= 1 && v.length <= 32 && $mAll(v, $mIsLowerC);
}
function $mDataNameOk(name) {
  const n = name.length;
  const c = $mCodeAt(name, 0);
  if (n < 1 || n > 64 || !($mIsLowerC(c) || $mIsDigit(c))) return false;
  return $mAll(name, (k) => $mIsLowerC(k) || $mIsDigit(k) || k === 45) && !$mStarts(name, "lsc");
}
function $mFieldNameOk(v) {
  return v.length >= 1 && v.length <= 128 && $mAll(v, (k) => $mIsWord(k) || k === 46 || k === 58);
}
// No token that asks for a card, a password, a one-time code or a passkey,
// whose filled value would reach the app's loop (lib/ui/check.lsc's
// credentialFill).
function $mSecretToken(t) {
  return $mStarts(t, "cc-") || t === "current-password" || t === "new-password" || t === "one-time-code" || t === "webauthn";
}
// The HTML standard's autofill field names (lib/ui/check.lsc's
// autofillField) and contact field names (autofillContact).
const $mAutofillFields = $mNames(
  "name honorific-prefix given-name additional-name family-name honorific-suffix nickname username " +
    "new-password current-password one-time-code organization-title organization street-address " +
    "address-line1 address-line2 address-line3 address-level4 address-level3 address-level2 address-level1 " +
    "country country-name postal-code cc-name cc-given-name cc-additional-name cc-family-name cc-number " +
    "cc-exp cc-exp-month cc-exp-year cc-csc cc-type transaction-currency transaction-amount language " +
    "bday bday-day bday-month bday-year sex url photo",
);
const $mAutofillContacts = $mNames(
  "tel tel-country-code tel-national tel-area-code tel-local tel-local-prefix tel-local-suffix tel-extension email impp",
);
const $mAutofillHints = $mNames("home work mobile fax pager");
// An autocomplete value of the HTML standard's grammar, in lowercase, as
// lib/ui/check.lsc's autocompleteOk reads it (`on` or `off` alone, or an
// optional `section-<name>`, then `shipping` or `billing`, then a field
// name, or a contact hint and a contact field name, then `webauthn`, single
// spaces between, at most 64 bytes), that asks for no credential.
function $mAutocompleteOk(v) {
  if (v.length > 64 || !$mAll(v, (k) => $mIsLowerC(k) || $mIsDigit(k) || k === 45 || k === 32)) return false;
  if (v === "on" || v === "off") return true;
  const ts = [];
  let from = 0;
  for (let i = 0; i <= v.length; i++) {
    if (i < v.length && $mCodeAt(v, i) !== 32) continue;
    const t = $mCut(v, from, i);
    if ($mSecretToken(t)) return false;
    ts[ts.length] = t;
    from = i + 1;
  }
  let i = 0;
  const n = ts.length;
  if (i < n && $mStarts(ts[i], "section-")) i++;
  if (i < n && (ts[i] === "shipping" || ts[i] === "billing")) i++;
  if (i === n - 1) return $mHas($mAutofillFields, ts[i]) || $mHas($mAutofillContacts, ts[i]);
  if (i === n - 2) return $mHas($mAutofillHints, ts[i]) && $mHas($mAutofillContacts, ts[i + 1]);
  return false;
}
// A `min` or `max` as an input writes a value (a number, a date, a month, a
// time or a datetime-local): lib/ui/check.lsc holds it to its type's form;
// here, 1 to 32 of digits, `-`, `:`, `.` and `T`.
function $mBoundOk(v) {
  return v.length >= 1 && v.length <= 32 && $mAll(v, (k) => $mIsDigit(k) || k === 45 || k === 58 || k === 46 || k === 84);
}
function $mStepOk(v) {
  if (v === "any") return true;
  if (v.length < 1 || v.length > 16 || v === ".") return false;
  let dots = 0;
  for (let i = 0; i < v.length; i++) {
    const k = $mCodeAt(v, i);
    if (k === 46) dots++;
    else if (!$mIsDigit(k)) return false;
  }
  return dots <= 1;
}

// A key binding, parsed: "Mod+Shift+k" and its kin, or one punctuation
// key, as "[" or "Ctrl++" (lib/ui's keySpecOk), or null.
function $mKeySpec(spec) {
  const k = { __proto__: null, shift: false, alt: false, ctrl: false, meta: false, take: false, page: false, key: "", lower: "", code: "", punct: false };
  // The key follows the last "+" but its own.
  let at = spec.length - 1;
  if ($mCodeAt(spec, at) === 43) at--;
  while (at >= 0 && $mCodeAt(spec, at) !== 43) at--;
  const last = $mCut(spec, at + 1);
  const c = $mCodeAt(last, 0);
  if (last.length === 1 && c > 32 && c < 127 && !$mIsLetter(c) && !$mIsDigit(c)) {
    k.punct = true;
    k.key = k.lower = last;
  } else {
    if (last.length < 1 || last.length > 32 || !$mAll(last, (c) => $mIsLetter(c) || $mIsDigit(c))) return null;
    // The space bar's key is " ".
    k.key = last === "Space" ? " " : last;
    k.lower = $mLower(k.key);
    if (last.length === 1) {
      const c = $mCodeAt(k.lower, 0);
      k.code = $mIsDigit(c) ? "Digit" + last : "Key" + $mFromCharCode(c - 32);
    }
  }
  const seen = $mMap();
  let from = 0;
  for (let i = 0; i <= at; i++) {
    if ($mCodeAt(spec, i) !== 43) continue;
    const part = $mCut(spec, from, i);
    from = i + 1;
    // Each modifier at most once.
    if ($mHas(seen, part)) return null;
    $mPut(seen, part, true);
    if (part === "Shift") k.shift = true;
    else if (part === "Alt") k.alt = true;
    else if (part === "Ctrl") k.ctrl = true;
    else if (part === "Meta") k.meta = true;
    else if (part === "Consume") k.take = true;
    else if (part === "Page") k.page = true;
    else if (part !== "Mod") return null;
    else if ($mApple) k.meta = true;
    else k.ctrl = true;
  }
  // A punctuation key is the character, whatever Shift typed it; "Consume+" takes only Escape and Enter, bare.
  if (k.take && (k.page || (k.key !== "Escape" && k.key !== "Enter") || k.shift || k.alt || k.ctrl || k.meta)) return null;
  return k.punct && k.shift ? null : k;
}

function $mStylePropOk(name) {
  if ($mStarts(name, "--")) return $mWordOf($mCut(name, 2), 1, 64);
  return $mHas($mStyleProps, name);
}

// The CSS global keywords, and the units a <length-percentage> may take
// (lib/ui/check.lsc's cssGlobalKeyword and cssLengthUnit).
const $mGlobalKeywords = $mNames("inherit initial unset revert revert-layer");
const $mLenUnits = $mNames(
  "% px em rem ch ex cap ic lh rlh vw vh vi vb vmin vmax svw svh svi svb svmin svmax " +
    "lvw lvh lvi lvb lvmin lvmax dvw dvh dvi dvb dvmin dvmax cqw cqh cqi cqb cqmin cqmax cm mm q in pc pt"
);
function $mTrimSp(s) {
  let a = 0;
  let b = s.length;
  while (a < b && $mCodeAt(s, a) === 32) a++;
  while (b > a && $mCodeAt(s, b - 1) === 32) b--;
  return $mCut(s, a, b);
}
// One call spanning the whole token: `calc`, `min`, `max` or `clamp` with a
// non-empty body, or `var(--name[, fallback])` with a `--` property and a
// non-empty fallback (lib/ui/check.lsc's cssVarOk and cssMathFnOk).
function $mCallOk(t, varForm) {
  const n = t.length;
  if (n < 2 || $mCodeAt(t, n - 1) !== 41) return false;
  let open = -1;
  for (let i = 0; i < n; i++) {
    if ($mCodeAt(t, i) === 40) {
      open = i;
      break;
    }
  }
  if (open < 0) return false;
  const f = $mLower($mCut(t, 0, open));
  if (varForm ? f !== "var" : f !== "calc" && f !== "min" && f !== "max" && f !== "clamp") return false;
  let depth = 0;
  let comma = -1;
  for (let i = open; i < n; i++) {
    const c = $mCodeAt(t, i);
    if (c === 40) depth++;
    else if (c === 41) {
      depth--;
      if (depth < 0 || (depth === 0 && i !== n - 1)) return false;
    } else if (varForm && c === 44 && depth === 1 && comma < 0) comma = i;
  }
  if (depth !== 0) return false;
  if (varForm) {
    const prop = $mTrimSp($mCut(t, open + 1, comma >= 0 ? comma : n - 1));
    if (!$mStarts(prop, "--") || !$mWordOf($mCut(prop, 2), 1, 64)) return false;
    if (comma >= 0 && $mTrimSp($mCut(t, comma + 1, n - 1)) === "") return false;
    return true;
  }
  return $mTrimSp($mCut(t, open + 1, n - 1)) !== "";
}
// A CSS `<length-percentage>`: unitless `0`, a number with `%` or a length
// unit, or a `var`/`calc`/`min`/`max`/`clamp` call (lib/ui/check.lsc's
// cssLengthOrPctOk).
function $mLenPctOk(t) {
  if ($mCallOk(t, true) || $mCallOk(t, false)) return true;
  const n = t.length;
  if (n < 1) return false;
  let i = 0;
  if ($mCodeAt(t, 0) === 43 || $mCodeAt(t, 0) === 45) i = 1;
  let before = 0;
  let allZero = true;
  while (i < n && $mIsDigit($mCodeAt(t, i))) {
    if ($mCodeAt(t, i) !== 48) allZero = false;
    before++;
    i++;
  }
  let hasDot = false;
  let after = 0;
  if (i < n && $mCodeAt(t, i) === 46) {
    hasDot = true;
    i++;
    while (i < n && $mIsDigit($mCodeAt(t, i))) {
      if ($mCodeAt(t, i) !== 48) allZero = false;
      after++;
      i++;
    }
  }
  if (before === 0 && after === 0) return false;
  if (hasDot && after === 0) return false;
  const suffix = $mLower($mCut(t, i));
  return suffix === "" ? allZero : $mHas($mLenUnits, suffix);
}
// Splits a style value on single spaces at parenthesis depth 0, or null on
// empty input or leading, trailing or repeated spaces (lib/ui/check.lsc's
// splitStyleTokens).
function $mSplitTokens(v) {
  const n = v.length;
  if (n === 0) return null;
  const out = $mList();
  let depth = 0;
  let start = 0;
  for (let i = 0; i < n; i++) {
    const c = $mCodeAt(v, i);
    if (c === 40) depth++;
    else if (c === 41) {
      if (depth < 1) return null;
      depth--;
    } else if (c === 32 && depth === 0) {
      if (i === start) return null;
      $mAdd(out, $mCut(v, start, i));
      start = i + 1;
    }
  }
  if (depth !== 0 || start === n) return null;
  $mAdd(out, $mCut(v, start, n));
  return out;
}
// An `object-fit` value CSS takes (lib/ui/check.lsc's objectFitOk).
function $mObjectFitOk(v) {
  if ($mHas($mGlobalKeywords, v) || $mCallOk(v, true)) return true;
  return v === "fill" || v === "contain" || v === "cover" || v === "none" || v === "scale-down";
}
// An `object-position` value CSS takes (lib/ui/check.lsc's
// objectPositionOk): 1, 2 or 4 tokens of left/center/right/top/bottom and
// <length-percentage> in valid axis order; CSS dropped the 3-value form.
function $mObjectPositionOk(v) {
  const ts = $mSplitTokens(v);
  if (ts === null) return false;
  const n = ts.n;
  const t = (i) => $mGet(ts.m, i);
  const x = (s) => s === "left" || s === "right";
  const y = (s) => s === "top" || s === "bottom";
  if (n === 1) {
    const t0 = t(0);
    return $mHas($mGlobalKeywords, t0) || x(t0) || y(t0) || t0 === "center" || $mLenPctOk(t0);
  }
  if (n === 2) {
    const t0 = t(0);
    const t1 = t(1);
    const xFirst = x(t0) || t0 === "center" || $mLenPctOk(t0);
    const ySecond = y(t1) || t1 === "center" || $mLenPctOk(t1);
    const yFirst = y(t0) || t0 === "center";
    const xSecond = x(t1) || t1 === "center";
    return (xFirst && ySecond) || (yFirst && xSecond);
  }
  if (n === 4) {
    const t0 = t(0);
    const t1 = t(1);
    const t2 = t(2);
    const t3 = t(3);
    if (x(t0) && $mLenPctOk(t1) && y(t2) && $mLenPctOk(t3)) return true;
    return y(t0) && $mLenPctOk(t1) && x(t2) && $mLenPctOk(t3);
  }
  return false;
}

// A `touch-action` value CSS takes (lib/ui/check.lsc's touchActionOk):
// `auto`, `none` or `manipulation`, or one or more of `pan-x` (or
// `pan-left` or `pan-right`), `pan-y` (or `pan-up` or `pan-down`) and
// `pinch-zoom`, each axis at most once.
function $mTouchActionOk(v) {
  if (v === "auto" || v === "none" || v === "manipulation") return true;
  const ts = $mSplitTokens(v);
  if (ts === null) return false;
  let x = false;
  let y = false;
  let pinch = false;
  for (let i = 0; i < ts.n; i++) {
    const w = $mGet(ts.m, i);
    if (w === "pan-x" || w === "pan-left" || w === "pan-right") {
      if (x) return false;
      x = true;
    } else if (w === "pan-y" || w === "pan-up" || w === "pan-down") {
      if (y) return false;
      y = true;
    } else if (w === "pinch-zoom") {
      if (pinch) return false;
      pinch = true;
    } else return false;
  }
  return true;
}
// The problem with a style value, or with `svg` an SVG attribute's value,
// or "" (lib/ui's valueProblem). Only ASCII letters, digits, spaces and
// `. , % # ( ) + - * / _`; balanced parentheses; and each word before a
// `(` an allowed function in any case. So `url(`, `URL(` and `\75 rl(`
// are all refused.
function $mValueProblem(v, svg) {
  if (v === "") return "is empty; leave the property out instead";
  if (v.length > 1024) return "is longer than 1024 bytes";
  let depth = 0;
  let from = -1;
  let word = "";
  for (let i = 0; i < v.length; i++) {
    const c = $mCodeAt(v, i);
    if ($mIsWord(c)) {
      if (from < 0) from = i;
      continue;
    }
    if (from >= 0) {
      word = $mCut(v, from, i);
      from = -1;
    }
    if (c === 92) return "holds a backslash, a CSS escape";
    if (c === 34 || c === 39) return "holds a quote";
    if (c === 47 && $mCodeAt(v, i + 1) === 42) return "holds a comment";
    if (c === 40) {
      const f = $mLower(word);
      if (word !== "" && !$mHas($mStyleFns, f) && !(svg && $mHas($mSvgFns, f))) {
        return "calls `" + word + "(`, which is not an allowed function";
      }
      depth++;
      word = "";
    } else if (c === 41) {
      if (depth < 1) return "closes a parenthesis it never opened";
      depth--;
      word = "";
    } else if (c !== 32) {
      word = "";
      if (!(c === 46 || c === 44 || c === 37 || c === 35 || c === 43 || c === 42 || c === 47)) {
        return "holds a character a style value may not";
      }
    }
  }
  return depth !== 0 ? "leaves a parenthesis open" : "";
}

function $mIsHex(c) {
  return $mIsDigit(c) || (c >= 97 && c <= 102) || (c >= 65 && c <= 70);
}
// Whether `p` is a canonical same-origin path or pattern (lib/ui's
// patternOk).
function $mPatternOk(p) {
  if (!$mStarts(p, "/") || $mStarts(p, "//") || p.length > 2048) return false;
  let query = false;
  let segment = 0;
  for (let i = 0; i <= p.length; i++) {
    const c = i < p.length ? $mCodeAt(p, i) : 47;
    if (!query && (c === 47 || c === 63)) {
      const seg = $mCut(p, segment, i);
      if (seg === "." || seg === "..") return false;
      segment = i + 1;
      if (c === 63) query = true;
    }
    if (i === p.length) break;
    if (c === 42) {
      const after = i + 1 < p.length ? $mCodeAt(p, i + 1) : 47;
      if (after === 42 || $mIsWord(after)) return false;
    }
    if (c === 37) {
      if (i + 2 >= p.length) return false;
      const a = $mCodeAt(p, i + 1);
      const b = $mCodeAt(p, i + 2);
      if (!$mIsHex(a) || !$mIsHex(b) || (a === 50 && (b === 101 || b === 69))) return false;
    }
    const ok =
      $mIsWord(c) || c === 47 || c === 46 || c === 126 || c === 42 || c === 63 || c === 61 || c === 38 ||
      c === 43 || c === 44 || c === 58 || c === 64 || c === 59 || c === 33 || c === 36 || c === 37;
    if (!ok) return false;
  }
  return true;
}
// Whether `path` matches the canonical `pattern`, where each `*` takes the
// whole run of 1 to 128 word bytes there.
function $mPatternMatches(pattern, path) {
  let s = 0;
  for (let p = 0; p < pattern.length; p++) {
    const c = $mCodeAt(pattern, p);
    if (c === 42) {
      let run = 0;
      while (run <= 128 && s + run < path.length && $mIsWord($mCodeAt(path, s + run))) run++;
      if (run < 1 || run > 128) return false;
      s += run;
    } else {
      if (s >= path.length || $mCodeAt(path, s) !== c) return false;
      s++;
    }
  }
  return s === path.length;
}
function $mGranted(list, path) {
  if (path.length > 100000) return false;
  for (let i = 0; i < list.n; i++) if ($mPatternMatches($mGet(list.m, i), path)) return true;
  return false;
}
function $mHostOk(host) {
  let colon = -1;
  for (let i = 0; i < host.length; i++) {
    if ($mCodeAt(host, i) === 58) {
      colon = i;
      break;
    }
  }
  const name = colon < 0 ? host : $mCut(host, 0, colon);
  if (name === "" || name.length > 253) return false;
  if (!$mAll(name, (k) => $mIsLowerC(k) || $mIsDigit(k) || k === 46 || k === 45)) return false;
  return colon < 0 || $mWhole($mCut(host, colon + 1), 1, 65535);
}

// The page's grants (j1 item 1).
let $mRootName = null;
let $mPrefix = "";
let $mReads = $mList();
let $mImages = $mList();
let $mLinks = $mList();
let $mSaves = $mList();
// The paths a form's `action` may name, apart from
// data-lsc-posts: a form action is never a path the page's script may
// fetch or post to, unless data-lsc-posts names it too.
let $mFormPosts = $mList();
let $mOutbound = $mList();
let $mAnyHost = false;
let $mFrom = $mList();

// Under `*`, a link to a host the page does not name must hold a
// URL that a `net.get` reply from a `data-lsc-outbound-from` path held
// whole: the newest 2048 seen (a link written sees its URL again), each
// up to 2048 long.
const $mSeen = $mMap();
const $mSeenSlots = $mMap();
let $mSeenNext = 0;
function $mSee(url) {
  if (url.length > 2048 || !$mStarts(url, "https://")) return;
  const at = $mSeenNext;
  const old = $mGet($mSeenSlots, at);
  if ($mGet($mSeen, old) === at) $mDrop($mSeen, old);
  $mPut($mSeenSlots, at, url);
  $mPut($mSeen, url, at);
  $mSeenNext = (at + 1) % 2048;
}
// From `https:` to a space, control, non-ASCII, quote, `<>`, backquote or
// backslash, but JSON's `\/` and `\u00XX`; as written, then less each of
// up to three of the `.,:;!?)]}` prose may end it with; each once a reply.
function $mSawReply(text, see) {
  const once = $mMap();
  for (let i = 0; (i = $apply($mIndexOf, text, ["https:", i])) >= 0; ) {
    let url = "";
    for (; i < text.length && url.length <= 2048; i++) {
      let c = $mCodeAt(text, i);
      if (c === 92) {
        const e = $mCut(text, i + 1, i + 6);
        if ($mStarts(e, "/")) c = 47;
        else if ($mStarts(e, "u00") && e.length === 5) {
          c = $Number("0x" + $mCut(e, 3));
          i += 4;
        } else break;
        i++;
      }
      if (!(c > 32 && c < 127) || c === 34 || c === 39 || c === 60 || c === 62 || c === 92 || c === 96) break;
      url += $mFromCharCode(c);
    }
    if (url.length > 2048) continue;
    for (let end = url.length, k = 0; k < 4; k++, end--) {
      const u = $mCut(url, 0, end);
      if (!$mHas(once, u)) {
        $mPut(once, u, true);
        see(u);
      }
      if (!$mHas($mProse, $mCut(u, end - 1, end))) break;
    }
  }
}
const $mProse = $mNames(". , : ; ! ? ) ] }");

// The paths and patterns the script's attribute `name` grants, into
// `list`: "", or what is wrong.
function $mReadPaths(script, name, list) {
  const text = $apply($domGetAttribute, script, [name]);
  if (text === null || text === "") return "";
  let bad = "";
  $mEachWord(text, (w) => {
    if (w === "") return true;
    if (!$mPatternOk(w)) {
      bad = name + " holds \"" + w + "\", which is not a canonical same-origin path or pattern";
      return false;
    }
    $mAdd(list, w);
    return true;
  });
  return bad;
}

// Reads the grants from the module's script, at load, and checks where
// the root sits. "" when all is well, else what is wrong.
function $mReadGrants(script, root) {
  const id = $apply($domGetAttribute, root, ["id"]);
  if (typeof id === "string" && $mWordOf(id, 1, 64) && $mAll(id, (c) => c !== 45)) {
    $mRootName = id;
    $mPrefix = "lsc-" + id + "-";
  }
  const place = $mRootPlaceProblem(root);
  if (place !== "") return place;
  const prefix = $mPrefixProblem(root);
  if (prefix !== "") return prefix;
  const paths = (name, list) => $mReadPaths(script, name, list);
  const bad =
    paths("data-lsc-reads", $mReads) ||
    paths("data-lsc-images", $mImages) ||
    paths("data-lsc-links", $mLinks) ||
    paths("data-lsc-saves", $mSaves) ||
    paths("data-lsc-form-posts", $mFormPosts) ||
    paths("data-lsc-outbound-from", $mFrom);
  if (bad !== "") return bad;
  const hosts = $apply($domGetAttribute, script, ["data-lsc-outbound"]);
  let wrong = "";
  $mEachWord(hosts || "", (w) => {
    if (w === "") return true;
    // `*`: any other host, for a URL a reply held ($mSeen).
    if (w === "*") $mAnyHost = true;
    else if ($mHostOk(w)) $mAdd($mOutbound, w);
    else {
      wrong = "data-lsc-outbound holds \"" + w + "\", which is not a lowercase host name";
      return false;
    }
    return true;
  });
  // `*` holds only what a link source's reply held, so each needs
  // the other.
  if (wrong === "" && $mAnyHost !== ($mFrom.n > 0)) wrong = "data-lsc-outbound's `*` and data-lsc-outbound-from need each other";
  return wrong;
}

// Where the root may sit (check.lsc's precondition, which `ui.html`
// needs and the membrane enforces, at `main` and before each list): in no
// element that acts on what it holds, so that a click, Enter or a submit
// inside the view cannot follow a page's link, press its button, toggle
// its details or submit its form, which the root's listeners never see;
// and as a box that `contain: paint` clips (not `display: inline` or
// `contents`).
function $mRootPlaceProblem(root) {
  if (!$mReady) return "";
  const around = $apply($mClosest, root, ["p, a, button, label, summary, form, h1, h2, h3, h4, h5, h6, table"]);
  if (around !== null) {
    return "the root is in, or is, a <" + $apply($domLocalName, around, []) + ">: give it a place outside p, a, button, label, summary, form, headings and tables";
  }
  const display = $mRootDisplay(root);
  if (!$mHas($mRootDisplays, display)) {
    return "the root's display is " + display + ", which nothing clips the view to: make it a block";
  }
  return "";
}
function $mRootDisplay(root) {
  return $apply($mGetProp, $apply($mComputed, $mGlobal, [root]), ["display"]);
}
// No element outside the root names an id or a name the view's would
// (a `popovertarget`, a label's `for`, a radio's group, a `form` owner):
// the prefix is the view's. Checked at `main`.
function $mPrefixProblem(root) {
  if (!$mReady || $mRootName === null) return "";
  const p = $mPrefix;
  const named = $apply($domQueryAll, $domDocument, [
    '[id^="' + p + '"], [name^="' + p + '"], [for^="' + p + '"], [form^="' + p + '"], [list^="' + p + '"], [popovertarget^="' + p + '"]',
  ]);
  const n = $apply($domListLength, named, []);
  for (let i = 0; i < n; i++) {
    if (!$apply($mContains, root, [$apply($domListItem, named, [i])])) {
      return "an element outside the root has an id, name or reference that starts " + p + ", which only the view's may";
    }
  }
  return "";
}

// A path the page declared, or a `#id`, as a whole URL: written, or
// fetched, against the document's URL rather than its base, which a
// `<base>`, there now or added later, could move anywhere. A path keeps
// the page's origin, which history cannot change; a `#id` link names the
// page's URL as it was when written.
function $mAbsolute(path) {
  return $apply($mUrlHref, new $mUrl(path, $apply($mDocUrl, $domDocument, [])), []);
}

// The lowercased host of an `https:` URL.
function $mHostOf(url) {
  const rest = $mCut(url, 8);
  let stop = rest.length;
  for (let i = 0; i < rest.length; i++) {
    const c = $mCodeAt(rest, i);
    if (c === 47 || c === 63 || c === 35) {
      stop = i;
      break;
    }
  }
  return $mLower($mCut(rest, 0, stop));
}
function $mNamed(host) {
  for (let i = 0; i < $mOutbound.n; i++) if ($mGet($mOutbound.m, i) === host) return true;
  return false;
}
function $mHrefProblem(url) {
  if ($mStarts(url, "#")) return $mIdOk($mCut(url, 1)) ? "" : "href \"" + url + "\" names no id";
  if ($mStarts(url, "/") && !$mStarts(url, "//")) {
    // `links` matches the path and query alone; the fragment after the
    // first `#` is one id, as lib/ui's hrefProblem takes it, but
    // never an instance's scoped form, which `$mIdOk` takes.
    const at = $apply($mIndexOf, url, ["#"]), t = $mCut(url, at + 1);
    if (!$mGranted($mLinks, at < 0 ? url : $mCut(url, 0, at))) return "href \"" + url + "\" is not a path the page declares for links";
    if (at >= 0 && !($mIsLetter($mCodeAt(t, 0)) && $mWordOf(t, 1, 64))) return "href \"" + url + "\" names no id";
    return "";
  }
  if ($mStarts(url, "https://")) {
    const host = $mHostOf(url);
    if (host === "" || !$mHostOk(host)) return "href \"" + url + "\" has no plain host name";
    if (!$mAll($mCut(url, 8 + host.length), (k) => k > 32 && k < 127 && k !== 92)) {
      return "href \"" + url + "\" holds a space, a control character, a backslash or a non-ASCII character";
    }
    // Under `*`, $mSetAttr holds the URL to a link source's reply.
    if ($mAnyHost || $mNamed(host)) return "";
    return "href \"" + url + "\" names host " + host + ", which the page does not declare for outbound links";
  }
  return "href \"" + url + "\" is not a declared path, an https: URL or #id";
}
function $mActionProblem(url) {
  if ($mStarts(url, "/") && !$mStarts(url, "//")) {
    return $mGranted($mFormPosts, url) ? "" : "action \"" + url + "\" is not a path the page declares in data-lsc-form-posts";
  }
  return "action \"" + url + "\" is not a same-origin path the page declares in data-lsc-form-posts";
}
function $mSrcProblem(url) {
  if ($mStarts(url, "data:")) {
    const plain =
      $mStarts(url, "data:image/") &&
      $mAll(url, (k) => $mIsWord(k) || k === 43 || k === 47 || k === 61 || k === 59 || k === 44 || k === 46 || k === 37 || k === 58);
    return plain ? "" : "src is a data: URL that is not a plain data:image/ URL";
  }
  if ($mStarts(url, "/") && !$mStarts(url, "//")) {
    return $mGranted($mReads, url) || $mGranted($mImages, url)
      ? ""
      : "src \"" + url + "\" is not a path the page declares for reads or images";
  }
  return "src \"" + url + "\" is not a data:image/ URL or a declared path";
}

// Whether `tag` is an SVG element: `svg` itself or a shape inside one.
function $mIsSvg(tag) {
  return tag === "svg" || $mHas($mSvgInner, tag);
}

// The problem with attribute `name="value"` on `tag`, or "" (lib/ui's
// attrProblem; `value` is also allowed on an input and an option, where the
// diff sends a control's value that the model does not own as an attribute,
// and on a submit button, where it is the value the form sends).
function $mAttrProblem(tag, name, value) {
  if (name === "class" || name === "aria-label" || name === "aria-hidden") return "";
  if (name === "role") {
    if (!$mRoleOk(value)) return "role is not a role name";
    // A switch is a button, which takes Space, Enter and a press (lib/ui's
    // switchProblem).
    return value === "switch" && tag !== "button" ? "a switch is a button" : "";
  }
  if ($mIsSvg(tag)) {
    if (!$mHas($mSvgAttrs, name)) return name + " is not an SVG attribute lsc/ui allows";
    if (tag === "svg" && $mHas($mSvgBoxRefused, name)) return name + " cannot be on the svg itself";
    if (tag === "svg" && (name === "width" || name === "height") && !$mWhole(value, 0, 16384)) {
      return "an svg's " + name + " is a whole number from 0 to 16384";
    }
    const p = $kRun(value, true, tag, name);
    return p === "" ? "" : name + " " + p;
  }
  if ($mStarts(name, "aria-")) {
    if ($mHas($mIdRefs, name)) return $mIdListOk(value) ? "" : name + " must name ids";
    return $mHas($mAria, $mCut(name, 5)) ? "" : name + " is not an ARIA attribute lsc/ui allows";
  }
  if ($mStarts(name, "data-")) return $mDataNameOk($mCut(name, 5)) ? "" : name + " is not a data- name lsc/ui allows";
  if (name === "id") return $mIdOk(value) ? "" : "id is not a letter then up to 63 letters, digits, _ or -";
  if (name === "title") return "";
  if (name === "label") return tag === "optgroup" ? "" : "label is an optgroup's";
  if (name === "hidden" || name === "inert") return value === "" ? "" : name + " takes no value";
  if (name === "tabindex") return value === "0" || value === "-1" ? "" : "tabindex is 0 or -1";
  if (name === "popover") {
    // A dialog is a layer of its own, as check.lsc says.
    if (tag === "dialog") return "a dialog is no popover";
    return value === "auto" || value === "flow" || value === "manual" ? "" : "popover is auto, flow or manual";
  }
  if (name === "sheet") {
    if (tag !== "div" && tag !== "section" && tag !== "aside") return "a sheet is a div, a section or an aside";
    // Any value but none (`page`, or a contained sheet's `lock`) is the page
    // sheet runtime's to judge (`$qRun.attr`), and needs it.
    return value === "" ? "" : $qRun === null ? "no page sheet runtime" : $qRun.attr(tag, value);
  }
  if (name === "dismissible") {
    if (tag !== "dialog" && tag !== "div" && tag !== "section" && tag !== "aside") return "dismissible is a dialog's or a sheet's";
    return value === "true" || value === "false" ? "" : "dismissible is true or false";
  }
  if (name === "returnto") return $mIdOk(value) ? "" : "returnto must name an id";
  if (name === "hintfor" && $hRun === null && $mPlacement(value, name) !== null) return $hMissing;
  if (name === "anchor" || name === "popupof" || name === "hintfor") return $mPlacement(value, name) !== null ? "" : name + " must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen";
  if (name === "autofocus" || name === "noimplicitsubmit") return value === "" ? "" : name + " takes no value";
  if (name === "href") return tag === "a" ? $mHrefProblem(value) : "href is only for a link";
  // A form's native POST target, held to data-lsc-form-posts; without an
  // app `submit` listener, submitting such a form navigates natively.
  if (name === "action") return tag === "form" ? $mActionProblem(value) : "action is only for a form";
  if (name === "method") return tag === "form" && value === "post" ? "" : "method is a form's, and only post";
  // `_blank` and no other target; `download` with no
  // name, whose path $mLinkFix holds to data-lsc-saves.
  if (name === "target") return tag === "a" && value === "_blank" ? "" : "target is a link's, and only _blank";
  if (name === "download") return tag === "a" && value === "" ? "" : "download is a link's, with no value";
  if (name === "src") return tag === "img" ? $mSrcProblem(value) : "src is only for an image";
  if (name === "alt" || name === "loading" || name === "decoding") {
    if (tag !== "img") return name + " is only for an image";
    if (name === "loading" && value !== "lazy" && value !== "eager") return "loading is lazy or eager";
    if (name === "decoding" && value !== "sync" && value !== "async" && value !== "auto") return "decoding is sync, async or auto";
    return "";
  }
  if ((name === "width" || name === "height") && tag === "img") {
    return $mWhole(value, 0, 16384) ? "" : "an image's " + name + " is a whole number from 0 to 16384";
  }
  if (name === "value") return tag === "input" || tag === "option" || tag === "button" ? "" : "value is a control's, through the value patch";
  // A file input's type, accept, capture and multiple: the files runtime's.
  const fp = $fRun && $fRun.attrProblem(tag, name, value);
  if (fp != null) return fp;
  if (name === "type") {
    if (tag === "button") return value === "button" || value === "submit" ? "" : "a button's type is button or submit";
    if (tag === "input") {
      const ok = value === "text" || value === "email" || value === "search" || value === "url" || value === "tel" || value === "time" || value === "number" || value === "date" || value === "month" || value === "datetime-local" || value === "color" || value === "checkbox" || value === "radio";
      return ok ? "" : "an input's type is text, email, search, url, tel, time, number, date, month, datetime-local, color, checkbox or radio";
    }
    return "type is not an attribute of <" + tag + ">";
  }
  if (name === "disabled") {
    const ok = tag === "button" || tag === "input" || tag === "textarea" || tag === "select" || tag === "option" || tag === "optgroup" || tag === "fieldset";
    if (!ok) return "disabled is not an attribute of <" + tag + ">";
    return value === "" ? "" : "disabled takes no value";
  }
  if (name === "inputmode") {
    if (tag !== "input" && tag !== "textarea") return "inputmode is only for an input or textarea";
    return value === "none" || value === "text" || value === "decimal" || value === "numeric" || value === "tel" || value === "search" || value === "email" || value === "url"
      ? "" : "inputmode is none, text, decimal, numeric, tel, search, email or url";
  }
  if (name === "readonly") {
    if (tag !== "input" && tag !== "textarea") return "readonly is only for an input or a textarea";
    return value === "" ? "" : "readonly takes no value";
  }
  if (name === "novalidate") {
    if (tag !== "form") return "novalidate is only for a form";
    return value === "" ? "" : "novalidate takes no value";
  }
  if (name === "required" || name === "name" || name === "autocomplete") {
    // A form takes a name and an autocomplete of on or off alone (lib/ui's
    // attrProblem); autofill tokens and required are a control's.
    if (tag === "form" && name !== "required") {
      if (name === "name") return $mFieldNameOk(value) ? "" : "name is not 1 to 128 of letters, digits, _ . : -";
      return value === "on" || value === "off" ? "" : "a form's autocomplete is on or off";
    }
    if (!$mHas($mControls, tag) && !(name === "name" && tag === "button")) return name + " is only for a control";
    if (name === "required" && value !== "") return "required takes no value";
    if (name === "name" && !$mFieldNameOk(value)) return "name is not 1 to 128 of letters, digits, _ . : -";
    if (name === "autocomplete" && !$mAutocompleteOk(value)) return "autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey";
    return "";
  }
  // What these hold is no credential, so a mounted page takes them.
  if (name === "min" || name === "max") return tag === "input" && $mBoundOk(value) ? "" : name + " is an input's bound, written as its value is";
  if (name === "pattern") return tag === "input" && value.length >= 1 && value.length <= 1024 ? "" : "pattern is an input's, 1 to 1024 long";
  if (name === "enterkeyhint") {
    if (tag !== "input" && tag !== "textarea") return "enterkeyhint is only for an input or textarea";
    return value === "enter" || value === "done" || value === "go" || value === "next" || value === "previous" || value === "search" || value === "send"
      ? "" : "enterkeyhint is enter, done, go, next, previous, search or send";
  }
  if (name === "placeholder" || name === "maxlength") {
    if (tag !== "input" && tag !== "textarea") return name + " is only for a text field";
    return name === "maxlength" && !$mWhole(value, 0, 1000000) ? "maxlength is a whole number" : "";
  }
  if (name === "rows") return tag === "textarea" && $mWhole(value, 1, 1000) ? "" : "rows is a textarea's whole number from 1 to 1000";
  if (name === "step") return tag === "input" && $mStepOk(value) ? "" : "step is an input's number or any";
  if (name === "selected") return tag === "option" && value === "" ? "" : "selected is an option's, with no value";
  if (name === "for") return tag === "label" && $mIdOk(value) ? "" : "for is a label's, and names an id";
  if (name === "form") return tag === "button" && $mIdOk(value) ? "" : "form is a button's, and names an id";
  if (name === "popovertarget") return tag === "button" && $mIdOk(value) ? "" : "popovertarget is a button's, and names an id";
  if (name === "open") return tag === "details" && value === "" ? "" : "open is a details element's, with no value";
  if (name === "datetime") return tag === "time" || tag === "del" || tag === "ins" ? "" : "datetime is only for <time>, <del> or <ins>";
  if (name === "scope") {
    if (tag !== "th") return "scope is only for a header cell";
    return value === "row" || value === "col" || value === "rowgroup" || value === "colgroup" ? "" : "scope is row, col, rowgroup or colgroup";
  }
  if (name === "colspan" || name === "rowspan") {
    if (tag !== "td" && tag !== "th") return name + " is only for a table cell";
    return $mWhole(value, 1, name === "colspan" ? 1000 : 65534) ? "" : name + " is out of range";
  }
  if (name === "start") {
    if (tag !== "ol") return "start is only for an ordered list";
    const neg = $mCodeAt(value, 0) === 45;
    const digits = neg ? $mCut(value, 1) : value;
    return (neg ? digits !== "0" : true) && $mWhole(digits, 0, 1000000) ? "" : "start is out of range";
  }
  if ($mStarts($mLower(name), "on")) return name + ": an event is a listen patch, never an attribute";
  return name + " is not an attribute lsc/ui allows";
}

// The problem with listening for `name` on `tag`, or "". A key binding is
// "keydown" with its key in `value`.
function $mEventProblem(tag, name, value) {
  if (name === "lsc-copy") return $copyProblem(tag, value);
  if (name === "lsc-keycopy") return $keyCopyProblem(value);
  if (name === "lsc-drag" || $mStarts(name, "lsc-snap-")) return $gRun === null ? $gMissing : $gRun.eventProblem(tag, name, value);
  const ep = ($sRun && $sRun.eventProblem(tag, name, value)) ?? ($uRun && $uRun.eventProblem(tag, name, value)) ?? ($fRun && $fRun.eventProblem(tag, name, value));
  if (ep != null) return ep;
  if (name === "lsc-visible") return $vRun === null ? $vMissing : $vRun.problem(tag, value);
  if (name === "lsc-hidden" || name === "lsc-ratio" || name === "lsc-root") return value === "" ? "" : name + " takes no value";
  if (name === "keydown") return $mKeySpec(value) !== null ? "" : "key \"" + value + "\" is not a key binding";
  if (name === "paste") {
    if (tag !== "input" && tag !== "textarea") return "on paste is only for an input or a textarea";
    const acc = $mStarts(value, "accept:");
    if (acc && $pRun === null) return $pMissing;
    return value === "" || value === "consume" || (acc && $pRun.ok(value)) ? "" : "a paste listener's value is empty, consume or accept:url, accept:files, accept:url,files";
  }
  if (name === "animationend") return $mWordOf(value, 1, 64) ? "" : "an animation's name is 1 to 64 letters, digits, _ or -";
  if (value !== "") return "only a keydown, paste, animationend, copy, drag or visible listener takes a value";
  if (name === "click" || name === "toggle" || name === "close" || name === "typeahead" || name === "openchange" || name === "placed" || name === "focus" || name === "blur") return "";
  if (name === "input" || name === "change") return $mHas($mControls, tag) ? "" : name + " is only for a control";
  if (name === "submit") return tag === "form" ? "" : "submit is only for a form";
  return name + " is not an event lsc/ui delivers";
}

// What the membrane holds.
//
// Each mounted node's record, by id and by node: its tag ("" for text),
// what it listens for, its controlled value, its layer, its image.
const $mById = $mMap();
const $mByNode = new $WeakMapCtor();
let $mMounted = false;
// Whether a list has mounted since the page loaded: set at the first
// mount, and never cleared, as a reset clears `$mMounted`.
let $mEverMounted = false;
let $mListening = false;
let $mRenders = 0;
// The placed records of the layers a list opens, which wait for the list's
// render to count (`$mWait`, while its patches apply), and the one that gets
// them: the list's own open (`$mWaitOpen`).
let $mWait = null;
let $mWaitOpen = null;
let $mImageTokens = 0;
// What the user did, waiting to be taken, in order.
const $mQueue = $mMap();
let $mHead = 0;
let $mTail = 0;
// The hints whose ask to open went to the view and is not over.
let $mAsked = [];
// Called, if set (U4), when a record is queued.
let $domWake = null;
// Whether the last record past the cap was dropped.
let $mDropping = false;
// Whether a patch list is being applied.
let $mApplying = false;

// The nodes with a body-only (`Page+`) key binding, by id.
const $mPages = $mMap();
function $mInfo(node) {
  const info = $apply($weakMapGetFn, $mByNode, [node]);
  return info === undefined ? null : info;
}

function $mAdopt(id, node, tag) {
  const info = {
    __proto__: null,
    id,
    node,
    tag,
    events: null,
    keys: null,
    // The `ui.onAnimationEnd` being waited on: its name and whether it was sent.
    anim: null,
    ctl: null,
    layer: null,
    open: false,
    want: null,
    token: 0,
    blob: null,
    // The paint's path an image shows as it is, until it fails.
    native: null,
    dead: false,
    // A popover's `ui.anchor`, `ui.popupOf` or `ui.hintFor` id, which of
    // them, and its alignment and gap.
    anchor: "",
    popup: false,
    hint: false,
    end: false,
    gap: 0,
    // Whether it is centred on its anchor, and prefers the anchor's top
    // side to its bottom.
    center: false,
    top: false,
    // The side it prefers (`top`, `bottom`, `left`, `right`) and, for a
    // hint, the show delay in ms, how the view controls it (`open` or `shut`:
    // the model's; `dopen`: open at first; "": the membrane's alone), and
    // whether its `dopen` has had its one chance to show, and the queue place
    // its last open ask took.
    side: "bottom",
    // The element whose box bounds its placement (`boundary:`), "" for the
    // window, the optional split placement target (`place_at:`) for `popupOf`,
    // and the side it was last placed on, "" while it is closed.
    bound: "",
    at: "",
    placedAs: "",
    delay: 300,
    hintCtl: "",
    hintInit: false,
    hintAskAt: 0,
    // Its `ui.drag`, while it has one (jsgen-runtime-drag.js's `$gListen`).
    drag: null,
    // Its `ui.onVisible` observation (`$vListen`), and whether it is a
    // `ui.scrollRoot`.
    vis: null,
    scrollRoot: false,
  };
  if ($mHas($mControls, tag)) {
    info.ctl = {
      __proto__: null,
      // `null` until the first `value` patch, so that one always applies:
      // a select whose model is "" shows none of its options.
      known: null,
      // The text as the page last showed it to the membrane.
      seen: "",
      // The text the next record's edit starts from: the last record's,
      // or the last written. An edit no record carried (the app listens
      // for `change` only) is part of the next record's.
      base: "",
      knownChecked: "false",
      composing: false,
      held: null,
      caret: -1,
      seq: 0,
    };
  }
  if (tag === "dialog") info.layer = $mLayerOf("dialog");
  $mPut($mById, id, info);
  $apply($weakMapSetFn, $mByNode, [node, info]);
  return info;
}

// Queues one record. `before` is the text an input or change record's
// edit was made to, kept for replay and never handed out. `sel`, on an input
// record of a text field with a selection API, is the caret runtime's
// (`$cRun.sel`).
function $mEnqueue(type, info, value, checked, key, mods, seq, before, sel) {
  // U4: at most 1,024 wait,
  // but a text field's edits, which a reset replays in order; at 16,384
  // the app is broken, not slow.
  if ($domState === 3) return;
  const waiting = $mTail - $mHead;
  if (waiting >= 16384) {
    $domFail("lsc: 16,384 records of what the user did wait, and the app takes none: the root failed");
    return;
  }
  const edit = info.ctl !== null && (type === "input" || type === "change") && $mIsText(info);
  if (waiting >= 1024 && !edit) {
    if (!$mDropping) $domConsoleLine("lsc: 1,024 records of what the user did wait, so the membrane drops a " + type + " and each one after it until the app takes some");
    $mDropping = true;
    return;
  }
  $mDropping = false;
  $mPut($mQueue, $mTail, {
    __proto__: null,
    type,
    id: info.id,
    value,
    checked,
    key,
    shift: mods !== null && mods.shift,
    alt: mods !== null && mods.alt,
    ctrl: mods !== null && mods.ctrl,
    meta: mods !== null && mods.meta,
    seq,
    render: $mRenders,
    before,
    sel: sel || null,
    info,
    at: $pageNowMs(),
  });
  $mTail++;
  if (typeof $domWake === "function") {
    try {
      $domWake();
    } catch (e) {
      // The wake is U4's; a record waits whether or not it ran.
    }
  }
}

// An ask the app took on an earlier call and left the hint shut is over: the
// view's open after it is the view's own, not the user's. Hints that are
// gone, or whose ask is over, leave the list.
function $mAskSweep() {
  if ($mAsked.length === 0) return;
  const keep = [];
  for (let i = 0; i < $mAsked.length; i++) {
    const h = $mAsked[i];
    if (h.dead || h.hintAsked !== true) continue;
    if (h.hintAskAt < $mHead && h.hintCtl === "shut") h.hintAsked = false;
    else keep.push(h);
  }
  $mAsked = keep;
}
// The next record of what the user did, or `null`. Taking an input
// record, or a blur, tells the membrane the app now knows the text it
// carries. A
// record from a node removed since goes with its node: its id may be
// another node's now, whose message it must not deliver.
function $domTake() {
  let e = null;
  while (e === null && $mHead !== $mTail) {
    e = $mGet($mQueue, $mHead);
    $mDrop($mQueue, $mHead);
    $mHead++;
    if (e.info.dead) e = null;
  }
  if (e === null) return null;
  const info = e.info;
  if (info.ctl !== null && (e.type === "input" || e.type === "change")) {
    if ($mIsBox(info)) info.ctl.knownChecked = e.checked ? "true" : "false";
    else info.ctl.known = e.value;
  } else if (info.ctl !== null && e.type === "blur" && !$mIsBox(info)) info.ctl.known = e.value;
  return $mFreeze({
    __proto__: null,
    type: e.type,
    id: e.id,
    value: e.value,
    checked: e.checked,
    key: e.key,
    shift: e.shift,
    alt: e.alt,
    ctrl: e.ctrl,
    meta: e.meta,
    seq: e.seq,
    render: e.render,
    sel: e.sel && $mFreeze(e.sel),
  });
}

// Controls.
function $mInputType(info) {
  return info.tag === "input" ? $apply($mInType, info.node, []) : "";
}
function $mIsBox(info) {
  const t = $mInputType(info);
  return t === "checkbox" || t === "radio";
}
// The input types whose value mount carries from the server's first paint
// into the app (j1 item 2): the text fields, and the typed fields a user
// fills the same way (a date, a time, a month, a number).
// Not a range or a color, which show a value with no value attribute (50,
// black), so one the user never touched would read as typed into. Never
// `password`, `hidden`, `file` or a box: a password never moves into the
// app's loop, as a credential autocomplete never does (`$mMount`).
const $mCarried = $mNames("text search email url tel date month time datetime-local number");
function $mCarriesType(t) {
  return typeof t === "string" && $mHas($mCarried, t);
}
// `kind`, a textarea or an input type, is a text field's.
function $mTextKind(kind) {
  return kind === "textarea" || kind === "text" || kind === "search" || kind === "email" || kind === "url" || kind === "tel";
}
// What field `el` (of `kind`) shows when no one has typed into it: its
// default, as the browser cleans it for a date, a time or a number
// (`2026-11-30T09:30:00` shows as `2026-11-30T09:30`, `+1` as nothing), read
// from a detached input of the same type, so a default the server wrote
// in another form never reads as typed into.
function $mShownDefault(el, area, kind) {
  const d = $apply(area ? $mAreaDefault : $mInDefault, el, []);
  if (area || $mTextKind(kind) || d === "") return d;
  const probe = $apply($mCreateEl, $domDocument, ["input"]);
  $apply($domSetAttribute, probe, ["type", kind]);
  $apply($mInSetValue, probe, [d]);
  return $apply($mInValue, probe, []);
}
// A text field: its value is text the user edits.
function $mIsText(info) {
  if (info.tag === "textarea") return true;
  const t = $mInputType(info);
  return t === "text" || t === "search" || t === "email" || t === "url" || t === "tel";
}
function $mValueOf(info) {
  const n = info.node;
  if (info.tag === "textarea") return $apply($mAreaValue, n, []);
  if (info.tag === "select") return $apply($mSelValue, n, []);
  return $apply($mInValue, n, []);
}
function $mWrite(info, v) {
  const n = info.node;
  if (info.tag === "textarea") $apply($mAreaSetValue, n, [v]);
  else if (info.tag === "select") $apply($mSelSetValue, n, [v]);
  else $apply($mInSetValue, n, [v]);
}
function $mCheckedOf(info) {
  return info.tag === "input" && $apply($mInChecked, info.node, []);
}
function $mActiveEl() {
  return $apply($mActive, $domDocument, []);
}
function $mSelect(info, from, to) {
  if ($mActiveEl() !== info.node) return;
  try {
    $apply(info.tag === "textarea" ? $mAreaRange : $mInRange, info.node, [from, to]);
  } catch (e) {
    // A field with no selection API (email, time, number or a date) keeps its own.
  }
}

// The common prefix and suffix of `x` and `y`, in `$mP` and `$mS`, never
// splitting a surrogate pair.
let $mP = 0;
let $mS = 0;
function $mCommon(x, y) {
  const most = x.length < y.length ? x.length : y.length;
  let p = 0;
  while (p < most && $mCodeAt(x, p) === $mCodeAt(y, p)) p++;
  if (p > 0 && ($mCodeAt(x, p - 1) & 0xfc00) === 0xd800) p--;
  let s = 0;
  while (s < most - p && $mCodeAt(x, x.length - 1 - s) === $mCodeAt(y, y.length - 1 - s)) s++;
  if (s > 0 && ($mCodeAt(x, x.length - s) & 0xfc00) === 0xdc00) s--;
  $mP = p;
  $mS = s;
}
// Where position `at` of `b` lands in `c`, given their common prefix `p`
// and suffix `s`.
function $mMapAt(at, b, c, p, s) {
  if (at <= p) return at;
  if (at >= b.length - s) return at + c.length - b.length;
  return c.length - s;
}

// The edit that turned `b` into `a`, made to `cur` instead: the new text,
// with the caret after the edit in `$mAt`. `sel`, a record's selection in
// `a` (`$cRun.sel`'s), moves with it into the new text (`$cRun.move`;
// the caret design's Q2 item 2).
let $mAt = 0;
function $mRebase(b, a, cur, sel) {
  $mCommon(b, a);
  const p = $mP;
  const s = $mS;
  $mCommon(b, cur);
  const from = $mMapAt(p, b, cur, $mP, $mS);
  let to = $mMapAt(b.length - s, b, cur, $mP, $mS);
  if (to < from) to = from;
  const typed = $mCut(a, p, a.length - s);
  $mAt = from + typed.length;
  if (sel) $cRun.move(sel, p, a.length - s, from);
  return $mCut(cur, 0, from) + typed + $mCut(cur, to);
}
// Match the single-email (and url) value setter before tracking a model baseline:
// remove CR/LF, then trim ASCII whitespace. This is not email validation.
// The membrane does not allow the multiple attribute.
function $mEmailValue(value) {
  let out = "";
  let start = 0;
  for (let i = 0; i < value.length; i++) {
    const k = $mCodeAt(value, i);
    if (k === 10 || k === 13) {
      out += $mCut(value, start, i);
      start = i + 1;
    }
  }
  out += $mCut(value, start);
  let from = 0;
  let to = out.length;
  const space = (k) => k === 9 || k === 12 || k === 32;
  while (from < to && space($mCodeAt(out, from))) from++;
  while (to > from && space($mCodeAt(out, to - 1))) to--;
  return $mCut(out, from, to);
}

// The `value` patch (j1 item 5). During an IME composition the text is held
// in `held`, not written: `$mOnInput` makes the composition's own edits to
// it, and `$mOnComposition` writes it when the composition ends.
function $mSetValue(info, v) {
  // A url field's value setter trims as a single email's does.
  const t = $mInputType(info);
  const email = t === "email" || t === "url";
  if (email) v = $mEmailValue(v);
  const c = info.ctl;
  if (v === c.known) {
    // A value the page set with no event (a script's `.value =`, a form
    // reset) is not the model's: the render writes the model's again, once:
    // a value the field cleans (a colour in capitals) is then what `seen`
    // holds. What typing or a composition left stands: `seen` is the last
    // event's.
    if (!c.composing && c.held === null && $mValueOf(info) !== c.seen) {
      c.base = v;
      $mWrite(info, v);
      c.seen = $mValueOf(info);
    }
    return;
  }
  const dom = $mValueOf(info);
  const old = c.held !== null ? c.held : dom;
  let cur = v;
  let caret = -1;
  for (let k = $mHead; k < $mTail; k++) {
    const e = $mGet($mQueue, k);
    if (e.info !== info || (e.type !== "input" && e.type !== "change")) continue;
    if (!$mIsText(info)) {
      // A choice: the user's latest one stands.
      cur = e.value;
      continue;
    }
    const b = e.before;
    e.before = cur;
    cur = $mRebase(b, e.value, cur, e.sel);
    if (email) cur = $mEmailValue(cur);
    e.value = cur;
    caret = $mAt;
  }
  const mark = cur;
  if ($mIsText(info) && old !== c.base && $mListens(info, "change")) {
    // Typing no record carries yet, which the next `change` will.
    cur = $mRebase(c.base, old, cur);
    if (email) cur = $mEmailValue(cur);
    caret = $mAt;
  }
  c.known = v;
  c.base = mark;
  if (caret < 0) {
    $mCommon(old, cur);
    caret = $mP;
  }
  if (c.composing) {
    c.held = cur === dom ? null : cur;
    c.caret = caret;
    c.seen = dom;
    return;
  }
  c.seen = cur;
  if (cur === dom) return;
  $mWrite(info, cur);
  if ($mIsText(info)) $mSelect(info, caret, caret);
}

// The `checked` patch: the same, for a box's checked state.
// U4: whether a record of a radio of `info`'s group (by name,
// in its form or the root), or of `info`, still waits.
function $mGroupWaits(info) {
  const name = $apply($domGetAttribute, info.node, ["name"]);
  const form = $apply($mClosest, info.node, ["form"]);
  for (let k = $mHead; k < $mTail; k++) {
    const e = $mGet($mQueue, k);
    if (e === undefined || e.info.dead || (e.type !== "change" && e.type !== "input")) continue;
    if (e.info === info) return true;
    if (name === null || $mInputType(e.info) !== "radio") continue;
    if ($apply($domGetAttribute, e.info.node, ["name"]) === name && $apply($mClosest, e.info.node, ["form"]) === form) {
      return true;
    }
  }
  return false;
}
function $mSetChecked(info, v) {
  const c = info.ctl;
  // The browser unchecks a group's other radios with no event, so a radio
  // whose group has no waiting record shows the model, whatever the
  // membrane last knew: a rejected click on B checks A again.
  if ($mInputType(info) === "radio" && !$mGroupWaits(info)) {
    c.knownChecked = v;
    const want = v === "true";
    if ($mCheckedOf(info) !== want) $apply($mInSetChecked, info.node, [want]);
    return;
  }
  if (v === c.knownChecked) return;
  c.knownChecked = v;
  let want = v === "true";
  for (let k = $mHead; k < $mTail; k++) {
    const e = $mGet($mQueue, k);
    if (e.info === info && (e.type === "change" || e.type === "input")) want = e.checked;
  }
  if ($mCheckedOf(info) !== want) $apply($mInSetChecked, info.node, [want]);
}

// The `indeterminate` patch: a checkbox's dash, a property with no
// attribute. A click clears it, so it is compared with the element's own,
// never with what was last sent: a model that still says true after a click
// the app took sets it again. A click whose record still waits is the app's
// to answer first, as with `checked`.
function $mSetIndeterminate(info, v) {
  for (let k = $mHead; k < $mTail; k++) {
    const e = $mGet($mQueue, k);
    if (e !== undefined && e.info === info && (e.type === "change" || e.type === "input")) return;
  }
  const want = v === "true";
  if ($apply($mInIndet, info.node, []) !== want) $apply($mInSetIndet, info.node, [want]);
}

// Layers (j1 item 6; U5). A layer is a
// dialog (opened as a modal), a popover or a sheet. One the view opens
// (a `ui.open`, so it gets layer ops) is owned: while closed it is held
// at `display: none` and `transition-property: none`, both `!important`,
// which no page style can show. The open ones are a stack,
// oldest first: Escape closes the newest one no modal blocks.
function $mLayerOf(kind) {
  return {
    __proto__: null,
    kind,
    modal: kind === "dialog",
    open: false,
    // Where focus goes back on close, and where it was when it opened.
    back: null,
    prior: null,
    owned: false,
    held: false,
    locked: false,
    // Whether `$mPlace` set its inline placement.
    placed: false,
    // In the flow, never the top layer.
    flow: false,
    // A manual popover (`ui.popover(manual: true)`): in the top layer, but
    // only the view opens and closes it, or a layer or `details` element
    // that holds it closing. Focus does not move into it, and goes back to
    // its opener only when it closes with focus inside it. No Escape, press
    // outside or focus leaving closes it by itself.
    manual: false,
    // A sheet's frame children it made inert, each with its own state.
    lent: null,
    // A page sheet (`ui.sheet(page: true)`): its frame is
    // the whole page. While open it is `aria-modal`, a manual popover in the
    // top layer, the scroll is locked and the elements beside its path up
    // to `body`'s children are lent `inert`.
    page: false,
    // `lock`, a contained sheet's `ui.sheet(lock_scroll: true)`, which
    // holds the modal scroll lock (`$mLock`) while it is open and nothing
    // else of a modal, is set by the page sheet runtime (`$qRun.sheet`);
    // unset is false.
  };
}
const $mStack = $mList();
// The control the last press or key in the root was on.
let $mLastControl = null;
// The element the last press in the root began on, and whether it began
// outside that element's box (a modal's backdrop).
let $mDown = null;
let $mDownOut = false;
// Whether a press is down: focus that it moves to a popover's anchor
// leaves the popover to the click.
let $mPressing = false;
let $mLocks = 0;
let $mPlacing = false;
// A sheet's lent frame children: element to its own `inert`.
const $mLentBy = new $WeakMapCtor();
// Tab skips an element with `tabindex="-1"`, as a roving tab list's
// inactive tabs are, and a hidden input.
const $mTabbable =
  'a[href]:not([tabindex="-1"]), button:not([disabled]):not([tabindex="-1"]), ' +
  'input:not([disabled]):not([type="hidden"]):not([tabindex="-1"]), select:not([disabled]):not([tabindex="-1"]), ' +
  'textarea:not([disabled]):not([tabindex="-1"]), summary:not([tabindex="-1"]), [tabindex="0"]';
const $mControlSel = 'a[href], button, input, select, textarea, summary, [tabindex="0"]';
// Whether the engine places a popover by its anchor in CSS, all of it.
const $mAnchorCss = (() => {
  try {
    const css = globalThis.CSS;
    const supports = css !== null && typeof css === "object" ? css.supports : undefined;
    if (typeof supports !== "function") return false;
    const has = (p, v) => $apply(supports, css, [p, v]) === true;
    return (
      has("anchor-name", "--a") &&
      has("position-anchor", "--a") &&
      has("position-area", "block-end span-inline-end") &&
      has("position-try-fallbacks", "flip-block")
    );
  } catch (e) {
    return false;
  }
})();

// Whether the focus is in the root, on the body or nowhere, so that the
// view may move it: never from the page's own field.
function $mFocusFree() {
  const at = $mActiveEl();
  return at === null || at === $mBodyEl() || $mInside($domRoot, at);
}
function $mFocusOn(node, still) {
  // Focus the membrane moves shows no hint.
  const quiet = $mHintQuiet;
  $mHintQuiet = true;
  try {
    $apply($mFocus, node, still ? [{ __proto__: null, preventScroll: true }] : []);
  } catch (e) {
    // An element that cannot take focus keeps it where it is.
  } finally {
    $mHintQuiet = quiet;
  }
}
// Focus back from the browser's focusing steps, closing no popover.
let $mRefocusing = false;
function $mRefocus(node, still) {
  $mRefocusing = true;
  try {
    $mFocusOn(node, still);
  } finally {
    $mRefocusing = false;
  }
}
function $mInside(outer, node) {
  return outer !== null && node !== null && $apply($mContains, outer, [node]);
}
function $mBodyEl() {
  return $apply($mBody, $domDocument, []);
}
function $mStackAt(i) {
  return $mGet($mStack.m, i);
}
// Takes `info` off the stack, if it is on it.
function $mPull(info) {
  let j = 0;
  const n = $mStack.n;
  for (let i = 0; i < n; i++) {
    const x = $mStackAt(i);
    if (x === info) continue;
    $mPut($mStack.m, j, x);
    j++;
  }
  for (let i = j; i < n; i++) $mDrop($mStack.m, i);
  $mStack.n = j;
}
// The newest open layer that no open modal blocks: one outside the newest
// open modal is inert under it, whichever opened first. A manual popover
// is never it: Escape and Tab pass it by.
function $mTop() {
  let modal = null;
  for (let i = $mStack.n - 1; i >= 0 && modal === null; i--) {
    const x = $mStackAt(i);
    if (x.layer.modal) modal = x;
  }
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x.layer.manual) continue;
    if (modal === null || $mInside(modal.node, x.node)) return x;
  }
  return null;
}
// Whether `el` is unavailable for user activation (inert, hidden, or disabled,
// including under an inert or hidden ancestor or a disabled fieldset).
function $mOff(el) {
  return $apply($mClosest, el, ["[inert], [hidden]"]) !== null || $apply($mMatches, el, [":disabled"]);
}
// Whether a press in the root's view may close a layer: `el` is a tabbable
// element of `node` that the page draws.
function $mDrawn(el) {
  return !$mOff(el) && $mVisible(el);
}
// Whether the page draws `el`: no `display: none` and no `visibility:
// hidden` on it or around it. Opacity is the page's look: an entry
// animation starts at 0. Without `checkVisibility` (Safari before 17.4), the
// same from what it reads: no box means `display: none` on it or around it
// (or `display: contents`, which `checkVisibility` counts as not drawn too),
// and `visibility` is inherited, so its own computed value covers its
// ancestors' `hidden` and `collapse`.
function $mVisible(el) {
  if ($mCheckVis !== null) return $apply($mCheckVis, el, [{ __proto__: null, visibilityProperty: true }]) === true;
  return (
    $apply($mBoxCount, $apply($mBoxes, el, []), []) > 0 &&
    $apply($mGetProp, $apply($mComputed, $mGlobal, [el]), ["visibility"]) === "visible"
  );
}
function $mTabbables(node) {
  const all = $apply($mQueryAll, node, [$mTabbable]);
  const n = $apply($domListLength, all, []);
  const out = $mList();
  for (let i = 0; i < n; i++) {
    const el = $apply($domListItem, all, [i]);
    if ($mDrawn(el)) $mAdd(out, el);
  }
  return out;
}
// Focus into a layer that opened, if it is not inside it already: its
// first `autofocus` element, else the first of its tabbable elements that
// takes focus, else the layer itself.
function $mFirstFocus(node, still) {
  if ($mInside(node, $mActiveEl())) return;
  const auto = $apply($mQuery, node, ["[autofocus]"]);
  if (auto !== null) {
    $mFocusOn(auto, still);
    if ($mActiveEl() === auto) return;
  }
  const all = $mTabbables(node);
  for (let i = 0; i < all.n; i++) {
    const el = $mGet(all.m, i);
    $mFocusOn(el, still);
    if ($mActiveEl() === el) return;
  }
  $mFocusOn(node, still);
}
// Where focus goes back to when a layer opened with focus on `active`:
// the control the last press or key landed on, if `active` holds it
// (Safari leaves focus where it was, or on a focusable ancestor, which
// may be a layer), else `active`.
function $mOpener(active) {
  const c = $mLastControl;
  if (c !== null && $apply($mConnected, c, []) && (active === null || $mInside(active, c))) return c;
  return active;
}
// Focus back to the opener, if focus was in the layer or nowhere when it
// closed (`was`), or is there now, or is where the browser gives it back
// to, the element that had it when the layer opened. An opener the page
// no longer draws or that cannot take focus (a menu button a breakpoint
// hid while a sheet was open; one removed, or now disabled or inert)
// gives way, without scrolling, to the layer's `ui.returnFocusTo` element
// if that is in the page, drawn and takes focus, else to the nearest
// drawn ancestor of the opener that takes focus; else focus stays where
// the browser put it. The membrane never moves it to the body.
function $mGiveBack(info, was) {
  const L = info.layer;
  const back = L.back;
  const prior = L.prior;
  L.back = L.prior = null;
  if (back === null) return;
  const a = $mActiveEl();
  // A manual popover, which took no focus, gives it back only from inside it.
  if (!(was || $mInside(info.node, a) || (!L.manual && (a === null || a === $mBodyEl() || a === prior)))) return;
  const live = $apply($mConnected, back, []);
  if (live && $mTakesFocus(back, false)) return;
  // `returnTo` is unset (undefined) on an element that never had one.
  const to = info.returnTo ? $apply($domById, $domDocument, [$mPrefix + info.returnTo]) : null;
  if (to !== null && $mInside($domRoot, to) && !$mInside(info.node, to) && $mTakesFocus(to, true)) return;
  if (!live || !$mInside($domRoot, back)) return;
  // An element that takes no focus keeps it where it is.
  for (let el = $apply($mParent, back, []); el !== null; el = el === $domRoot ? null : $apply($mParent, el, [])) {
    if ($mTakesFocus(el, true)) return;
  }
}
// Focus on `el` if the page draws it and it is usable; whether it took it.
function $mTakesFocus(el, still) {
  if (!$mDrawn(el)) return false;
  $mFocusOn(el, still);
  return $mActiveEl() === el;
}
// Whether the Popover API shows popover `info`: not a flow one.
function $mNative(info) {
  return $mPopoverApi && !info.layer.flow;
}
function $mPopoverOpen(info) {
  try {
    return $apply($mMatches, info.node, [":popover-open"]);
  } catch (e) {
    return false;
  }
}
// Whether the page shows `info`'s layer open. A sheet, a flow popover and a
// popover without the Popover API are the membrane's.
function $mShownOpen(info) {
  const L = info.layer;
  if ($mOwnsHidden(info)) return L.open;
  return L.modal ? $apply($mDialogOpen, info.node, []) : $mPopoverOpen(info);
}
// Whether the membrane shows and hides `info` with `hidden`: a sheet, a
// popover without the Popover API and a flow one.
function $mOwnsHidden(info) {
  return info.layer.kind === "sheet" || (info.layer.kind === "popover" && !$mNative(info));
}
function $mHold(info) {
  const L = info.layer;
  const n = info.node;
  if ($mOwnsHidden(info)) $apply($domSetAttribute, n, ["hidden", ""]);
  if (!L.owned) return;
  const st = $apply($mStyle, n, []);
  $apply($mSetProp, st, ["display", "none", "important"]);
  // `transition-property` alone: a view may set a transition's timings,
  // and these keep them.
  $apply($mSetProp, st, ["transition-property", "none", "important"]);
  L.held = true;
}
function $mUnhold(info) {
  if ($mOwnsHidden(info) && !info.hidden) $apply($mRemoveAttr, info.node, ["hidden"]);
  $mFree(info);
}
// Takes the style hold off: the layer shows as the page's style says.
function $mFree(info) {
  const L = info.layer;
  if (!L.held) return;
  const st = $apply($mStyle, info.node, []);
  $apply($mRemoveProp, st, ["display"]);
  $apply($mRemoveProp, st, ["transition-property"]);
  L.held = false;
}
// The scroll lock while a modal is open: the document
// element's `overflow`, and its `scrollbar-gutter` where the page shows a
// vertical scrollbar, so that the page keeps its width.
function $mProp(st, name) {
  return [$apply($mGetProp, st, [name]), $apply($mGetPriority, st, [name])];
}
function $mPutBack(st, name, was) {
  if (was[0] === "") $apply($mRemoveProp, st, [name]);
  else $apply($mSetProp, st, [name, was[0], was[1]]);
}
function $mLock() {
  $mLocks++;
  if ($mLocks > 1) return;
  // Item 5: counted over the page's islands, so another's lock keeps
  // what the first found.
  const rec = $islandsShared();
  rec.locks = $islandsCount(rec.locks) + 1;
  if (rec.locks > 1) return;
  const el = $apply($mDocEl, $domDocument, []);
  const st = $apply($mStyle, el, []);
  // A page that keeps its own gutter (`stable`, `stable both-edges`) keeps it.
  const own = $mComputed === null ? "auto" : $apply($mGetProp, $apply($mComputed, $mGlobal, [el]), ["scrollbar-gutter"]);
  const bar = own === "auto" && $apply($mInnerWidth, $mGlobal, []) > $apply($mClientWidth, el, []);
  rec.was = { __proto__: null, overflow: $mProp(st, "overflow"), gutter: $mProp(st, "scrollbar-gutter"), bar };
  if (bar) $apply($mSetProp, st, ["scrollbar-gutter", "stable", "important"]);
  $apply($mSetProp, st, ["overflow", "hidden", "important"]);
}
function $mUnlock() {
  $mLocks--;
  if ($mLocks > 0) return;
  const rec = $islandsShared();
  const locks = $islandsCount(rec.locks);
  rec.locks = locks > 0 ? locks - 1 : 0;
  if (rec.locks > 0) return;
  const was = $islandsWas(rec.was);
  rec.was = null;
  if (was === null) return;
  const st = $apply($mStyle, $apply($mDocEl, $domDocument, []), []);
  $mPutBack(st, "overflow", was.overflow);
  if (was.bar) $mPutBack(st, "scrollbar-gutter", was.gutter);
}
// A sheet's frame (its parent): its other element children are inert
// while it is open, each given back its own state after.
function $mLend(info) {
  const n = info.node;
  const frame = $apply($mParent, n, []);
  if (frame === null) return;
  const L = info.layer;
  if (L.lent === null) L.lent = $mList();
  for (let c = $apply($mFirstEl, frame, []); c !== null; c = $apply($mNextEl, c, [])) {
    if (c === n || $apply($weakMapGetFn, $mLentBy, [c]) !== undefined) continue;
    $apply($weakMapSetFn, $mLentBy, [c, { __proto__: null, had: $apply($mHasAttr, c, ["inert"]) }]);
    $apply($domSetAttribute, c, ["inert", ""]);
    $mAdd(L.lent, c);
  }
}
function $mReturnLent(info) {
  const L = info.layer;
  if (L.lent === null) return;
  for (let i = 0; i < L.lent.n; i++) {
    const c = $mGet(L.lent.m, i);
    const lent = $apply($weakMapGetFn, $mLentBy, [c]);
    $apply($mWeakDelete, $mLentBy, [c]);
    if (lent !== undefined && !lent.had) $apply($mRemoveAttr, c, ["inert"]);
  }
  L.lent = null;
}
// Places an open popover by its `ui.anchor` or `ui.popupOf`: through
// CSS where the engine can, else measured, and a flow one
// always measured, in its containing block. One whose anchor is not in the
// view closes: during a list the list's result names the close, and after
// a resize or a scroll its records go.
// The element in the view that `id` (or `info.anchor`) names, or null.
function $mAnchorEl(info, id = info.anchor) {
  if (id === "") return null;
  const a = $apply($domById, $domDocument, [$mPrefix + id]);
  return a !== null && a !== info.node && $mInside($domRoot, a) ? a : null;
}
function $mPlace(info) {
  if (info.anchor === "" || !info.layer.open) return;
  const f = $mAnchorEl(info);
  if (f === null && info.hint) {
    $hRun.hideNow();
    $hRun.lost(info);
    return;
  }
  const a = f === null ? null : info.at !== "" ? $mAnchorEl(info, info.at) : f;
  if (a === null) {
    // It points at nothing. During a list that is the view's doing, so the
    // list's result says so, and no record goes (one would make a model
    // that ignores closes render again and again).
    if ($mInPatch) {
      $mShut(info, false, false);
      $mNoteProblem("a popover's anchor \"" + (f === null ? info.anchor : info.at) + "\" is not in the view, so it closed");
    } else $mShut(info, false, true);
    return;
  }
  // Without the Popover API one opens in place, unplaced; a
  // flow one is placed, `absolute`, and always measured.
  const flow = info.layer.flow;
  if ((!$mPopoverApi && !flow) || $mComputed === null) return;
  const n = info.node;
  const st = $apply($mStyle, n, []);
  // A top-layer one is measured where it would sit unplaced, each time, as
  // before; a flow one where it sits.
  if (!info.layer.placed || !flow) $apply($mSetProp, st, ["inset", "auto", "important"]);
  info.layer.placed = true;
  // A resize or a scroll places it again: measured, and on the CSS path
  // too, whose span follows its direction, which a media query can change.
  if (!$mPlacing) {
    $mPlacing = true;
    $islandListen($mGlobal, "resize", $mPlaceAll);
    // `scroll` does not bubble from a nested scroll container.
    $islandListen($mGlobal, "scroll", $mPlaceAll, true);
  }
  const cs = $apply($mComputed, $mGlobal, [n]);
  const num = (c, q) => {
    const v = $apply($mGetProp, c, [q]);
    return $Number($mCut(v, 0, v.length - 2)) || 0;
  };
  // Its start and end are its own direction's, on both paths.
  const rtl = $apply($mGetProp, cs, ["direction"]) === "rtl";
  // Through CSS where the engine can, for a popover below its anchor at
  // an edge: `flip-block` flips it, and its span keeps it in the window.
  // A hint, and one above its anchor or centred on it, is measured, as
  // Radix's tooltip is: where a hint above its trigger had no room,
  // Chrome 155 slid it down over the trigger rather than taking the
  // `flip-block` fallback.
  const css = $mAnchorCss && !flow && !info.at && !info.bound && !info.hint && !info.top && !info.center && info.side !== "left" && info.side !== "right";
  // The gap above and below on the CSS path, so it holds when it flips.
  $apply($mSetProp, st, ["margin", css ? $String(info.gap) + "px 0px" : "0px", "important"]);
  if (css) {
    const name = "--" + $mPrefix + info.anchor;
    $apply($mSetProp, $apply($mStyle, a, []), ["anchor-name", name]);
    $apply($mSetProp, st, ["position-anchor", name, "important"]);
    // Not `important`, which would outrank the flip's. Its containing
    // block is the window, whose start and end are the page's: they swap
    // where its own direction is the other.
    const page = $apply($mGetProp, $apply($mComputed, $mGlobal, [$apply($mDocEl, $domDocument, [])]), ["direction"]);
    $apply($mSetProp, st, ["position-area", info.end !== (rtl !== (page === "rtl")) ? "block-end span-inline-start" : "block-end span-inline-end"]);
    $apply($mSetProp, st, ["position-try-fallbacks", "flip-block", "important"]);
    return;
  }
  // Its start edge, where it is measured, is the right one right to left.
  const right = rtl !== info.end;
  // Measured. A top-layer one is `fixed` to the window, at 1, and hangs by
  // its top and left. A flow one is `absolute` in its containing block,
  // measured where it sits: its box less its insets gives the
  // block's edges, whatever element makes the block, and the first box
  // around it the scale, its drawn width over its used one (unrounded),
  // as that box is the block or inside it with no transform between.
  let s = 1;
  if (flow) {
    $apply($mSetProp, st, ["position", "absolute", "important"]);
    // A box with no box of its own, or inline, whose `width` is not its
    // width, and one drawn with no width, is passed over.
    for (let box = $apply($mParent, n, []); box !== null; box = box === $domRoot ? null : $apply($mParent, box, [])) {
      const us = $apply($mComputed, $mGlobal, [box]);
      const d = $apply($mGetProp, us, ["display"]);
      if (d === "contents" || d === "inline") continue;
      let uw = num(us, "width");
      if ($apply($mGetProp, us, ["box-sizing"]) !== "border-box") {
        const b = num(us, "border-left-width") + num(us, "border-right-width");
        // A classic scrollbar's gutter, which `width` leaves out too.
        const gut = $apply($mOffsetWidth, box, []) - $apply($mClientWidth, box, []) - b;
        uw += b + num(us, "padding-left") + num(us, "padding-right") + (gut > 0.5 ? gut : 0);
      }
      const ur = $apply($mRect, box, []);
      const rw = $apply($mRectRight, ur, []) - $apply($mRectLeft, ur, []);
      if (uw > 0 && rw > 0) {
        s = rw / uw;
        break;
      }
    }
  }
  const px = (q) => num(cs, q) * s;
  const p = $apply($mRect, n, []);
  const pl = $apply($mRectLeft, p, []);
  const pt = $apply($mRectTop, p, []);
  const pr = $apply($mRectRight, p, []);
  const h = $apply($mRectBottom, p, []) - pt;
  // It flips against the window, and a flow one against the root's box
  // too, which clips it, unless it is in a layer in the top layer, which
  // escapes the root.
  let foot = $apply($mInnerHeight, $mGlobal, []);
  let head = 0;
  const top = (i) => i.layer !== null && i.layer.open && (i.layer.modal || (i.layer.kind === "popover" && $mNative(i)));
  if (flow && $mUp($apply($mParent, n, []), top) === null) {
    const R = $apply($mRect, $domRoot, []);
    const rb = $apply($mRectBottom, R, []);
    const rt = $apply($mRectTop, R, []);
    if (rb < foot) foot = rb;
    if (rt > head) head = rt;
  }
  // A boundary narrows the window to its box (`boundary:`): a flip and a
  // slide stay inside it.
  const vw = $apply($mClientWidth, $apply($mDocEl, $domDocument, []), []);
  let lo = 0;
  let hi = vw;
  const B = $mAnchorEl(info, info.bound);
  if (B !== null) {
    const br = $apply($mRect, B, []);
    const bb = $apply($mRectBottom, br, []);
    const bt = $apply($mRectTop, br, []);
    const bl = $apply($mRectLeft, br, []);
    const brr = $apply($mRectRight, br, []);
    if (bb < foot) foot = bb;
    if (bt > head) head = bt;
    if (bl > lo) lo = bl;
    if (brr < hi) hi = brr;
  }
  const r = $apply($mRect, a, []);
  const ra = $apply($mRectTop, r, []);
  const rz = $apply($mRectBottom, r, []);
  const rl = $apply($mRectLeft, r, []);
  const rr = $apply($mRectRight, r, []);
  const g = info.gap * s;
  // The room its margin box, the gap on both sides, leaves below the anchor
  // and above it; less than 0 where it has none. It goes on its own side,
  // and on the other where its own has no room and the other has, as on
  // the CSS path. A top-layer one also goes to the other side where
  // neither has room and the other has more, as Radix's `flip` does with
  // its best fit.
  const below = foot - (rz + g + h + g);
  const above = ra - g - h - g - head;
  const own = info.top ? above : below;
  const other = info.top ? below : above;
  const flips = own < 0 && (other >= 0 || (!flow && other > own));
  const up = info.top !== flips;
  const put = (q, v, other) => {
    $apply($mSetProp, st, [q, $String(v / s) + "px", "important"]);
    $apply($mSetProp, st, [other, "auto", "important"]);
  };
  if (!flow) {
    // A page rule's `position-area`, even one with `!important`, would
    // move a box placed by its insets against the anchor its
    // `showPopover` source gives it.
    $apply($mSetProp, st, ["position-area", "none", "important"]);
    // An open popover whose side or alignment moved it here from the CSS
    // path keeps no anchor or `flip-block` of that path, which would move
    // it from where it is measured.
    $apply($mRemoveProp, st, ["position-anchor"]);
    $apply($mRemoveProp, st, ["position-try-fallbacks"]);
    // A popover to the left or right of its anchor (`side: .left` or
    // `.right`, top layer only): the opposite side where its own has no room
    // for its box and the gap on both sides and the opposite has, or has
    // more; along the anchor it lines up by its alignment (its tops, its
    // bottoms or its middles), and slides to stay in the window, never past
    // the anchor's far edge, as the vertical ones do.
    if (info.side === "left" || info.side === "right") {
      const w = pr - pl;
      const roomLeft = rl - g - w - g - lo;
      const roomRight = hi - (rr + g + w + g);
      const ownRoom = info.side === "left" ? roomLeft : roomRight;
      const otherRoom = info.side === "left" ? roomRight : roomLeft;
      const turns = ownRoom < 0 && otherRoom > ownRoom;
      const toLeft = (info.side === "left") !== turns;
      let y = info.center ? (ra + rz - h) / 2 : info.end ? rz - h : ra;
      if (y > foot - $mPlacePad - h) y = foot - $mPlacePad - h;
      if (y < head + $mPlacePad) y = head + $mPlacePad;
      if (y < ra - h) y = ra - h;
      if (y > rz) y = rz;
      put("top", y, "bottom");
      put("left", toLeft ? rl - g - w : rr + g, "right");
      $mHintSide(info, toLeft ? "left" : "right");
      return;
    }
    $mHintSide(info, up ? "top" : "bottom");
    put("top", up ? ra - g - h : rz + g, "bottom");
    // It slides along the anchor to stay in the window, by the padding
    // (Radix's `shift`), but never past the anchor's far edge, so that it
    // stays beside an anchor partly out of the window (Radix's `sticky`
    // "partial"). The window's width leaves out a classic scrollbar.
    const w = pr - pl;
    let left = info.center ? (rl + rr - w) / 2 : right ? rr - w : rl;
    if (left > hi - $mPlacePad - w) left = hi - $mPlacePad - w;
    if (left < lo + $mPlacePad) left = lo + $mPlacePad;
    if (left < rl - w) left = rl - w;
    if (left > rr) left = rr;
    put("left", left, "right");
  } else {
    // It hangs by the edges it is aligned on, the others `auto`, so that a
    // width or a height it takes where it lands keeps them.
    $mHintSide(info, up ? "top" : "bottom");
    if (up) put("bottom", pt + h + px("bottom") - ra + g, "top");
    else put("top", rz + g - pt + px("top"), "bottom");
    if (info.center) put("left", (rl + rr - (pr - pl)) / 2 - pl + px("left"), "right");
    else if (right) put("right", pr + px("right") - rr, "left");
    else put("left", rl - pl + px("left"), "right");
  }
}
// The side a hint was placed on, after any flip, as its `data-side`, for
// an arrow to follow.
function $mHintSide(info, side) {
  if (info.hint || info.bound || info.at) $apply($domSetAttribute, info.node, ["data-side", side]);
  // `ui.onPlaced`: as it opens and each time its side changes.
  if (info.placedAs !== side) {
    info.placedAs = side;
    if ($mListens(info, "placed")) {
      if ($mWaitOpen === null) $mEnqueue("placed", info, side, false, "", null, 0, "");
      else $mWaitOpen.push([info, side]);
    }
  }
}
// The room a top-layer popover keeps from the window's edges as it slides:
// none, as Radix's `collisionPadding` defaults to, so that a tooltip sits
// where a design system's does.
const $mPlacePad = 0;
function $mPlaceAll() {
  try {
    for (let i = $mStack.n - 1; i >= 0; i--) {
      const x = $mStackAt(i);
      if (x !== undefined && x.anchor !== "") $mPlace(x);
    }
    if ($mHint !== null) $mPlace($mHint);
  } catch (e) {
    $domConsoleLine("lsc: the membrane could not place a popover: " + $errorText(e));
  }
}
// Hints (jsgen-runtime-hint.js, carried only by a page that calls `ui.hintFor`): the one shown, and whether the
// membrane moved focus; the rest of their state and code is in that file.
let $mHint = null;
// Whether focus moving now is the membrane's (giving it back to a menu's
// button, or into a layer), which shows no hint.
let $mHintQuiet = false;
// The hint runtime's entries, which it sets once it loads; null on a page whose code
// makes no `ui.hintFor`, which then refuses a hintfor attribute.
let $hRun = null;
// The page sheet runtime (jsgen-runtime-pagesheet.js), which
// a page carries only when it calls `ui.sheet`: its open, close, lends,
// `CloseWatcher`, press outside and focus. A layer is a page sheet only with it.
let $qRun = null;
let $pRun = null;
// The exit runtime (jsgen-runtime-exit.js), which a page carries only when
// it calls `ui.exitMotion` or `ui.onExited`: it sets this to its start of an
// exit and wraps the hold, the unhold, `$mShownOpen` and `$mEventProblem`.
let $xRun = null;
const $pMissing = "an accepting paste needs lsc's paste runtime (ui.onPasteOnly)";
const $hMissing = "a hint needs lsc's hint runtime, which a page carries only when its code calls ui.hintFor";
// What a layer does once open, whoever opened it. `free`: whether focus
// may move into it.
function $mOpened(info, active, free) {
  const L = info.layer;
  const n = info.node;
  L.open = true;
  L.seq = $islandsNext();
  L.prior = active;
  // A popup gives focus back to the active drawn element inside its owner,
  // else its owner itself.
  const a = $mFieldOf(info);
  L.back = a !== null ? ($mInside(a, active) && !$mInside(n, active) && $mDrawn(active) ? active : a) : info.popup ? null : $mOpener(active);
  $mPull(info);
  $mAdd($mStack, info);
  $islandsSync();
  if ((L.modal || L.page || L.lock) && !L.locked) {
    L.locked = true;
    $mLock();
  }
  if (L.page) $qRun.open(info);
  else if (L.kind === "sheet") $mLend(info);
  // A modal or a sheet makes a shown hint's trigger inert.
  if ($hRun !== null) $hRun.check();
  $mPlace(info);
  if (!L.open || L.manual) return;
  // So that focus can enter a popover or a sheet, one the browser opened
  // (a `popovertarget` button) too.
  if (!L.modal && !$apply($mHasAttr, n, ["tabindex"])) $apply($domSetAttribute, n, ["tabindex", "-1"]);
  if (!info.popup) {
    // Focus going in does not scroll: a placed one is in view, and a sheet
    // slides in from an edge, where it may be out of view as it opens.
    if (free) $mFirstFocus(n, L.placed || L.kind === "sheet");
    return;
  }
  // A popup's owner keeps focus, even from the browser's own focusing
  // steps for an `autofocus` element in it.
  if (L.back !== null && $mInside(n, $mActiveEl())) $mFocusOn(L.back);
}
// What a layer does once closed, whoever closed it. `was`: whether focus
// was in it or nowhere just before.
function $mClosed(info, was) {
  const L = info.layer;
  L.open = false;
  info.placedAs = "";
  $mHold(info);
  $mPull(info);
  $islandsSync();
  if (L.locked) {
    L.locked = false;
    $mUnlock();
  }
  if (L.page) $qRun.close(info);
  else if (L.kind === "sheet") $mReturnLent(info);
  // A `ui.anchor` or `ui.popupOf` that changed while it was open.
  $mPopoverKind(info);
  $mGiveBack(info, was);
  // A hint in it goes with it, in the same frame.
  if ($hRun !== null) $hRun.check();
}
// The records of a layer the page closed: a close, and a toggle.
function $mReport(info) {
  if ($mListens(info, "close")) $mEnqueue("close", info, "", false, "", null, 0, "");
  if ($mListens(info, "toggle")) $mEnqueue("toggle", info, "", false, "", null, 0, "");
}
// Closes each open layer inside `node` but `except`, the newest first: a
// layer that closes takes those it holds with it. Focus goes
// back once, from the outer layer; in a details element (`except` null)
// each layer gives it back.
function $mShutInside(node, except, byPage) {
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x !== undefined && x !== except && x.layer.open && $mInside(node, x.node)) $mShut(x, except === null, byPage);
  }
}
// Catches the membrane up with a layer the browser opened or closed by
// itself (light dismiss, a `popovertarget` button) whose `toggle` or
// `close` has not come yet: a dialog's `close` waits for the next frame.
// The record goes now, as the event would give it, so that an op in
// between cannot hide the user's act; the event then finds nothing
// changed.
function $mSyncLayer(info) {
  const L = info.layer;
  const open = $mShownOpen(info);
  if (open === L.open) return;
  if (open) {
    // The browser opened it (a `popovertarget` button): focus goes in, as
    // when the view opens it, so that leaving it closes it, and back.
    $mOpened(info, $mActiveEl(), $mFocusFree());
    if ($mListens(info, "toggle")) $mEnqueue("toggle", info, "", true, "", null, 0, "");
    return;
  }
  L.open = false;
  $mShutInside(info.node, info, true);
  $mClosed(info, false);
  $mReport(info);
}
// The invoker args for `showPopover`: its anchor, or the last drawn tabbable
// descendant of the anchor outside the popover itself and outside any open
// layer hosted inside the anchor. Passing a container holding focusable
// children as `source` makes forward Tab out of the popover resume at the
// container's first child (e.g. a search input inside its wrapper) instead of
// advancing outside the container, and makes backward Shift+Tab skip those
// children. Any inline descendant of the anchor still sits inside any outer
// popover holding the anchor, so nested popover chains stay intact.
function $mSource(info) {
  const a = $mAnchorEl(info);
  if (a === null) return [];
  let s = a;
  const all = $mTabbables(a);
  for (let i = 0; i < all.n; i++) {
    const el = $mGet(all.m, i);
    if (!$mInside(info.node, el) && !$mInOpenLayer(a, el)) s = el;
  }
  return [{ __proto__: null, source: s }];
}
function $mOpen(info) {
  const L = info.layer;
  const n = info.node;
  $mSyncLayer(info);
  if (L.open) return;
  const active = $mActiveEl();
  // U4: a layer's focus stays outside the root when it was
  // there. `showModal` moves focus itself, so then it does not run: the
  // dialog stays shut, reported as when the browser closes it.
  const free = $mFocusFree();
  if (L.modal && !free) {
    $mReport(info);
    return;
  }
  if (!L.modal && !L.manual && !$apply($mHasAttr, n, ["tabindex"])) $apply($domSetAttribute, n, ["tabindex", "-1"]);
  $mUnhold(info);
  try {
    if (L.modal) $apply($mShowModal, n, []);
    else if (L.page) $qRun.up(info);
    // Its anchor (or last drawn tabbable descendant outside the popover) is
    // its invoker, so a popover anchored in another is that one's child and
    // Tab leaves a container anchor cleanly. A press on the anchor still
    // light-dismisses it, at pointerup; that close's `toggle` comes after
    // the press's `click`, which the model reads first, so a menu button's
    // second click closes the menu once.
    else if (L.kind === "popover" && $mNative(info)) $apply($mShowPopover, n, $mSource(info));
  } catch (e) {
    // It did not open: no close of it is the user's.
    $mHold(info);
    throw e;
  }
  // A popover's `autofocus` child takes focus as it shows: back.
  if (!free && $mActiveEl() !== active) $mRefocus(active);
  $mWaitOpen = $mWait;
  $mOpened(info, active, free);
  $mWaitOpen = null;
}
// Closes an open layer, and those it holds first; whether it was open.
// `byPage`: the page asked (a key, a press, focus leaving), so each
// layer that closes gives its records; else the view did, and none does.
function $mShut(info, giveBack, byPage, drop) {
  // The browser gives focus back as a popover or a dialog closes: focus
  // the membrane moved, which shows no hint.
  const quiet = $mHintQuiet;
  $mHintQuiet = true;
  try {
    return $mShutNow(info, giveBack, byPage, drop);
  } finally {
    $mHintQuiet = quiet;
  }
}
function $mShutNow(info, giveBack, byPage, drop) {
  const L = info.layer;
  const n = info.node;
  // Clear `L.back` before `$mSyncLayer` too: if the browser already closed the
  // popover (light dismiss before `toggle`), `$mSyncLayer` runs `$mClosed` ->
  // `$mGiveBack` while focus is transiently on `document.body` during `focusout`.
  // Clear `L.prior` on a popup's view close (`!byPage`) too: a popup never took
  // focus on open, so focus still resting on an outside element (`L.prior`)
  // must not be stolen back to the popup's owner when the view closes it.
  if (!giveBack) L.back = null;
  if (info.popup && !byPage) L.prior = null;
  $mSyncLayer(info);
  if (!L.open) return false;
  $mShutInside(n, info, byPage);
  const active = $mActiveEl();
  // A manual popover gives focus back only from inside it: it took none.
  const was = giveBack && (L.manual ? $mInside(n, active) : active === null || active === $mBodyEl() || $mInside(n, active));
  L.open = false;
  if (drop) {
    L.owned = false;
    $apply($mRemoveAttr, n, ["popover"]);
  } else if (L.modal) $apply($mCloseDialog, n, []);
  // One playing its exit (`$xRun`) leaves the top layer as that ends.
  else if (L.kind === "popover" && $mNative(info) && !($xRun && $xRun(info))) $apply($mHidePopover, n, []);
  // Focus that left for elsewhere (a focusout) stays where it went.
  if (!giveBack) L.back = null;
  if (info.popup && !byPage) L.prior = null;
  $mClosed(info, was);
  if (byPage) $mReport(info);
  return true;
}
// Puts back each layer an `insertBefore` closed: a moved
// popover leaves the top layer, and a moved modal stays `open` but no
// longer modal, where `showModal` throws.
function $mOpenIn(node) {
  const out = $mList();
  for (let i = 0; i < $mStack.n; i++) {
    const x = $mStackAt(i);
    if (x.layer.open && (x.node === node || $mInside(node, x.node))) $mAdd(out, x);
  }
  return out;
}
// Closes `x` and each open layer it holds, the newest first, with no
// record, even of one the browser closed already as it left the page: a
// move put them where they cannot be open.
function $mDropOpen(x) {
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const y = $mStackAt(i);
    if (y !== undefined && y !== x && y.layer.open && $mInside(x.node, y.node)) $mDropOpen(y);
  }
  const L = x.layer;
  const n = x.node;
  if (!L.open) return;
  L.open = false;
  try {
    if (L.modal) {
      if ($apply($mDialogOpen, n, [])) $apply($mCloseDialog, n, []);
    } else if (L.kind === "popover" && $mNative(x) && $mPopoverOpen(x)) $apply($mHidePopover, n, []);
  } catch (e) {
    // Out of the page, it shows nothing either way.
  }
  $mClosed(x, false);
}
function $mMove(into, node, at) {
  const moved = $mOpenIn(node);
  const active = $mActiveEl();
  // Kept if the move takes it, or a layer shown again would take it from
  // the page.
  const kept = $mInside(node, active) || !$mFocusFree() ? active : null;
  if ($mMoveBefore !== null) {
    try {
      $apply($mMoveBefore, into, [node, at]);
      return;
    } catch (e) {
      // A move the engine cannot keep state through: insertBefore's.
    }
  }
  $apply($mInsert, into, [node, at]);
  for (let i = 0; i < moved.n; i++) {
    const x = $mGet(moved.m, i);
    const n = x.node;
    try {
      if (x.layer.modal) {
        if ($apply($mDialogOpen, n, []) && !$apply($mMatches, n, [":modal"])) $apply($mCloseDialog, n, []);
        $mUnhold(x);
        if (!$apply($mDialogOpen, n, [])) $apply($mShowModal, n, []);
      } else if (x.layer.kind === "popover" && $mNative(x)) {
        $mUnhold(x);
        // With its invoker source again.
        if (!$mPopoverOpen(x)) $apply($mShowPopover, n, $mSource(x));
      }
    } catch (e) {
      // It cannot open where the move put it (out of the page), nor can
      // the rest it moved with, a sheet before it included: each closes
      // as the view's close does, with no record, so that no lock or
      // inert outlives them. The list stops.
      for (let j = 0; j < moved.n; j++) $mDropOpen($mGet(moved.m, j));
      throw e;
    }
  }
  if (kept !== null && $mActiveEl() !== kept) $mRefocus(kept);
}
// After each list: a sheet's new frame children (a page sheet's, along
// its path) are lent too, anchored
// popovers follow their anchors, and an open modal the page does not
// draw (an ancestor a page class hides) closes, with no record and the
// list's result naming it, so that none blocks the page unseen.
function $mSettle() {
  if ($qRun !== null) $qRun.settle();
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x === undefined || !x.layer.open) continue;
    if (x.layer.page) $qRun.lend(x);
    else if (x.layer.kind === "sheet") $mLend(x);
    if (x.anchor !== "") $mPlace(x);
    if (x.layer.modal && x.layer.open && !$mVisible(x.node)) {
      $mShut(x, true, false);
      $mNoteProblem("an open modal is not drawn (an ancestor's display or visibility hides it), so it closed");
    }
  }
  // A shown hint whose trigger the list took away, disabled or made
  // inert hides, and one that stays follows its trigger.
  if ($hRun !== null) {
    $hRun.check();
    $hRun.sync();
  }
  if ($mHint !== null) $mPlace($mHint);
}
// What the list's result says of a layer the membrane closed while it
// applied the list: the first such problem, unless a patch that throws
// stops the list, whose stop takes its place (`$mPatchList`).
let $mInPatch = false;
let $mPatchProblem = "";
function $mNoteProblem(p) {
  if ($mPatchProblem === "") $mPatchProblem = p;
}

// Images (j1 item 3).
// The declared image paths the server's first paint gave an `src`
// (`ui.html`, lib/ui/html.lsc), read as the root mounts: an image the app
// shows at one takes the path itself, which the browser serves from the
// image the paint loaded (its list of available images), with no second
// load. Only images that loaded, or still load, as the root mounts count;
// one that fails after (a CSP without 'self', a path that broke) loads
// through `fetch` as any other, once (`error`, in `$mHandle`).
const $mPainted = $mMap();
const $mImageInit = { __proto__: null, method: "GET", mode: "same-origin", credentials: "same-origin", redirect: "error" };
function $mDropBlob(info) {
  if (info.blob === null) return;
  try {
    $apply($mDropUrl, $mUrl, [info.blob]);
  } catch (e) {
    // Revoking is best effort.
  }
  info.blob = null;
}
function $mBroken(info, path, why) {
  $mEnqueue("broken", info, "img src \"" + path + "\": " + why, false, "", null, 0, "");
}
// `then` on a promise the membrane made, given an own `constructor` of
// `undefined` first, so that `then` looks up no species and runs no getter
// the page put on `Promise.prototype` since (as `$tick` does in
// jsgen-runtime-library.js). The browser itself still reads `then` on the
// Response and the Blob it resolves them with, so a page that later puts
// a getter there can make an image fail (its handler then throws, and no
// `broken` record comes); it gains nothing it could not fetch itself.
function $mThen(p, handlers) {
  $ObjectDefineProperty(p, "constructor", {
    __proto__: null,
    value: undefined,
    writable: false,
    enumerable: false,
    configurable: false,
  });
  $apply($promiseThenFn, p, handlers);
}
function $mLoadImage(info, path) {
  const token = ++$mImageTokens;
  info.want = path;
  info.token = token;
  const live = () => !info.dead && info.token === token;
  const failed = () => {
    if (live()) $mBroken(info, path, "the request failed, or the path redirected");
  };
  let asked;
  try {
    asked = $apply($mFetch, $mGlobal, [$mAbsolute(path), $mImageInit]);
  } catch (e) {
    failed();
    return;
  }
  $mThen(asked, [
    (res) => {
      if (!live()) return;
      if (!$apply($mResOk, res, [])) {
        $mBroken(info, path, "the server answered " + $String($apply($mResStatus, res, [])));
        return;
      }
      const type = $apply($mHeaderGet, $apply($mResHeaders, res, []), ["content-type"]);
      if (typeof type !== "string" || !$mStarts($mLower(type), "image/")) {
        $mBroken(info, path, "the answer is not an image");
        return;
      }
      $mThen($apply($mResBlob, res, []), [
        (blob) => {
          if (!live()) return;
          const url = $apply($mMakeUrl, $mUrl, [blob]);
          $mDropBlob(info);
          info.blob = url;
          $apply($domSetAttribute, info.node, ["src", url]);
        },
        failed,
      ]);
    },
    failed,
  ]);
}

// Attributes.
function $mRooted(ids) {
  let out = "";
  $mEachWord(ids, (w) => {
    out += (out === "" ? "" : " ") + $mPrefix + w;
    return true;
  });
  return out;
}
// A link's `href`, `target` and `download` come in
// separate patches, in either order, so each write checks them together.
// A link with `download` keeps its `href` only if it is a path
// data-lsc-saves names; else it loses the `href`, so a click saves
// nothing, and a `broken` record says why, without the path, as the
// link case does without the URL. A same-origin link with a target gets
// `rel="noopener"` (an outbound one has its own `rel`).
function $mLinkFix(info) {
  const n = info.node;
  const path = info.path;
  if (path === undefined) return;
  if (info.save && !($mStarts(path, "/") && !$mStarts(path, "//") && $mGranted($mSaves, path))) {
    info.hash = info.path = undefined;
    $apply($mRemoveAttr, n, ["href"]);
    $mEnqueue("broken", info, "download link: data-lsc-saves names no such path", false, "", null, 0, "");
  } else if (!$mStarts(path, "https://")) {
    if (info.blank) $apply($domSetAttribute, n, ["rel", "noopener"]);
    else $apply($mRemoveAttr, n, ["rel"]);
  }
}
function $mSetAttr(info, name, value) {
  const n = info.node;
  let v = value;
  if (name === "id") {
    v = $mPrefix + value;
  } else if ($mHas($mIdRefs, name)) {
    v = $mRooted(value);
  } else if (name === "name") {
    // A form's name and a radio's group name stay rooted so a mounted radio
    // joins no group of the page's; every other control keeps its literal
    // name so native form POSTs send the same field names as SSR.
    info.rn = value;
    if (info.tag === "form" || $mInputType(info) === "radio") v = $mRooted(value);
  } else if (name === "href") {
    info.path = value;
    // U4: a `#id` link is written again after `dom.links.push`.
    info.hash = $mStarts(value, "#") ? "#" + $mPrefix + $mCut(value, 1) : undefined;
    if (info.hash !== undefined) v = $mAbsolute(info.hash);
    else if ($mStarts(value, "/")) v = $mAbsolute(value);
    if ($mStarts(value, "https://")) {
      // Under `*`, a link to a host the page does not name takes
      // only a URL a link source's reply held; else it has no href, and a
      // `broken` record says so without the URL.
      const host = $mHostOf(value);
      if (!$mNamed(host)) {
        if (!$mHas($mSeen, value)) {
          info.path = undefined;
          $apply($mRemoveAttr, n, ["href"]);
          $mEnqueue("broken", info, "href to " + host + ": no data-lsc-outbound-from reply held its URL", false, "", null, 0, "");
          return;
        }
        $mSee(value);
      }
      $apply($domSetAttribute, n, ["rel", "noopener noreferrer"]);
      $apply($domSetAttribute, n, ["referrerpolicy", "no-referrer"]);
    } else {
      $apply($mRemoveAttr, n, ["rel"]);
      $apply($mRemoveAttr, n, ["referrerpolicy"]);
    }
  } else if (name === "src" && info.tag === "img") {
    // `native` names the painted path the image shows as it is, and
    // nothing once its `src` is anything else.
    const path = !$mStarts(value, "data:");
    info.native = null;
    if (path && !$mHas($mPainted, value)) {
      $mLoadImage(info, value);
      return;
    }
    info.want = null;
    info.token = 0;
    $mDropBlob(info);
    if (path) {
      info.native = value;
      v = $mAbsolute(value);
    }
  } else if (name === "type" && info.tag === "input") {
    // A file input is no control the membrane reads: it has no value record,
    // so its value (the browser's fakepath, which names a file) is never read.
    if (value === "file") info.ctl = null;
    // Root `name` before switching to `radio` so the input is never
    // simultaneously `type="radio"` and unprefixed.
    if (value === "radio" && info.rn !== undefined) $apply($domSetAttribute, n, ["name", $mRooted(info.rn)]);
  } else if (name === "popover" || name === "sheet") {
    // A sheet is the membrane's alone, and so is a popover in the flow or
    // without the Popover API: the page sees neither attribute. A kept
    // element that changes kind, or moves into or out of the flow, is no
    // layer of the old kind first: the diff sets the new attribute first.
    const flow = value === "flow";
    const manual = value === "manual";
    const page = name === "sheet" && value === "page";
    const L = info.layer;
    if (L !== null && (L.kind !== name || L.flow !== flow || L.manual !== manual || L.page !== page)) $mDropLayer(info);
    if (info.layer === null) {
      info.layer = $mLayerOf(name);
      info.layer.flow = flow;
      info.layer.manual = manual;
      info.layer.page = page;
    }
    // A page sheet that hides with focus in it: focus moves after the list
    // (`$qRun.settle`). A contained sheet's scroll lock
    // (`ui.sheet(lock_scroll: true)`) comes and goes with its value, in
    // place. Both are the page sheet runtime's (`$qRun.sheet`).
    if (name === "sheet" && $qRun !== null) $qRun.sheet(info, n, value);
    if (!info.layer.open && $mOwnsHidden(info)) $apply($domSetAttribute, n, ["hidden", ""]);
    if ($hRun !== null) $hRun.own(info);
    if (name === "sheet" || !$mNative(info)) return;
    if (info.popup || info.hint) v = "manual";
  } else if (name === "dismissible") {
    // The membrane's alone: the page sees no attribute.
    info.dismissible = value !== "false";
    if ($qRun !== null) $qRun.rewatch(info);
    return;
  } else if (name === "returnto") {
    // A layer's `ui.returnFocusTo`: the membrane's alone, as `dismissible`.
    info.returnTo = value;
    return;
  } else if (name === "noimplicitsubmit") {
    info.noSubmit = true;
    return;
  } else if (name === "anchor" || name === "popupof" || name === "hintfor") {
    const p = $mPlacement(value, name);
    info.anchor = p === null ? "" : p.id;
    info.end = p !== null && p.end;
    info.center = p !== null && p.center;
    info.gap = p === null ? 0 : p.gap;
    info.top = p !== null && p.top;
    info.side = p === null ? "bottom" : p.side;
    const wasSide = info.bound || info.at;
    info.bound = p === null ? "" : p.bound;
    info.at = p === null ? "" : p.at;
    // A render that drops both boundary and `place_at` takes its `data-side` with it.
    if (wasSide && !info.bound && !info.at && !info.hint) {
      $apply($mRemoveAttr, info.node, ["data-side"]);
      info.placedAs = "";
    }
    info.delay = p === null ? 300 : p.delay;
    info.hintCtl = p === null ? "" : p.ctl;
    info.popup = name === "popupof";
    if (name === "hintfor") $hRun.add(info);
    else if (info.hint) $hRun.drop(info);
    $mPopoverKind(info);
    // An open one is placed after the list ($mSettle), once every patch,
    // its new anchor's too, is in.
    return;
  } else if (name === "open" && info.tag === "details") {
    info.open = true;
  } else if (name === "hidden") {
    info.hidden = true;
    // The view hides it: what is open inside it closes first, unreported,
    // as in a details element the view closes.
    if (info.layer === null) $mShutInside(n, null, false);
  } else if (name === "inert") {
    // A sheet lent it already: it keeps it once the sheet gives it back.
    const lent = $apply($weakMapGetFn, $mLentBy, [n]);
    if (lent !== undefined) lent.had = true;
  }
  $apply($domSetAttribute, n, [name, v]);
  if (name === "type" && info.tag === "input" && value !== "radio" && info.rn !== undefined) {
    $apply($domSetAttribute, n, ["name", info.rn]);
  }
  if (name === "href" || name === "target" || name === "download") {
    if (name === "target") info.blank = true;
    if (name === "download") info.save = true;
    $mLinkFix(info);
  }
  if (name === "aria-activedescendant") {
    // A listbox's or a menu's active option stays in view as it moves.
    const to = $apply($domById, $domDocument, [v]);
    if (to !== null && $mInside($domRoot, to)) $apply($mScrollInto, to, [{ __proto__: null, block: "nearest" }]);
  }
}
// A popup is a manual popover, closed by the membrane alone:
// the page's light dismiss would close it on a press on its field. A hint
// is one too, so that showing it closes no menu under it. A
// popover that is open keeps its kind until it closes.
function $mPopoverKind(info) {
  const L = info.layer;
  if (L === null || L.kind !== "popover" || L.open || !$mPopoverApi) return;
  if (!$apply($mHasAttr, info.node, ["popover"])) return;
  $apply($domSetAttribute, info.node, ["popover", info.popup || info.hint || L.manual ? "manual" : "auto"]);
}
// It is no layer now: closed, with no record, and shown as the page shows
// it. With `keep` (the view cleared `popover`), an open manual popover the
// view still draws (no `hidden`) leaves the top layer through
// `removeAttribute("popover")`, so the browser neither hides it nor jumps
// focus back to its opener, keeping focus on any active control inside it.
function $mDropLayer(info, keep) {
  if (info === $mHint) $hRun.hideNow();
  const L = info.layer;
  const n = info.node;
  const drop = keep && L.manual && L.open && !$apply($mHasAttr, n, ["hidden"]);
  const active = drop ? $mActiveEl() : null;
  // A page sheet the view stops drawing as one while it is open (a width
  // change): its modal state goes in one step, focus stays where it is,
  // and the view hears `ui.onClose` once, so that a model that follows it
  // holds the sheet closed.
  if (L.page && L.open) $qRun.drop(info);
  else $mShut(info, !drop, false, drop);
  $mUnhold(info);
  $mUnplace(info);
  info.layer = null;
  $apply($mRemoveAttr, n, ["popover"]);
  if (drop && $mInside(n, active) && $mActiveEl() !== active && $mDrawn(active)) $mRefocus(active, true);
}
// What a layer's placement set, taken off.
function $mUnplace(info) {
  if (info.layer === null || !info.layer.placed) return;
  info.layer.placed = false;
  const st = $apply($mStyle, info.node, []);
  $mEachWord("position inset margin top right bottom left position-anchor position-area position-try-fallbacks", (p) => {
    $apply($mRemoveProp, st, [p]);
    return true;
  });
}
function $mClearAttr(info, name) {
  const n = info.node;
  if (name === "src" && info.tag === "img") {
    info.want = info.native = null;
    info.token = 0;
    $mDropBlob(info);
  } else if (name === "href") {
    info.hash = info.path = undefined;
    $apply($mRemoveAttr, n, ["rel"]);
    $apply($mRemoveAttr, n, ["referrerpolicy"]);
  } else if (name === "target" || name === "download") {
    if (name === "target") info.blank = false;
    else info.save = false;
    $mLinkFix(info);
  } else if ((name === "popover" || name === "sheet") && info.layer !== null && info.layer.kind === name) {
    $mDropLayer(info, name === "popover");
    return;
  } else if (name === "dismissible") {
    info.dismissible = true;
    if ($qRun !== null) $qRun.rewatch(info);
    return;
  } else if (name === "returnto") {
    info.returnTo = null;
    return;
  } else if (name === "noimplicitsubmit") {
    info.noSubmit = false;
    return;
  } else if (name === "anchor" || name === "popupof" || name === "hintfor") {
    // Only the one it has: a switch sets the new before it clears the old.
    if (name !== (info.hint ? "hintfor" : info.popup ? "popupof" : "anchor")) return;
    if (info.hint) $hRun.drop(info);
    if ((info.bound || info.at) && !info.hint) $apply($mRemoveAttr, n, ["data-side"]);
    info.anchor = "";
    info.bound = "";
    info.at = "";
    info.placedAs = "";
    info.popup = false;
    $mPopoverKind(info);
    $mUnplace(info);
    return;
  } else if (name === "open" && info.tag === "details") {
    // The view closed it: what is open inside it closes first, unreported.
    $mShutInside(n, null, false);
    info.open = false;
  } else if (name === "hidden") {
    info.hidden = false;
    if (info.layer !== null && !info.layer.open && $mOwnsHidden(info)) return;
  } else if (name === "name") {
    info.rn = undefined;
  } else if (name === "inert") {
    const lent = $apply($weakMapGetFn, $mLentBy, [n]);
    if (lent !== undefined) {
      lent.had = false;
      return;
    }
  }
  $apply($mRemoveAttr, n, [name]);
  if (name === "type" && info.tag === "input" && info.rn !== undefined) {
    $apply($domSetAttribute, n, ["name", info.rn]);
  }
}

// Forgets `node` and every node below it, once detached.
function $mForget(node) {
  let n = node;
  for (;;) {
    const info = $mInfo(n);
    if (info !== null && !info.dead) {
      info.dead = true;
      if ($mGet($mById, info.id) === info) $mDrop($mById, info.id);
      $mDrop($mPages, info.id);
      $apply($mWeakDelete, $mByNode, [n]);
      $mDropBlob(info);
      if (info.hint) $hRun.drop(info);
      if (info.drag !== null) $gRun.drop(info);
      if (info.vis !== null) $vRun.drop(info);
      // A removed layer closes with no record: the page takes
      // it out of the top layer itself.
      if (info.layer !== null && info.layer.open) $mClosed(info, false);
    }
    const first = $apply($mFirst, n, []);
    if (first !== null) {
      n = first;
      continue;
    }
    while (n !== node && $apply($mNext, n, []) === null) n = $apply($mParent, n, []);
    if (n === node) return;
    n = $apply($mNext, n, []);
  }
}

// Forgets all mounted, and nodes made but never inserted.
// `detach` (writeText): each goes first, so layers leave the top layer
// before focus goes back; else (reset) they stay for the next mount, and
// open layers close first, unrecorded.
function $mUnmount(detach) {
  if (!$mMounted) return;
  for (let i = $mStack.n - 1; i >= 0 && !detach; i--) {
    const x = $mStackAt(i);
    if (x !== undefined && x.layer.open) $mDropOpen(x);
  }
  let c = $apply($mFirst, $domRoot, []);
  while (c !== null) {
    const next = $apply($mNext, c, []);
    if (detach) $apply($mRemoveChild, $domRoot, [c]);
    $mForget(c);
    c = next;
  }
  const left = $mList();
  $apply($mapForEachFn, $mById, [(info) => $mAdd(left, info)]);
  for (let i = 0; i < left.n; i++) $mForget($mGet(left.m, i).node);
  $mMounted = false;
}

// Events (j1 item 4).
function $mListens(info, type) {
  return info.events !== null && $mHas(info.events, type);
}
// The nearest node from `node` up to the root, not the root, whose record
// passes `ok`, or null. With `live`, stops and returns null if any managed
// node on the path is unavailable (`$mOff`).
function $mUp(node, ok, live) {
  for (let n = node; n !== null && n !== $domRoot; n = $apply($mParent, n, [])) {
    const info = $mInfo(n);
    if (info !== null) {
      if (live && $mOff(info.node)) return null;
      if (ok(info)) return info;
    }
  }
  return null;
}
function $mKeyMods(e) {
  return {
    __proto__: null,
    shift: $apply($mKeyShift, e, []),
    alt: $apply($mKeyAlt, e, []),
    ctrl: $apply($mKeyCtrl, e, []),
    meta: $apply($mKeyMeta, e, []),
  };
}
function $mKeyMatches(k, mods, key, code) {
  if ((!k.punct && k.shift !== mods.shift) || k.alt !== mods.alt || k.ctrl !== mods.ctrl || k.meta !== mods.meta) return false;
  if (key === k.key) return true;
  if (k.code === "" || typeof key !== "string") return false;
  // A letter or digit: the key's own character in any case, or on a
  // layout whose key is not ASCII, the physical key.
  if (key.length === 1 && $mCodeAt(key, 0) < 128) return $mLower(key) === k.lower;
  return code === k.code;
}

// Whether the pointer event `e` is outside `node`'s box.
function $mOutside(e, node) {
  const r = $apply($mRect, node, []);
  const x = $apply($mClientX, e, []);
  const y = $apply($mClientY, e, []);
  return x < $apply($mRectLeft, r, []) || x >= $apply($mRectRight, r, []) || y < $apply($mRectTop, r, []) || y >= $apply($mRectBottom, r, []);
}
// A press anywhere in the page, before its own handlers: where it began,
// the control it was on, and a press outside an open popover
// the page does not show (a flow one, and any where the page
// has no Popover API) or a popup closes it.
function $mOnPress(e) {
  try {
    const target = $apply($mTarget, e, []);
    const inRoot = $mInside($domRoot, target);
    const info = inRoot ? $mInfo(target) : null;
    $mDown = inRoot ? target : null;
    $mDownOut = info !== null && info.layer !== null && $mOutside(e, target);
    $mPressing = true;
    if ($qRun !== null) $qRun.press(e, target);
    if (inRoot) $mNoteControl(target);
    // The page has no light dismiss for these (a popup is a manual
    // popover). A press on the anchor is the click's. A manual popover
    // stays: only the view closes it.
    for (let i = $mStack.n - 1; i >= 0; i--) {
      const x = $mStackAt(i);
      if (x === undefined || x.layer.kind !== "popover" || !x.layer.open || x.layer.manual || ($mNative(x) && !x.popup)) continue;
      // A popover in the flow with no anchor: its `popovertarget` button is not outside, and focus goes
      // back to its opener if the press lands on nothing that takes it (see $mOnRelease). No other
      // layer gets either.
      const f = x.layer.flow && !x.anchor;
      const a = $mAnchorEl(x);
      if ($mInside(x.node, target) || (f ? $mPressedOn(x, a, target) : a !== null && $mInside(a, target))) continue;
      if (f) $mLate = x.layer.back;
      $mShut(x, false, true);
    }
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a pointerdown event: " + $errorText(err));
  }
}
let $mLate = null;
function $mOnRelease() {
  $mPressing = false;
  const a = $mActiveEl();
  if ($mLate !== null && (a === null || a === $mBodyEl())) $mTakesFocus($mLate, true);
  $mLate = null;
}
// Notes the control a press or a key landed on, for focus to go back to.
function $mNoteControl(target) {
  const c = target === null ? null : $apply($mClosest, target, [$mControlSel]);
  if (c !== null && $mInside($domRoot, c)) $mLastControl = c;
}
// A press that began and ended on a modal's backdrop (outside its box) or
// on a sheet's scrim (its own box, outside its children) closes it.
function $mOnBackdrop(e, target) {
  const info = $mInfo(target);
  if (info === null || info.layer === null || $mDown !== target || !info.layer.open) return false;
  const L = info.layer;
  if (L.kind === "dialog" ? !($mDownOut && $mOutside(e, target)) : L.kind !== "sheet") return false;
  if (info.dismissible === false) return true;
  $mShut(info, true, true);
  return true;
}
function $mOnClick(e, target) {
  if ($mOnBackdrop(e, target)) return;
  const info = $mUp(target, (i) => $mListens(i, "click"), true);
  if (info === null) return;
  // A link anywhere above the target, the listener's own or one around it.
  const link = $mUp(target, (i) => i.tag === "a");
  if (link !== null) {
    // A save or new-tab link's click is the browser's,
    // never cancelled, and no element's record.
    if (link.blank || link.save) return;
    const plain =
      $apply($mButton, e, []) === 0 &&
      !$apply($mMouseShift, e, []) &&
      !$apply($mMouseAlt, e, []) &&
      !$apply($mMouseCtrl, e, []) &&
      !$apply($mMouseMeta, e, []);
    if (!plain) return;
    $apply($mPrevent, e, []);
  }
  $mEnqueue("click", info, "", false, "", null, 0, "");
}
// A control's or a focusable element's own focus or blur, which do not bubble
// (the root hears them in capture): a control's value as it stands, or the
// text a composition holds, and "" and false for any other element. Taking a
// blur record sets a control's `known` text, as a change record does; a focus
// record changes nothing.
function $mOnFocus(type, target) {
  const info = $mInfo(target);
  if (info === null || !$mListens(info, type)) return;
  const c = info.ctl;
  if (c === null) $mEnqueue(type, info, "", false, "", null, 0, "");
  else $mEnqueue(type, info, c.held !== null ? c.held : $mValueOf(info), $mCheckedOf(info), "", null, 0, "");
}
function $mOnInput(type, target, ev) {
  const info = $mInfo(target);
  if (info === null || info.ctl === null) return;
  const c = info.ctl;
  const now = $mValueOf(info);
  const sel = $cRun && $cRun.sel(type, info, ev);
  let value = now;
  if (c.held !== null) {
    // A composition's edit, made to the text held for its end, and the
    // selection with it.
    if (type === "input") {
      value = $mRebase(c.seen, now, c.held, sel);
      c.caret = $mAt;
    } else value = c.held;
    c.held = value;
  }
  c.seen = now;
  if (!$mListens(info, type)) return;
  c.seq++;
  $mEnqueue(type, info, value, $mCheckedOf(info), "", null, c.seq, c.base, sel);
  c.base = value;
}
// A paste into a field that listens for it. A plain or consuming listener gets
// the clipboard's plain text as the record's value, with the record's key
// "files" when the clipboard holds files (an image), and a consuming listener
// keeps the browser from inserting it. An accepting listener (`ui.onPasteOnly`)
// hands the paste to the paste runtime (`$pRun`), which takes it or leaves it
// to the browser.
function $mOnPaste(e, target) {
  const info = $mUp(target, (i) => $mListens(i, "paste"));
  if (info === null || $mClipData === undefined || $mDataGet === null) return;
  const data = $apply($mClipData, e, []);
  const text = data === null ? "" : $apply($mDataGet, data, ["text/plain"]);
  const mode = $mGet(info.events, "paste");
  const files = data === null || $mDataFiles === undefined || $mFilesLength === undefined ? null : $apply($mDataFiles, data, []);
  const kind = files !== null && $apply($mFilesLength, files, []) > 0 ? "files" : "";
  if ($mStarts(mode, "accept:")) {
    if ($pRun !== null) $pRun.paste(e, info, mode, kind, typeof text === "string" ? text : "");
    return;
  }
  if (mode === "consume") $apply($mPrevent, e, []);
  $mEnqueue("paste", info, typeof text === "string" ? text : "", false, kind, null, 0, "");
}
// Keys that repeat as they are held, for a list's or a menu's moves.
const $mRepeats = $mNames("ArrowUp ArrowDown ArrowLeft ArrowRight PageUp PageDown");
// The keys that scroll a page with focus on nothing, with Space.
const $mScrolls = $mNames("ArrowUp ArrowDown ArrowLeft ArrowRight PageUp PageDown Home End");
// Enter in a one-line field under `ui.noImplicitSubmit()` submits nothing, held or not.
function $mNoSubmit(e, target) {
  const at = $mInfo(target);
  const t = at === null ? "" : $mInputType(at);
  if ($mHas($mCarried, t) && $mUp(target, (i) => i.noSubmit === true) !== null) $apply($mPrevent, e, []);
}
// `page`: focus is on nothing, and `target` is the view's top element (1), or a
// nested node with a body-only binding (2): only its `Page+` bindings.
// True when a binding took the key.
function $mOnKey(e, target, page) {
  if ($apply($mComposing, e, []) || $apply($mKeyCode, e, []) === 229) return;
  const mods = $mKeyMods(e);
  const key = $apply($mKey, e, []);
  const code = $apply($mCode, e, []);
  const repeat = $apply($mRepeat, e, []);
  // A held Tab still goes round a sheet or a modal.
  if (key === "Tab" && !mods.ctrl && !mods.alt && !mods.meta) $mWrapTab(e, mods.shift);
  if (key === "Enter" && !page) $mNoSubmit(e, target);
  if (repeat && !(typeof key === "string" && $mHas($mRepeats, key))) return;
  if (!page && !repeat) $keyCopy(e, target, mods, key, code);
  // A field types characters (lib/ui's typedKey): punctuation, a letter,
  // a digit or a space with no Meta, and no Ctrl but Windows' AltGr.
  const at = $mInfo(target);
  const typing = !page && at !== null && $mHas($mControls, at.tag) && !$mIsBox(at);
  // The chord a layout types a character with: Option (Alt) on macOS, and
  // Ctrl and Alt (AltGr) on Windows; no Meta. Linux's is a chord.
  const win = $mOs === 2;
  const layout = mods.alt && !mods.meta && ($mApple ? !mods.ctrl : mods.ctrl && win);
  let hit = "";
  // A bare Enter on a link, a button or a summary inside a bound element is the
  // control's: only a binding on the control itself, or below it, takes it.
  const own = key === "Enter" && !page && !mods.ctrl && !mods.alt && !mods.meta && !mods.shift ? $apply($mClosest, target, ["a[href], button, summary"]) : null;
  const info = $mUp(target, (i) => {
    if (i.keys === null || (page === 2 && i.node !== target)) return false;
    if (own !== null && i.node !== own && $apply($mContains, i.node, [own])) return false;
    let found = false;
    const nest = page === 2;
    // A punctuation binding with no Ctrl, Alt or Meta fires for its
    // character typed with the layout's chord, as `[` on a German
    // keyboard, unless the element binds that exact chord.
    let typed = "";
    $apply($mapForEachFn, i.keys, [
      (k, spec) => {
        if (found || (k.page ? !page : nest) || (typing && (k.punct || k.code !== "" || k.key === " ") && !k.meta && (!k.ctrl || (k.alt && win)))) return;
        if ($mKeyMatches(k, mods, key, code)) {
          found = true;
          hit = spec;
        } else if (typed === "" && layout && k.punct && !k.alt && !k.ctrl && !k.meta && key === k.key) {
          typed = spec;
        }
      },
    ]);
    if (!found && typed !== "") {
      found = true;
      hit = typed;
    }
    return found;
  }, !page);
  if (info === null) {
    if (page) return false;
    // A typed character, for the nearest typeahead listener: its default
    // runs. The layout's chord types one too, as `ą` with AltGr.
    // One character: one UTF-16 unit, or a surrogate pair.
    const c0 = typeof key === "string" && key.length > 0 ? $mCodeAt(key, 0) : 0;
    const one = typeof key === "string" && (key.length === 1 || (key.length === 2 && c0 >= 0xd800 && c0 <= 0xdbff));
    const typed = one && key !== " " && c0 >= 32;
    if (!typed || repeat || mods.meta || ((mods.ctrl || mods.alt) && !layout)) return;
    const to = $mUp(target, (i) => $mListens(i, "typeahead"), true);
    if (to !== null) $mEnqueue("typeahead", to, "", false, key, mods, 0, "");
    return false;
  }
  // Escape and Tab keep their defaults: closing the top layer, and moving
  // focus.
  // A binding that consumes Escape ("Consume+Escape") keeps it from the top layer.
  if ((key !== "Escape" && key !== "Tab") || $mStarts(hit, "Consume+")) $apply($mPrevent, e, []);
  $mEnqueue("keydown", info, "", false, hit, mods, 0, "");
  return true;
}
// Whether a layer other than a manual popover is open: a toast holds no
// page shortcut back.
function $mLayerOpen() {
  for (let i = 0; i < $mStack.n; i++) {
    const x = $mStackAt(i);
    if (x !== undefined && x.layer.open && !x.layer.manual) return true;
  }
  return false;
}
// A key with focus on nothing (the body) is for the view's top element's
// bindings, the page's shortcuts (F29), then for the `Page+` bindings of nested
// nodes in document order (`ui.onPageKey`), while no layer (but a manual
// popover) or page modal is open and the page draws the view, unless the
// page took it first. Escape, Tab and the keys that scroll the page stay
// the browser's.
function $mOnPageKey(e) {
  try {
    if (!$mMounted || $mLayerOpen() || $apply($mPrevented, e, [])) return;
    // Item 5: not while another island has a layer open.
    if ($islandsOthersOpen()) return;
    const target = $apply($mTarget, e, []);
    if (target !== $mBodyEl() && target !== $apply($mDocEl, $domDocument, [])) return;
    const key = $apply($mKey, e, []);
    if (key === "Escape" || key === "Tab") return;
    const mods = $mKeyMods(e);
    if ((key === " " || $mHas($mScrolls, key)) && !mods.ctrl && !mods.alt && !mods.meta) return;
    if ($mForeign("dialog:modal", () => true)) return;
    const top = $apply($mFirstEl, $domRoot, []);
    // Not while the page hides the view or makes it inert.
    if (top === null || $apply($mClosest, top, ["[inert], [hidden]"]) !== null || !$mVisible($domRoot)) return;
    if ($mOnKey(e, top, 1)) return;
    // The nodes with a `Page+` binding, earliest in the document first, each drawn.
    const done = $mMap();
    for (;;) {
      let n = null;
      $apply($mapForEachFn, $mPages, [(x) => {
        if (!$mHas(done, x) && (n === null || ($apply($mCompareDoc, x, [n]) & 4) !== 0)) n = x;
      }]);
      if (n === null) return;
      $mPut(done, n, true);
      if ($apply($mClosest, n, ["[inert], [hidden]"]) === null && $mVisible(n) && $mOnKey(e, n, 2)) return;
    }
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a key: " + $errorText(err));
  }
}
// Tab in the top layer, a sheet or a modal with focus in it, wraps around
// its tabbable elements: outside a sheet's frame the page is not inert,
// and the frame's other children are; a modal's Tab would leave the page.
// The elements of `list` in no open layer that sheet or modal `s` holds.
function $mInOpenLayer(n, el) {
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x !== undefined && x.node !== n && x.layer.open && $mInside(n, x.node) && $mInside(x.node, el)) return true;
  }
  return false;
}
function $mOutsideLayers(list, s) {
  const out = $mList();
  for (let j = 0; j < list.n; j++) {
    const el = $mGet(list.m, j);
    if (!$mInOpenLayer(s.node, el)) $mAdd(out, el);
  }
  return out;
}
function $mWrapTab(e, back) {
  const top = $mTop();
  if (top === null) return;
  // The top sheet or modal, or the newest one that holds the top popover
  // (a field's popup in it). A modal goes round too: the browser's own
  // Tab leaves a modal <dialog> for the window's toolbar (the body where
  // there is none), as the inert page behind it does not hold focus.
  let s = null;
  for (let i = $mStack.n - 1; i >= 0 && s === null; i--) {
    const x = $mStackAt(i);
    if (x === undefined || !x.layer.open) continue;
    const holds = x === top || $mInside(x.node, top.node);
    if (x.layer.modal) {
      if (!holds) return;
      s = x;
    } else if (x.layer.kind === "sheet" && holds) s = x;
  }
  if (s === null) return;
  const n = s.node;
  const active = $mActiveEl();
  if (!$mInside(n, active)) return;
  // In a popover open in the sheet or modal, Tab is the browser's: the popover
  // closes as focus leaves it, and its own tabbables come after its
  // anchor in Tab order, not where the tree has them.
  if ($mInOpenLayer(n, active)) return;
  const all = $mOutsideLayers($mTabbables(n), s);
  if (all.n === 0) {
    $apply($mPrevent, e, []);
    $mFocusOn(n);
    return;
  }
  const stops = $mTabStops(all, active);
  const first = $mGet(stops.m, 0);
  const last = $mGet(stops.m, stops.n - 1);
  // The stop focus is on, if any: on a radio, its whole group.
  const at = stops.at;
  const lo = at !== null ? at.lo : active;
  const hi = at !== null ? at.hi : active;
  // Whether no stop is past focus that way, as on the last one, or on an
  // element Tab skips (`tabindex="-1"`) after it. `b` follows `a`:
  // DOCUMENT_POSITION_FOLLOWING.
  const follows = (a, b) => ($apply($mCompareDoc, a, [b]) & 4) !== 0;
  const wrap = back ? active === n || at === first || !follows(first.lo, lo) : at === last || !follows(hi, last.lo);
  if (!wrap) return;
  $apply($mPrevent, e, []);
  // Into a radio group the browser goes to its checked radio, else to the
  // end it comes in at.
  $mFocusOn(back ? (last.checked !== null ? last.checked : last.hi) : first.checked !== null ? first.checked : first.lo);
}
// Tab's stops among tabbable elements `list`, in tree order: an element,
// or, as the browser has it, a radio group (the radios of `list` with one
// name and one form) as one stop. Each has its first and last element and,
// for a group, its checked radio; `at` is the one that holds `active`.
function $mTabStops(list, active) {
  const stops = $mList();
  stops.at = null;
  for (let j = 0; j < list.n; j++) {
    const el = $mGet(list.m, j);
    const radio = $apply($domLocalName, el, []) === "input" && $apply($mInType, el, []) === "radio";
    const name = (radio && $apply($mInName, el, [])) || null;
    const form = name === null ? null : $apply($mInForm, el, []);
    let s = null;
    for (let k = 0; k < stops.n && s === null && name !== null; k++) {
      const x = $mGet(stops.m, k);
      if (x.name === name && x.form === form) s = x;
    }
    if (s === null) {
      s = { __proto__: null, name, form, lo: el, hi: el, checked: null };
      $mAdd(stops, s);
    }
    s.hi = el;
    if (el === active) stops.at = s;
    if (name !== null && s.checked === null && $apply($mInChecked, el, [])) s.checked = el;
  }
  return stops;
}
// Escape closes the top layer that no modal blocks, from the
// document, wherever focus is, as the browser's own close request would,
// unless a handler prevented it; the membrane prevents it, so that the
// browser's own close of a page's layer, or of a second one, does not
// follow.
function $mOnEscape(e) {
  try {
    if ($apply($mKey, e, []) !== "Escape" || $apply($mPrevented, e, [])) return;
    if ($apply($mComposing, e, []) || $apply($mKeyCode, e, []) === 229) return;
    const mods = $mKeyMods(e);
    if (mods.shift || mods.alt || mods.ctrl || mods.meta) return;
    // An Escape in the root, or with focus on nothing (the body). One in
    // the page's own content, as its own modal over the root, is the page's.
    const target = $apply($mTarget, e, []);
    if (!$mInside($domRoot, target)) {
      if (target !== $mBodyEl() && target !== $apply($mDocEl, $domDocument, [])) return;
      // Focus on the body under a modal of the page's own: the page's.
      if ($mForeign("dialog:modal", () => true, true)) return;
    }
    // A popover of the page's own that Escape closes, beside the root: one
    // the browser reads as `auto` or `hint` (not `manual`, as it reads a
    // value it does not know), over a sheet or a popup of the view's, or
    // under a popup opened after it (opening the view's popover or modal
    // would have closed it). That Escape is the page's, as the browser's
    // close request makes it.
    const escapes = (el) => $apply($mPopoverState, el, []) !== "manual";
    if ($mPopoverApi && typeof $mPopoverState === "function" && $mForeign(":popover-open", escapes, true)) return;
    // Each layer the page closed already leaves the stack as it is found.
    let top = $mTop();
    while (top !== null) {
      $mSyncLayer(top);
      if (top.layer.open) break;
      top = $mTop();
    }
    if (top === null) return;
    // Item 5: with focus on nothing, the island whose newest layer opened
    // last takes it.
    if (!$mInside($domRoot, target) && $islandsOthersTop() > $islandsTop) return;
    $apply($mPrevent, e, []);
    // A held Escape closes one layer, not each in turn.
    // A layer that is not dismissible takes the Escape and does nothing: the one below stays open too.
    if (!$apply($mRepeat, e, []) && top.dismissible !== false) $mShut(top, true, true);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped an Escape: " + $errorText(err));
  }
}
// Whether an element beside the root matches `selector`: a layer of the
// page's own, open, neither in the root nor holding it (a page's drawer
// the island sits in is under the view's layers, not over them).
// With `islands`, a layer in another island's root is not the page's own:
// item 5's order decides between islands.
function $mForeign(selector, ok, islands) {
  try {
    const all = $apply($mQueryAll, $apply($mDocEl, $domDocument, []), [selector]);
    const n = $apply($domListLength, all, []);
    for (let i = 0; i < n; i++) {
      const el = $apply($domListItem, all, [i]);
      if (islands === true && $islandsElsewhere(el)) continue;
      if (!$mInside($domRoot, el) && !$mInside(el, $domRoot) && ok(el)) return true;
    }
  } catch (e) {
    // An engine without `:modal` (Safari before 15.6) cannot tell.
  }
  return false;
}
// The browser closed a dialog itself. Its `close` comes at the next frame,
// after its `toggle` where the browser fires one (either catches up).
function $mOnClose(target) {
  const info = $mInfo(target);
  if (info === null || info.layer === null || !info.layer.modal) return;
  $mSyncLayer(info);
}
// A layer or a details element changed by the browser's own hand.
function $mOnToggle(target) {
  const info = $mInfo(target);
  if (info === null) return;
  if (info.layer !== null) {
    $mSyncLayer(info);
    return;
  }
  if (info.tag !== "details") return;
  const open = $apply($mDetailsOpen, info.node, []);
  if (open === info.open) return;
  info.open = open;
  // The user closed it: what is open inside it closes too, reported.
  if (!open) $mShutInside(info.node, null, true);
  if ($mListens(info, "toggle")) $mEnqueue("toggle", info, "", open, "", null, 0, "");
}
// A layer is about to open or close by any hand: one the view owns shows
// only from now, and is held from now once it closes, so that no page
// style shows it in between.
function $mOnBeforeToggle(e, target) {
  const info = $mInfo(target);
  if (info === null || info.layer === null || $mNewState === undefined) return;
  const state = $apply($mNewState, e, []);
  if (state === "open") $mUnhold(info);
  else if (state === "closed" && info.layer.owned) $mHold(info);
}
// The field `info`, a popup, is the popup of, or null.
function $mFieldOf(info) {
  return info.popup ? $mAnchorEl(info) : null;
}
// Whether `el`, in the root, is or is in `info`'s anchor or one of its
// `popovertarget` buttons.
function $mPressedOn(info, anchor, el) {
  if (!$mInside($domRoot, el)) return false;
  if (anchor !== null && $mInside(anchor, el)) return true;
  const b = $apply($mClosest, el, ["[popovertarget]"]);
  if (b === null) return false;
  const t = $apply($domGetAttribute, b, ["popovertarget"]);
  return t !== null && t === $apply($domGetAttribute, info.node, ["id"]);
}
// A press in an open popup, while its field has focus, keeps focus in the
// field: a pick by pointer, as by Enter.
function $mOnMouseDown(e, target) {
  const info = $mUp(target, (i) => i.layer !== null && i.popup && i.layer.open);
  if (info === null) return;
  const field = $mFieldOf(info);
  if (field !== null && $mActiveEl() === field) $apply($mPrevent, e, []);
}
// Focus left an open popover for an element outside it: it closes, but a
// popup whose field took focus. A popup closes when focus leaves its field
// for an element outside both. Focus going nowhere (a click on
// nothing focusable, the window losing focus) closes none.
function $mOnFocusOut(e, target) {
  const to = $apply($mRelated, e, []);
  if (to === null || $mRefocusing) return;
  // A manual popover stays open as focus leaves it: only the view closes it.
  const info = $mUp(target, (i) => i.layer !== null && i.layer.kind === "popover" && i.layer.open && !i.layer.manual);
  // A press on its anchor, a menu's button, or on its `popovertarget`
  // button, is the click's to close it.
  // Safari focuses the nearest focusable ancestor of a pressed button, not
  // the button, so the press's own target counts too.
  const anchor = info === null ? null : $mAnchorEl(info);
  const pressed =
    $mPressing && info !== null && ($mPressedOn(info, anchor, to) || ($mDown !== null && $mPressedOn(info, anchor, $mDown)));
  if (info !== null && !$mInside(info.node, to) && !(info.popup && $mInside(anchor, to)) && !pressed) $mShut(info, false, true);
  for (let i = $mStack.n - 1; i >= 0; i--) {
    const x = $mStackAt(i);
    if (x === undefined || !x.popup || !x.layer.open) continue;
    const field = $mFieldOf(x);
    if ($mInside(field, target) && !$mInside(field, to) && !$mInside(x.node, to)) $mShut(x, false, true);
  }
}
function $mOnComposition(type, target) {
  const info = $mInfo(target);
  if (info === null || info.ctl === null) return;
  const c = info.ctl;
  c.composing = type === "compositionstart";
  if (c.composing || c.held === null) return;
  // The commit's own edit, if no input event brought it before its end.
  const dom = $mValueOf(info);
  const t = dom === c.seen ? c.held : $mRebase(c.seen, dom, c.held);
  if (dom !== c.seen) c.caret = $mAt;
  c.held = null;
  c.seen = t;
  if (t === dom) return;
  $mWrite(info, t);
  $mSelect(info, c.caret, c.caret);
}

// An element's own animation end (`ui.onAnimationEnd`), exactly once for each
// time it is listened for. The first frame after the listen decides whether
// the named animation runs on the element: if it does not (no such
// `animation-name`, a zero `animation-duration`, or reduced motion), that
// frame sends the end; else the browser's own animationend or animationcancel
// on the element itself does. "Runs" is the browser's own CSS animation of
// that name, running on the element (`getAnimations`). An animation that
// never ends (infinite, or paused later) sends no end, which is its nature. A bubbled one from a descendant, another
// name, or one after the listener went or the element died sends nothing.
const $mAnimationName = $mGetter($mProto("AnimationEvent"), "animationName");
const $mMediaMatches = $mGetter($mProto("MediaQueryList"), "matches");
const $mGetAnimations = $mMethod($mProto("Element"), "getAnimations");
const $mCssAnimP = $mProto("CSSAnimation");
const $mIsProtoOf = Object.prototype.isPrototypeOf;
const $mAnimationNameOf = $mGetter($mCssAnimP, "animationName");
const $mPlayState = $mGetter($mProto("Animation"), "playState");
const $mMatchMedia = typeof globalThis.matchMedia === "function" ? globalThis.matchMedia : null;
function $mAnimRuns(info, tok) {
  if ($mGetAnimations === null || $mAnimationNameOf === undefined || $mPlayState === undefined) return false;
  if ($mMatchMedia !== null && $mMediaMatches !== undefined) {
    const q = $apply($mMatchMedia, $mGlobal, ["(prefers-reduced-motion: reduce)"]);
    if ($apply($mMediaMatches, q, [])) return false;
  }
  // The element's own CSS animations, as the browser made them: none for
  // a name with no @keyframes, under display: none, or with no duration.
  const list = $apply($mGetAnimations, info.node, []);
  for (let i = 0; i < list.length; i++) {
    const a = list[i];
    // A transition or a script's animation is no CSSAnimation: its name getter would throw.
    if (!$apply($mIsProtoOf, $mCssAnimP, [a])) continue;
    if ($apply($mAnimationNameOf, a, []) === tok.name && $apply($mPlayState, a, []) === "running") return true;
  }
  return false;
}
function $mAnimDone(info, tok) {
  if (tok.done || info.dead || info.anim !== tok || !$mListens(info, "animationend")) return;
  tok.done = true;
  $mEnqueue("animationend", info, "", false, tok.name, null, 0, "");
}
function $mAnimWatch(info, name) {
  const tok = { __proto__: null, name, done: false };
  info.anim = tok;
  const check = () => {
    try {
      if (!tok.done && info.anim === tok && !info.dead && !$mAnimRuns(info, tok)) $mAnimDone(info, tok);
    } catch (e) {
      $domConsoleLine("lsc: the membrane dropped an animation's end: " + $errorText(e));
    }
  };
  if ($mFrame === null) check();
  else $apply($mFrame, $mGlobal, [check]);
}
function $mOnAnimationEnd(e, target) {
  const info = $mInfo(target);
  if (info === null || info.anim === null || $mAnimationName === undefined) return;
  if ($apply($mAnimationName, e, []) !== info.anim.name) return;
  $mAnimDone(info, info.anim);
}
// Whether a mounted form's trusted submit without an app `submit` listener may
// navigate as a browser-native POST to a path declared in `data-lsc-form-posts`.
function $mFormPostOk(info, e) {
  if (info === null || info.tag !== "form" || $mUrl === null || $mSubmitP === null || $mSubmitter === undefined) return false;
  if (!$apply($mIsProtoOf, $mSubmitP, [e]) || e.isTrusted !== true) return false;
  const n = info.node;
  if ($apply($mHasAttr, n, ["target"]) || $apply($mHasAttr, n, ["enctype"])) return false;
  if ($mLower($apply($domGetAttribute, n, ["method"]) || "") !== "post") return false;
  let raw = $apply($domGetAttribute, n, ["action"]);
  const sub = $apply($mSubmitter, e, []);
  if (sub !== null) {
    if ($apply($mHasAttr, sub, ["formtarget"]) || $apply($mHasAttr, sub, ["formenctype"])) return false;
    if ($apply($mHasAttr, sub, ["formmethod"]) && $mLower($apply($domGetAttribute, sub, ["formmethod"]) || "") !== "post") return false;
    if ($apply($mHasAttr, sub, ["formaction"])) raw = $apply($domGetAttribute, sub, ["formaction"]);
  }
  if (!raw) return false;
  const origin = $apply($mUrlOrigin, new $mUrl($apply($mDocUrl, $domDocument, [])), []);
  if (origin === "null") return false;
  const u = new $mUrl(raw, $apply($mBaseUri, $domDocument, []));
  const path = $apply($mUrlPath, u, []) + $apply($mUrlSearch, u, []);
  return $apply($mUrlHref, u, []) === origin + path && $mStarts(path, "/") && !$mStarts(path, "//") && $mGranted($mFormPosts, path);
}
// Rewrite a mounted form's rooted `<input type="radio">` entries back to
// their unprefixed `info.rn` names in place on `formdata`, preserving DOM
// entry order so native form POSTs and `new FormData(form)` match SSR while
// DOM radios stay isolated from outside page radio groups.
function $mOnFormData(e, target) {
  const info = $mInfo(target);
  if (info === null || info.tag !== "form" || $mFdEvP === null || $mFdEvData === undefined || $mFdForEach === null || $mFdDelete === null || $mFdAppend === null) return;
  if (!$apply($mIsProtoOf, $mFdEvP, [e])) return;
  const radios = $apply($mQueryAll, $domRoot, ['input[type="radio"][name]']);
  const map = $mMap();
  let any = false;
  for (let i = 0; i < $apply($domListLength, radios, []); i++) {
    const el = $apply($domListItem, radios, [i]);
    const ri = $mInfo(el);
    if (ri === null || ri.rn === undefined || !$apply($mInChecked, el, []) || $apply($mInForm, el, []) !== target || $apply($mMatches, el, [":disabled"])) continue;
    $mPut(map, $mRooted(ri.rn), { __proto__: null, rn: ri.rn, val: $apply($mInValue, el, []) });
    any = true;
  }
  if (!any) return;
  const fd = $apply($mFdEvData, e, []);
  const out = $mList();
  $apply($mFdForEach, fd, [(v, k) => {
    const hit = $mGet(map, k);
    let nk = k;
    if (hit !== undefined && hit.val === v) {
      $mDrop(map, k);
      nk = hit.rn;
    }
    $mAdd(out, { __proto__: null, k, nk, v });
  }]);
  for (let i = 0; i < out.n; i++) $apply($mFdDelete, fd, [$mGet(out.m, i).k]);
  for (let i = 0; i < out.n; i++) {
    const row = $mGet(out.m, i);
    $apply($mFdAppend, fd, [row.nk, row.v]);
  }
}
function $mHandle(e) {
  let type = "";
  try {
    type = $apply($mType, e, []);
    const target = $apply($mTarget, e, []);
    if (type === "click") {
      $mNoteControl(target);
      $mOnClick(e, target);
      $copyClick(target);
    } else if (type === "input" || type === "change") $mOnInput(type, target, e);
    else if (type === "submit") {
      const info = $mInfo(target);
      if (info !== null && $mListens(info, "submit")) {
        $apply($mPrevent, e, []);
        $mEnqueue("submit", info, "", false, "", null, 0, "");
      } else {
        let ok = false;
        try {
          ok = $mFormPostOk(info, e);
        } catch (_) {}
        if (!ok) $apply($mPrevent, e, []);
      }
    } else if (type === "formdata") $mOnFormData(e, target);
    else if (type === "paste") $mOnPaste(e, target);
    else if (type === "keydown") {
      $mNoteControl(target);
      $mOnKey(e, target, false);
    } else if (type === "animationend" || type === "animationcancel") $mOnAnimationEnd(e, target);
    else if (type === "close") $mOnClose(target);
    else if (type === "cancel") {
      // A modal that is not dismissible takes no close request of the browser's own.
      const info = $mInfo(target);
      if (info !== null && info.layer !== null && info.dismissible === false) $apply($mPrevent, e, []);
    } else if (type === "toggle") $mOnToggle(target);
    else if (type === "beforetoggle") $mOnBeforeToggle(e, target);
    else if (type === "focus" || type === "blur") $mOnFocus(type, target);
    else if (type === "focusout") $mOnFocusOut(e, target);
    else if (type === "mousedown") $mOnMouseDown(e, target);
    else if (type === "error") {
      const info = $mInfo(target);
      if (info !== null && info.native !== null) {
        const path = info.native;
        info.native = null;
        $mLoadImage(info, path);
      }
    }
    else $mOnComposition(type, target);
  } catch (err) {
    $domConsoleLine("lsc: the membrane dropped a " + type + " event: " + $errorText(err));
  }
}

// The visibility runtime's entries (jsgen-runtime-visible.js), which set
// this once it loads; null on a page whose code calls neither
// `ui.onVisible` nor `ui.scrollRoot`, which carries none of it
// (node_build.lsc), where a patch that listens for visibility is refused.
let $vRun = null;
const $vMissing = "ui.onVisible needs lsc's visibility runtime, which a page carries only when its code calls ui.onVisible";

// The scroll runtime's entries (jsgen-runtime-scroll.js), which set `$sRun`
// once it loads; null on a page whose code makes no `ui.Scrolled`,
// `ui.AnchorEnd` or `ui.ScrollTo`, where a patch that listens for a scroll
// is refused.
let $sRun = null;

// The pointer runtime's entries (jsgen-runtime-pointer.js), which set `$uRun`
// once it loads; null on a page whose code never calls `ui.onPointer`, where
// a patch that listens for a pointer event is refused, as any event lsc/ui
// does not deliver is.
let $uRun = null;

// The files runtime's entries (jsgen-runtime-files.js), which set `$fRun`
// once it loads; null on a page whose code never references `ui.onFiles` (a
// `ui.fileInput`), where an input of type file, its accept, capture and
// multiple, and a files listener are refused.
let $fRun = null;
// The caret runtime's entries (jsgen-runtime-caret.js), which set `$cRun`
// once it loads; null on a page whose code never references `ui.onInput`
// (no text field listens for input) or a builder's `selection:`, whose
// records carry no selection and which takes no `range` patch.
let $cRun = null;

// The drag runtime's entries (jsgen-runtime-drag.js), which set this
// once it loads; null on a page whose code makes no `ui.Drag`, which
// carries none of it (node_build.lsc), where a patch that listens for a
// drag is refused.
let $gRun = null;

// The SVG attribute value check: `$mValueProblem` (the extra arguments are
// ignored) until the geometry runtime (jsgen-runtime-geometry.js) replaces it
// on a page whose code references `ui.svgAttr`, which takes a path's d and a
// polygon's or polyline's points to 262144 bytes and asks `$mValueProblem` for
// the rest.
let $kRun = $mValueProblem;
const $gMissing = "a drag needs lsc's drag runtime, which a page carries only when its code makes a ui.Drag";

// Mounting (j1 item 2): the controls the user typed into before the app
// mounted, and the declared image paths the paint shows (`$mPainted`),
// then the server's first paint goes. A field of a component
// instance's (its id `lsc-<root>-<mount>-<id>`) is kept only when the
// paint's print of its instances, its `<!--lsc-parts <print>-->`, is the
// first list's (`parts`): where the server's instances are not the
// browser's, the same id may be another instance's field.
function $mMount(parts) {
  const typed = $mMap();
  let paint = "";
  for (let n = $apply($mFirst, $domRoot, []); n !== null; n = $apply($mNext, n, [])) {
    if ($apply($mNodeType, n, []) !== 8) continue;
    const said = $apply($mData, n, []);
    if ($mStarts(said, "lsc-parts ")) {
      paint = $mCut(said, 10);
      break;
    }
  }
  const instances = paint === parts;
  const all = $apply($mQueryAll, $domRoot, ["input, textarea"]);
  const count = $apply($domListLength, all, []);
  const active = $mActiveEl();
  for (let i = 0; i < count; i++) {
    const el = $apply($domListItem, all, [i]);
    const id = $apply($domGetAttribute, el, ["id"]);
    if (typeof id !== "string" || !$mStarts(id, $mPrefix)) continue;
    if (!instances && $mIsDigit($mCodeAt(id, $mPrefix.length))) continue;
    const area = $apply($domLocalName, el, []) === "textarea";
    const kind = area ? "textarea" : $apply($mInType, el, []);
    if (!area && !$mCarriesType(kind)) continue;
    // A field whose autocomplete asks for a card, a password, a one-time
    // code or a passkey, which a server's page may draw (lib/ui/check.lsc's
    // nativeProblem), or is outside the standard's autofill grammar: what
    // it holds never moves into the app's loop.
    const fill = $apply($domGetAttribute, el, ["autocomplete"]);
    if (typeof fill === "string" && !$mAutocompleteOk(fill)) continue;
    const value = $apply(area ? $mAreaValue : $mInValue, el, []);
    const edited = value !== $mShownDefault(el, area, kind);
    // A field the user typed into, or is in: its text, or its focus, is kept.
    if (!edited && el !== active) continue;
    $mPut(typed, id, {
      __proto__: null,
      kind,
      value,
      edited,
      focus: el === active,
      start: $apply(area ? $mAreaStart : $mInStart, el, []),
      end: $apply(area ? $mAreaEnd : $mInEnd, el, []),
    });
  }
  // The root's box, fixed before the paint goes (j1 item 2): the display
  // it has now, with the server's paint in it, which `$mRootPlaceProblem`
  // found clipped just before. Its transitions stopped before the check,
  // so none keeps an old value; a display off the list, which nothing
  // should give between that check and here, becomes a block.
  const rootStyle = $apply($mStyle, $domRoot, []);
  let display = $mRootDisplay($domRoot);
  if (!$mHas($mRootDisplays, display)) display = "block";
  $apply($mSetProp, rootStyle, ["display", display, "important"]);
  $apply($mSetProp, rootStyle, ["contain", "paint", "important"]);
  $apply($mSetProp, rootStyle, ["overflow-clip-margin", "0px", "important"]);
  $apply($mSetProp, rootStyle, ["filter", "none", "important"]);
  $apply($mSetProp, rootStyle, ["-webkit-box-reflect", "none", "important"]);
  $apply($mSetProp, rootStyle, ["clip-path", "inset(0)", "important"]);
  const imgs = $apply($mQueryAll, $domRoot, ["img[src^='/']"]);
  for (let i = 0; i < $apply($domListLength, imgs, []); i++) {
    // Only an image that loaded or still loads: one the paint could not
    // show (a CSP refusal, a 404) goes straight to `fetch`.
    const img = $apply($domListItem, imgs, [i]);
    const src = $apply($domGetAttribute, img, ["src"]);
    const shows = !$apply($mImgDone, img, []) || $apply($mImgWidth, img, []) > 0;
    if (shows && !$mStarts(src, "//") && $mGranted($mImages, src)) $mPut($mPainted, src, true);
  }
  // The files the user chose in the paint (jsgen-runtime-files.js).
  if ($fRun) $fRun.mount(instances);
  $apply($domReplaceChildren, $domRoot, []);
  if (!$mListening) {
    $mListening = true;
    $mEachWord("click input change submit formdata keydown paste animationend animationcancel", (t) => {
      $islandListen($domRoot, t, $mHandle);
      return true;
    });
    // These do not bubble, or must be seen before the page's own.
    $mEachWord("cancel close toggle beforetoggle focus blur focusout mousedown compositionstart compositionend error", (t) => {
      $islandListen($domRoot, t, $mHandle, true);
      return true;
    });
    // Escape and presses, wherever focus or the pointer is: a modal's
    // backdrop, and the body that focus falls to, are outside the root.
    // First, in the capture phase, the app takes what waits ($pageCatchUp).
    $islandListen($domDocument, "keydown", $pageCatchUp, true);
    $islandListen($domDocument, "keydown", $mOnEscape);
    $islandListen($domDocument, "keydown", $mOnPageKey);
    $islandListen($domDocument, "pointerdown", $mOnPress, true);
    $islandListen($domDocument, "pointerup", $mOnRelease, true);
    $islandListen($domDocument, "pointercancel", $mOnRelease, true);
    // A page sheet's press outside and focus.
    if ($qRun !== null) $qRun.mount();
  }
  $mMounted = true;
  $mEverMounted = true;
  return typed;
}
// Gives each typed value to the new field with the same id, and the focus
// and a text field's selection back (j1 item 2). The field is the one the page holds
// under that id, so ids the list set twice or cleared cannot point
// elsewhere.
function $mHydrate(typed) {
  $apply($mapForEachFn, typed, [
    (t, domId) => {
      const node = $apply($domById, $domDocument, [domId]);
      const info = node === null || !$mInside($domRoot, node) ? null : $mInfo(node);
      if (info === null || info.dead || info.ctl === null) return;
      // The new field takes what the paint's did only where it is the same
      // kind of field: a text field (or a textarea) for a text field, and
      // the same type for a date, a time or a number. A text typed into a
      // text field never goes into a number field, which would hold
      // nothing while the app was told the text.
      const kind = info.tag === "textarea" ? "textarea" : $mInputType(info);
      if (!$mCarriesType(kind) && kind !== "textarea") return;
      if (kind !== t.kind && !($mTextKind(kind) && $mTextKind(t.kind))) return;
      const c = info.ctl;
      const drawn = $mValueOf(info);
      if (t.edited) $mWrite(info, t.value);
      // A value the field cleans to another (a date it cannot read, a
      // textarea's lines in a one-line field) is not what the user typed:
      // the app is not told it, and the field shows what the app drew.
      if (t.edited && $mValueOf(info) !== t.value) $mWrite(info, drawn);
      else if (t.edited) {
        c.seen = t.value;
        // A typed field (a date, a number) the app hears only on `change`
        // gets its value as a change, as committing it would have sent.
        const type = $mListens(info, "input") ? "input" : !$mIsText(info) && $mListens(info, "change") ? "change" : "";
        if (type !== "") {
          c.seq++;
          $mEnqueue(type, info, t.value, false, "", null, c.seq, c.base);
          c.base = t.value;
        }
      }
      if (t.focus) {
        $mFocusOn(info.node);
        if ($mIsText(info)) $mSelect(info, t.start, t.end);
      }
    },
  ]);
}

// Patch lists (j1's Scope and item 2).
const $mOps = $mNames(
  "create createText text attr clear style unstyle listen unlisten value checked indeterminate insert move remove focus " +
    "showModal close showPopover hidePopover showSheet hideSheet parts"
);
// The kind of layer a layer op opens or closes.
function $mOpKind(op) {
  if (op === "showModal" || op === "close") return "dialog";
  if (op === "showPopover" || op === "hidePopover") return "popover";
  return op === "showSheet" || op === "hideSheet" ? "sheet" : "";
}
function $mId(x) {
  if (typeof x === "bigint") return x >= 0n && x <= 2147483647n ? $Number(x) : -1;
  return typeof x === "number" && $isInteger(x) && x >= 0 && x <= 2147483647 ? x : -1;
}
// The list as checked so far, before any of it applies: the nodes it
// made, where it put nodes and which it removed, so that each patch is
// checked against the tree it will find. An entry is the membrane's
// record of a mounted node, a record of one the list makes, or
// `$mRootEnt` for the root.
const $mRootEnt = { __proto__: null, tag: "#root" };
function $mPlan() {
  return {
    __proto__: null,
    ids: $mMap(),
    parents: $mMap(),
    removed: $mMap(),
    pops: $mMap(),
    sheets: $mMap(),
    parts: "",
  };
}
// The entry `e` is in as the list stands, or null when it is in none.
function $mPlanParent(plan, e) {
  if (e === $mRootEnt) return null;
  if ($mHas(plan.parents, e)) return $mGet(plan.parents, e);
  if (e.made === true) return null;
  const p = $apply($mParent, e.node, []);
  if (p === null) return null;
  return p === $domRoot ? $mRootEnt : $mInfo(p);
}
// Whether the list removed `e`, or a node it is in.
function $mPlanGone(plan, e) {
  for (let at = e; at !== null; at = $mPlanParent(plan, at)) {
    if ($mHas(plan.removed, at)) return true;
  }
  return false;
}
// The entry `id` names as the list stands, or null for none: a removed
// node's id, and each id below it, is free for a `create`.
function $mPlanAt(plan, id) {
  if (id === 0) return $mRootEnt;
  let e;
  if ($mHas(plan.ids, id)) e = $mGet(plan.ids, id);
  else {
    const info = $mGet($mById, id);
    e = info === undefined ? null : info;
  }
  return e === null || $mPlanGone(plan, e) ? null : e;
}
// Whether `e` is under the root as the list stands: a layer opens only
// there (the browser throws for one that is not in the page).
function $mPlanPlaced(plan, e) {
  for (let at = e; at !== null; at = $mPlanParent(plan, at)) {
    if (at === $mRootEnt) return true;
  }
  return false;
}
// One patch, the list's `i`th, read once into the membrane's own record,
// then checked against `plan`, which it updates; gives the record, or a
// String that says what is wrong.
function $mRead(r, plan, i) {
  if (r === null || typeof r !== "object") return "is not a patch";
  const o = {
    __proto__: null,
    op: r.op,
    id: $mId(r.id),
    parent: $mId(r.parent),
    before: $mId(r.before),
    name: r.name,
    value: r.value,
  };
  if (typeof o.op !== "string" || !$mHas($mOps, o.op)) return "is no patch the membrane knows";
  if (o.id < 0 || o.parent < 0 || o.before < 0) return "has an id that is not a whole number from 0 to 2147483647";
  if (typeof o.name !== "string" || typeof o.value !== "string") return "has a name or value that is not a String";
  const op = o.op;
  if (op === "parts") {
    // The print of the instances the first list mounts (`$mMount`): its
    // first patch, on the root, once a page load, a reset or not.
    if ($mEverMounted || i !== 0) return "gives a print where only the page's first list may, as its first patch";
    if (o.id !== 0 || o.parent !== 0 || o.before !== 0 || o.name !== "") return "gives a print with an id, parent, before or name: a print has only a value";
    if (o.value.length !== 16 || !$mAll(o.value, (k) => $mIsDigit(k) || (k >= 97 && k <= 102))) {
      return "gives a print that is not 16 hex digits";
    }
    plan.parts = o.value;
    return o;
  }
  const e = $mPlanAt(plan, o.id);
  if (op === "create" || op === "createText") {
    if (o.id === 0 || e !== null) return "takes an id that is in use";
    if (op === "create" && !$mHas($mHtmlTags, o.name) && !$mHas($mSvgInner, o.name)) {
      return "makes <" + o.name + ">, which is not an element lsc/ui allows";
    }
    $mPut(plan.ids, o.id, { __proto__: null, made: true, tag: op === "create" ? o.name : "" });
    $mDrop(plan.pops, o.id);
    $mDrop(plan.sheets, o.id);
    return o;
  }
  if (e === null) return "names no mounted node";
  const tag = e.tag;
  if (op === "remove") {
    if (e === $mRootEnt) return "removes the root";
    $mPut(plan.removed, e, true);
    $mPut(plan.ids, o.id, null);
    return o;
  }
  if (op === "insert" || op === "move") {
    if (e === $mRootEnt) return "moves the root";
    const parent = $mPlanAt(plan, o.parent);
    if (parent === null || parent.tag === "") return "puts a node into no element";
    for (let at = parent; at !== null; at = $mPlanParent(plan, at)) {
      if (at === e) return "puts a node into itself";
    }
    if (o.before !== 0) {
      const before = $mPlanAt(plan, o.before);
      if (before === null || before === e || $mPlanParent(plan, before) !== parent) {
        return "puts a node before one that is not in the same parent";
      }
    }
    const into = parent.tag;
    if ($mHas($mVoid, into) || into === "textarea") return "puts a node into <" + into + ">, which holds none";
    const inSvg = into === "svg" || $mHas($mSvgInner, into);
    if (inSvg !== $mHas($mSvgInner, tag)) {
      return inSvg ? "an svg holds only path, g, circle, ellipse, rect, line, polyline and polygon" : "<" + tag + "> belongs inside an svg";
    }
    $mPut(plan.parents, e, parent);
    return o;
  }
  if (op === "text") return tag === "" ? o : "sets text on an element";
  if (tag === "" || tag === "#root") return "applies to " + (tag === "" ? "a text node" : "the root");
  const svg = $mIsSvg(tag);
  let problem = "";
  if (op === "attr" || op === "clear") {
    if (o.name === "popover") $mPut(plan.pops, o.id, op === "attr");
    if (o.name === "sheet") $mPut(plan.sheets, o.id, op === "attr");
    if (op === "attr") problem = $mAttrProblem(tag, o.name, o.value);
    else if (!svg && o.name !== $mLower(o.name)) problem = "clears " + o.name + ": an HTML attribute's name is lowercase";
    else if (o.name === "rel" || o.name === "referrerpolicy") problem = o.name + " is the membrane's";
  } else if (svg && !(tag === "svg" && (op === "style" || op === "unstyle"))) problem = "an svg element takes no " + op;
  else if (op === "style" || op === "unstyle") {
    // The svg itself takes a style, but not the opacity its
    // attributes refuse.
    if (o.name === "--lsc-drag" || o.name === "--lsc-drag-progress") problem = "style " + o.name + " is the membrane's, which writes it for a ui.drag";
    else if (!$mStylePropOk(o.name) || (svg && o.name === "opacity")) problem = "style " + o.name + " is not a property lsc/ui allows";
    else if (op === "style") {
      const p = $mValueProblem(o.value, false);
      if (p !== "") problem = "style " + o.name + " \"" + o.value + "\" " + p;
      else if (o.name === "object-fit" && !$mObjectFitOk(o.value))
        problem = "style object-fit \"" + o.value + "\" is fill, contain, cover, none, scale-down, a CSS global keyword or var(--...)";
      else if (o.name === "object-position" && !$mObjectPositionOk(o.value))
        problem = "style object-position \"" + o.value + "\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)";
      else if (o.name === "touch-action" && !$mTouchActionOk(o.value))
        problem = "style touch-action \"" + o.value + "\" is auto, none, manipulation, or pan-x, pan-left or pan-right, pan-y, pan-up or pan-down and pinch-zoom between spaces";
    }
  } else if (op === "unlisten" && (o.name === "lsc-drag" || $mStarts(o.name, "lsc-snap-"))) {
    // An unlisten carries no spec: taking a drag off is always allowed on
    // the tags that may hold one.
    problem = $gRun === null ? $gMissing : $gRun.tagProblem(tag);
  } else if (op === "listen" || op === "unlisten") problem = op === "unlisten" && (o.name === "animationend" || o.name === "lsc-visible" || (o.name === "lsc-keycopy" && o.value === "")) ? "" : $mEventProblem(tag, o.name, o.value);
  else if (op === "value") problem = $mHas($mControls, tag) ? "" : "value is a control's";
  else if (op === "checked" || op === "indeterminate") problem = tag !== "input" ? (op === "checked" ? "checked is a box's" : "indeterminate is only for a checkbox") : o.value === "true" || o.value === "false" ? "" : op + " is true or false";
  else if (op === "showModal" || op === "close") problem = tag === "dialog" ? "" : op + " is a dialog's";
  else if (op === "showPopover" || op === "hidePopover" || op === "showSheet" || op === "hideSheet") {
    const kind = $mOpKind(op);
    const marks = kind === "popover" ? plan.pops : plan.sheets;
    const is = $mHas(marks, o.id) ? $mGet(marks, o.id) : e.made !== true && e.layer !== null && e.layer.kind === kind;
    if (tag === "dialog") problem = op + " is not a dialog's: a dialog opens with showModal";
    else if (!is) problem = op + " is a " + kind + "'s: set " + kind + " first";
    else if (op === "showPopover" && e.made !== true && e.hint === true) problem = "a hint shows on hover and focus, never by showPopover";
  }
  if (problem === "" && (op === "showModal" || op === "showPopover" || op === "showSheet") && !$mPlanPlaced(plan, e)) {
    problem = "opens a layer that is not in the view";
  }
  return problem === "" ? o : problem;
}

function $mDescribe(i, r) {
  let op = "?";
  try {
    if (r !== null && typeof r === "object" && typeof r.op === "string") op = r.op;
  } catch (e) {
    // A patch that cannot be read is named by its place alone.
  }
  return "the membrane refused patch " + $String(i) + " (" + op + ")";
}

// Applies one checked patch.
function $mApply(o) {
  const op = o.op;
  if (op === "parts") return;
  if (op === "create") {
    const svg = $mIsSvg(o.name);
    const node = svg
      ? $apply($mCreateElNS, $domDocument, [$mSvgNs, o.name])
      : $apply($mCreateEl, $domDocument, [o.name]);
    $mAdopt(o.id, node, o.name);
    return;
  }
  if (op === "createText") {
    $mAdopt(o.id, $apply($domCreateText, $domDocument, [o.value]), "");
    return;
  }
  const info = o.id === 0 ? null : $mGet($mById, o.id);
  if (info === undefined) throw new $ErrorCtor("node " + $String(o.id) + " is gone");
  if (op === "insert" || op === "move") {
    const parent = o.parent === 0 ? $domRoot : $mGet($mById, o.parent);
    const before = o.before === 0 ? null : $mGet($mById, o.before);
    if (parent === undefined || before === undefined) throw new $ErrorCtor("a node it names is gone");
    const into = o.parent === 0 ? $domRoot : parent.node;
    const at = before === null ? null : before.node;
    if (at !== null && $apply($mParent, at, []) !== into) throw new $ErrorCtor("the node it goes before is elsewhere");
    if (op === "move") $mMove(into, info.node, at);
    else $apply($mInsert, into, [info.node, at]);
    return;
  }
  const n = info.node;
  if (op === "remove") {
    const parent = $apply($mParent, n, []);
    if (parent !== null) $apply($mRemoveChild, parent, [n]);
    $mForget(n);
  } else if (op === "text") $apply($mSetData, n, [o.value]);
  else if (op === "attr") $mSetAttr(info, o.name, o.value);
  else if (op === "clear") $mClearAttr(info, o.name);
  else if (op === "style") {
    // A margin the view sets on a placed popover comes in the render that
    // takes its anchor away (check.lsc refuses it beside one): placement
    // gives way first, so that its later clear keeps the view's margin.
    // An inset the same.
    if (info.layer !== null && info.layer.placed && ($mStarts(o.name, "margin") || $mHas($mInsets, o.name))) $mUnplace(info);
    $apply($mSetProp, $mStyleOf(info), [o.name, o.value]);
  }
  else if (op === "unstyle") $apply($mRemoveProp, $mStyleOf(info), [o.name]);
  else if (op === "listen" || op === "unlisten") {
    const keyed = o.name === "keydown";
    if (keyed && info.keys === null) info.keys = $mMap();
    if (!keyed && info.events === null) info.events = $mMap();
    const m = keyed ? info.keys : info.events;
    const k = keyed ? o.value : o.name;
    if (op === "unlisten") $mDrop(m, k);
    else $mPut(m, k, keyed ? $mKeySpec(o.value) : o.value);
    if (keyed) {
      let some = false;
      $apply($mapForEachFn, info.keys, [(x) => (some = some || x.page)]);
      if (some) $mPut($mPages, info.id, info.node);
      else $mDrop($mPages, info.id);
    }
    if (o.name === "animationend") {
      if (op === "unlisten") info.anim = null;
      else $mAnimWatch(info, o.value);
    }
    if (o.name === "lsc-drag") {
      if (op === "unlisten") $gRun.drop(info);
      else $gRun.listen(info, o.value);
    }
    if (($sRun && $sRun.listen(info, o.name, o.value, op)) || ($uRun && $uRun.listen(info, o.name, o.value, op)) || ($fRun && $fRun.listen(info, o.name, o.value, op))) {
    } else if (o.name === "lsc-visible") {
      if (op === "unlisten") {
        if ($vRun !== null) $vRun.drop(info);
      } else $vRun.listen(info, o.value);
    } else if (o.name === "lsc-root") {
      if ($vRun !== null) $vRun.rootSet(info, op !== "unlisten");
    }
  } else if (op === "value") $mSetValue(info, o.value);
  else if (op === "checked") $mSetChecked(info, o.value);
  else if (op === "indeterminate") $mSetIndeterminate(info, o.value);
  // U4: focus moves only from the root, the body or nowhere.
  else if (op === "focus") {
    if ($mFocusFree()) $mFocusOn(n);
  }
  else {
    const L = info.layer;
    if (L === null || L.kind !== $mOpKind(op)) throw new $ErrorCtor("<" + info.tag + "> is no such layer");
    // A layer op makes the layer the view's, but the close
    // sent once when it loses its `ui.open`, which gives it back to the
    // page: shown as the page shows it, once closed.
    L.owned = o.name !== "release";
    if (op === "showModal" || op === "showPopover" || op === "showSheet") $mOpen(info);
    else {
      $mShut(info, true, false);
      if (L.owned) $mHold(info);
      else $mFree(info);
    }
  }
}

// Applies one patch list (`lsc/ui`'s `List<Patch>`): `null`, or a String
// that says what was refused. A list refused at its check changes
// nothing (but that the first one stops the root's transitions); one that
// fails as it applies (a DOM call that throws) stops there, and settles
// what it applied as a whole list does.
function $domPatch(patches) {
  if ($domRoot === null) return "the page granted no root";
  if (!$mReady) return "this browser lacks a DOM feature the membrane needs";
  // U4: none while one applies, and none once `main`
  // failed, so the root keeps its last view.
  if ($domState === 3) return "the page's main failed, so its root keeps its last view";
  if ($mApplying) return "a patch list is being applied";
  $mApplying = true;
  try {
    return $mPatchList(patches);
  } finally {
    $mApplying = false;
  }
}
function $mPatchList(patches) {
  if ($mRootName === null) {
    return "the root's id is not 1 to 64 of A-Z a-z 0-9 _, which a patch list's ids are prefixed with";
  }
  // The page may have moved the root, or restyled it, since `main`.
  // Before the first list the root's transitions stop (a transition
  // outranks `!important`), so that the display checked here, which
  // stopping one can change, is the one mount keeps.
  if (!$mMounted) $apply($mSetProp, $apply($mStyle, $domRoot, []), ["transition", "none", "important"]);
  const place = $mRootPlaceProblem($domRoot);
  if (place !== "") return place;
  if (!$isArray(patches)) return "the patch list is not a List";
  const n = patches.length;
  const plan = $mPlan();
  const checked = $mMap();
  for (let i = 0; i < n; i++) {
    let o;
    try {
      o = $mRead(patches[i], plan, i);
    } catch (e) {
      o = "cannot be read: " + $errorText(e);
    }
    if (typeof o === "string") return $mDescribe(i, patches[i]) + ": " + o;
    $mPut(checked, i, o);
  }
  const typed = $mMounted ? null : $mMount(plan.parts);
  $mInPatch = true;
  $mPatchProblem = "";
  try {
    let i = 0;
    // A layer a patch opens is placed as it applies, and its placed record
    // is of this list's render, which counts after the loop: it waits, so
    // the records stay in the order of their renders. The other records a
    // patch enqueues as it applies, a catch-up of the user's own act among
    // them, are of the render before the list.
    $mWait = [];
    for (; i < n; i++) {
      try {
        $mApply($mGet(checked, i));
      } catch (e) {
        $mPatchProblem = "the membrane stopped at patch " + $String(i) + ": " + $errorText(e);
        break;
      }
    }
    $mRenders++;
    for (let k = 0; k < $mWait.length; k++) $mEnqueue("placed", $mWait[k][0], $mWait[k][1], false, "", null, 0, "");
    $mWait = $mWaitOpen = null;
    // The server's paint is gone either way; its typed text is kept.
    if (typed !== null) $mHydrate(typed);
    // The patches before a stop hold, so a list settles as any list does,
    // stopped or not: the layers (a sheet's new frame children, placement,
    // and an open modal the page does not draw; a failed move closed what
    // it took), then the drag, visibility and files parts, so a new file
    // input sends its first record and an asked edit runs now, not at the
    // next list. A stop is the list's result, whatever comes after it.
    try {
      $mSettle();
    } catch (e) {
      if (i === n) $mPatchProblem = "the membrane could not settle the layers: " + $errorText(e);
    }
    if ($gRun !== null) $gRun.afterRender();
    if ($vRun !== null) $vRun.refresh();
    if ($fRun) $fRun.settle();
    return $mPatchProblem === "" ? null : $mPatchProblem;
  } finally {
    $mInPatch = false;
    $mWait = null;
    $mPatchProblem = "";
  }
}
