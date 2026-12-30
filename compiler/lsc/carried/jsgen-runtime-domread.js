// ---------------------------------------------------------------------
// `dom.read`: a callable's read-only
// view of the page's document, which only a build with `--callable` may
// name. A build carries this file only when its code calls one of these
// functions (node_build.lsc, `jsDomReadEntries`) or tests a value for
// `dom.Node` (`$readHasInstance, $domReadNode`). Nothing here writes,
// dispatches an event, focuses, scrolls, fetches or navigates, and nothing
// runs at load but the captures below and the check that the viewport's
// getters exist: no page boot, no `import.meta`. The last section's `watch`
// and `after` listen and set timers, which only the callable's own calls
// start.
//
// Every DOM method and getter this file reads is captured once, as it
// loads, and called through `$apply`: the queries, `matches`, `closest`,
// `getAttribute`, `getClientRects`, the `textContent`, `parentElement`,
// `nodeType`, `localName`, the `value` of an input, a textarea and a select,
// `NodeList.length`, `DOMRectList.length` and `DOMRectReadOnly`
// getters, `isConnected`, `checkVisibility` and the viewport's size. A page script that later replaces any
// of them changes nothing a callable reads. An element is told by its
// captured `nodeType` (1), never by `instanceof`, which a page can bend with
// `Symbol.hasInstance`. A selector is always a string constant of the
// callable's source (typer_operations.lsc, `domReadSelectorAt`); one the
// browser cannot parse throws its `SyntaxError`, as the call's failure.

const $readDocument = document;
const $readQueryAll = Document.prototype.querySelectorAll;
const $readQueryOne = Element.prototype.querySelector;
const $readMatchesFn = Element.prototype.matches;
const $readClosestFn = Element.prototype.closest;
const $readAttribute = Element.prototype.getAttribute;
const $readRects = Element.prototype.getClientRects;
// `is dom.Node` (js.lsc, `jsClassTestOf`) tests through these, as
// `$apply($readHasInstance, $domReadNode, [v])`: the captured `Node` and
// the captured `Function.prototype[Symbol.hasInstance]`, so neither a
// replaced `window.Node` nor a `Node[Symbol.hasInstance]` a page defines
// changes the answer (`Node.prototype` itself cannot be replaced).
const $domReadNode = Node;
const $readHasInstance = Function.prototype[Symbol.hasInstance];
const $readTextGet = Object.getOwnPropertyDescriptor(Node.prototype, "textContent").get;
const $readParentGet = Object.getOwnPropertyDescriptor(Node.prototype, "parentElement").get;
const $readNodeTypeGet = Object.getOwnPropertyDescriptor(Node.prototype, "nodeType").get;
// `dom.read.value`: the kind of a form control is told by its captured
// `localName`, never by `instanceof`, and its live value is read by the
// getter of its own prototype, as `$readValueGetters` maps them.
const $readLocalNameGet = Object.getOwnPropertyDescriptor(Element.prototype, "localName").get;
const $readValueGetters = {
  input: Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").get,
  textarea: Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").get,
  select: Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").get,
};
const $readListLength = Object.getOwnPropertyDescriptor(NodeList.prototype, "length").get;
const $readRectsLength = Object.getOwnPropertyDescriptor(DOMRectList.prototype, "length").get;
const $readRectAt = DOMRectList.prototype.item;
const $readRectGet = (name) => Object.getOwnPropertyDescriptor(DOMRectReadOnly.prototype, name).get;
const $readRectWidth = $readRectGet("width");
const $readRectHeight = $readRectGet("height");
const $readRectLeft = $readRectGet("left");
const $readRectTop = $readRectGet("top");
const $readRectRight = $readRectGet("right");
const $readRectBottom = $readRectGet("bottom");
const $readListItem = NodeList.prototype.item;
const $readWidthGet = Object.getOwnPropertyDescriptor(globalThis, "innerWidth")?.get;
const $readHeightGet = Object.getOwnPropertyDescriptor(globalThis, "innerHeight")?.get;
// No ambient fallback: a world without the viewport's getters is no page
// this runtime reads.
if (typeof $readWidthGet !== "function" || typeof $readHeightGet !== "function") {
  throw new TypeError("dom.read needs a window's innerWidth and innerHeight");
}
const $readStrSlice = String.prototype.slice;
const $readCharCode = String.prototype.charCodeAt;

// The most nodes `dom.read.all` gives. The harm it prevents: one mutation
// batch on a huge document costing the page unbounded work and memory.
// What matched beyond it is counted in `dropped`, which the source sees
// (a caller's wrapper latches it as a failure, never as no match).
const $readMaxNodes = 512;

// The most UTF-16 code units of text `dom.read.text` gives: 64 Ki, cut
// before a surrogate pair rather than through it. The harm it prevents:
// copying an unbounded string on each batch. A cut text says `clipped`,
// and an exact match treats it as no match.
const $readMaxText = 65536;

// Whether `n` is an element, by its captured `nodeType`.
function $readIsElement(n) {
  return $apply($readNodeTypeGet, n, []) === 1;
}

// The element `n` is, or the element that holds it (a text node's
// parent), or null.
function $readElementOf(n) {
  if ($readIsElement(n)) return n;
  return $apply($readParentGet, n, []);
}

// `dom.read.all(selector)`: `querySelectorAll` on the document, the first
// 512 matches in document order, and how many more matched.
function $domReadAll(selector) {
  const list = $apply($readQueryAll, $readDocument, [selector]);
  const count = $apply($readListLength, list, []);
  const kept = count < $readMaxNodes ? count : $readMaxNodes;
  const nodes = [];
  for (let i = 0; i < kept; i++) nodes.push($apply($readListItem, list, [i]));
  const o = new $Struct("dom.Found");
  o.nodes = nodes;
  // An int field of a built-in struct is a `bigint`, as the compiler reads it
  // (`Port`'s is): a `number` here throws in the source's arithmetic.
  o.dropped = $BigInt(count - kept);
  return o;
}

// A `dom.Text` of `whole`, cut to `$readMaxText` code units as `text` and
// `value` both give it.
function $readClipped(whole) {
  let text = whole;
  let clipped = false;
  if (whole.length > $readMaxText) {
    let cut = $readMaxText;
    const last = $apply($readCharCode, whole, [cut - 1]);
    if (last >= 0xd800 && last <= 0xdbff) cut -= 1;
    text = $apply($readStrSlice, whole, [0, cut]);
    clipped = true;
  }
  const o = new $Struct("dom.Text");
  o.text = text;
  o.clipped = clipped;
  return o;
}

// `dom.read.text(n)`: the node's `textContent`, at most 64 Ki code units:
// for an element, the text of all its descendants; for a Text node, its own
// text, which is what a selector such as `.bubble-text` then reads.
function $domReadText(n) {
  return $readClipped($apply($readTextGet, n, []) ?? "");
}

// `dom.read.value(n)`: the live `.value` of an input, a textarea or a
// select, which is what a user typed or a script set (the attribute is only
// its default), clipped as `text` is; null for any other node. It reads
// only. An element whose `localName` says input, textarea or select but
// which is not the HTML one (another namespace) makes the getter throw: it
// is no form control, so null.
function $domReadValue(n) {
  if (!$readIsElement(n)) return null;
  const kind = $apply($readLocalNameGet, n, []);
  if (kind !== "input" && kind !== "textarea" && kind !== "select") return null;
  let whole;
  try {
    whole = $apply($readValueGetters[kind], n, []);
  } catch (e) {
    return null;
  }
  return $readClipped(whole ?? "");
}

// `dom.read.attr(n, name)`: the element's attribute, or null where it has
// none or `n` is no element.
function $domReadAttr(n, name) {
  if (!$readIsElement(n)) return null;
  return $apply($readAttribute, n, [name]);
}

// `dom.read.matches(n, selector)`: whether the element matches; false for
// a node that is no element.
function $domReadMatches(n, selector) {
  if (!$readIsElement(n)) return false;
  return $apply($readMatchesFn, n, [selector]);
}

// `dom.read.closest(n, selector)`: the nearest element, from `n`'s own (a
// text node's parent) up, that matches, or null.
function $domReadClosest(n, selector) {
  const e = $readElementOf(n);
  if (e === null) return null;
  return $apply($readClosestFn, e, [selector]);
}

// `dom.read.has(n, selector)`: whether a descendant of the element matches.
function $domReadHas(n, selector) {
  if (!$readIsElement(n)) return false;
  return $apply($readQueryOne, n, [selector]) !== null;
}

// `dom.read.inView(n)`: one of the element's client rects (`getClientRects`,
// a box for each line an inline element wraps onto) has positive width and
// height and intersects the viewport on both axes. The bounding box would count the gap between
// two wrapped lines.
function $domReadInView(n) {
  const e = $readElementOf(n);
  if (e === null) return false;
  const rects = $apply($readRects, e, []);
  const w = $apply($readWidthGet, globalThis, []);
  const h = $apply($readHeightGet, globalThis, []);
  const count = $apply($readRectsLength, rects, []);
  for (let i = 0; i < count; i++) {
    const r = $apply($readRectAt, rects, [i]);
    const width = $apply($readRectWidth, r, []);
    const height = $apply($readRectHeight, r, []);
    if (!(width > 0 && height > 0)) continue;
    const left = $apply($readRectLeft, r, []);
    const top = $apply($readRectTop, r, []);
    const right = $apply($readRectRight, r, []);
    const bottom = $apply($readRectBottom, r, []);
    if (right > 0 && bottom > 0 && left < w && top < h) return true;
  }
  return false;
}

// `dom.read.visible(n)`: "yes", "no" or "unknown", a CSS-visibility read.
// "yes" only where the element is connected, has a client rect with
// positive width and height (anywhere on the page: `inView` is the one
// that asks about the viewport) and the browser's own
// `Element.checkVisibility` says it is visible with its opacity,
// `visibility` options on (so `display:
// none` or `content-visibility: hidden` on it or an ancestor, an ancestor's
// `opacity: 0`, and a `visibility: hidden` that no nearer element
// overrides, all say "no"). "no" where any of those fails. "unknown" where
// `checkVisibility` is missing from this browser, `n` is no element, or a
// read throws: never "yes", so an unsupported check cannot read as
// visible. A page script that replaces or deletes
// `Element.prototype.checkVisibility` after load changes nothing: the
// function is captured as the file loads, so a world that had none at
// load answers "unknown" for good. It does not establish occlusion by
// another element, `clip` or `clip-path`, colour or contrast, an
// off-screen position (`inView`), who the vendor of a marker is, or which
// document or origin it belongs to.
const $readCheckVisibility = Element.prototype.checkVisibility;
const $readConnectedGet = Object.getOwnPropertyDescriptor(Node.prototype, "isConnected").get;
function $domReadVisible(n) {
  try {
    if (!$readIsElement(n)) return "unknown";
    if (typeof $readCheckVisibility !== "function") return "unknown";
    if ($apply($readConnectedGet, n, []) !== true) return "no";
    const rects = $apply($readRects, n, []);
    const count = $apply($readRectsLength, rects, []);
    let sized = false;
    for (let i = 0; i < count; i++) {
      const r = $apply($readRectAt, rects, [i]);
      if ($apply($readRectWidth, r, []) > 0 && $apply($readRectHeight, r, []) > 0) {
        sized = true;
        break;
      }
    }
    if (!sized) return "no";
    const seen = $apply($readCheckVisibility, n, [
      { opacityProperty: true, visibilityProperty: true },
    ]);
    return seen === true ? "yes" : "no";
  } catch (e) {
    return "unknown";
  }
}

// ---------------------------------------------------------------------
// The events and timers,
// and a callable's reads of the page's status. Nothing here
// writes the page: `watch` listens (one `MutationObserver` on the document,
// and the window's focus, blur and `pagehide` and the document's
// `visibilitychange`), `after` sets a timer, and each of them hands the
// callable's frame (callable.lsc's `callableTail`: `$callableEmit`) a kind
// and a tag, which stamps it, queues it behind a running call and delivers
// it to the source's `pub fn event`. The captures below are made as the
// file loads, as the reads' are, and called through `$apply`.
// ---------------------------------------------------------------------

const $readObserverCtor = MutationObserver;
const $readObserve = MutationObserver.prototype.observe;
const $readDisconnect = MutationObserver.prototype.disconnect;
const $readListen = EventTarget.prototype.addEventListener;
const $readUnlisten = EventTarget.prototype.removeEventListener;
const $readEventTarget = Object.getOwnPropertyDescriptor(Event.prototype, "target").get;
const $readOwnDescriptor = Object.getOwnPropertyDescriptor;
const $readWindow = globalThis;
const $readVisibleGet = Object.getOwnPropertyDescriptor(Document.prototype, "visibilityState").get;
const $readHasFocus = Document.prototype.hasFocus;
const $readNavigator = navigator;
const $readOnLineGet = Object.getOwnPropertyDescriptor(Navigator.prototype, "onLine").get;

// The most timers an instance holds live. The harm it prevents: a source
// that sets timers without end keeps the page's event loop and the
// instance's memory busy long after the caller stopped asking (a forgotten
// observer's cost). One more is a failure of the call that set it.
const $readMaxTimers = 64;

// The longest a timer waits: 5 minutes, the observation's bound. The
// source's `after` is typed `int in 1..300000`; the runtime refuses more
// as a failure all the same.
const $readMaxWaitMs = 300000;

// Whether a cleanup has run: after it, `watch` and `after` fail, so a later
// call cannot install what an ending removed.
let $readClosed = false;
// The observer, once `watch` made it; the listeners it installed, each as
// `[target, type, handler]`; the live timers, each `{ tag, handle }`.
let $readObserver = null;
let $readListeners = [];
let $readTimers = [];

// `dom.status.visible()`, `focused()` and `online()` for a callable: the
// document's `visibilityState`, `hasFocus` and the navigator's `onLine`.
function $readStatusVisible() {
  return $apply($readVisibleGet, $readDocument, []) !== "hidden";
}
function $readStatusFocused() {
  return $apply($readHasFocus, $readDocument, []) === true;
}
function $readStatusOnline() {
  return $apply($readOnLineGet, $readNavigator, []) !== false;
}

// Whether the browser made the event, not a page script (its `isTrusted`):
// the source tells a real blur from a synthetic one by it. `isTrusted` is
// an unforgeable attribute, which the browser defines on each event itself
// (not on `Event.prototype`) and no script can redefine, so its getter is
// read off the event through the captured `Object.getOwnPropertyDescriptor`.
// An event without that getter is untrusted.
function $readTrusted(e) {
  const d = $apply($readOwnDescriptor, Object, [e, "isTrusted"]);
  return d !== undefined && typeof d.get === "function" && $apply(d.get, e, []) === true;
}
// A mutation batch is the browser's own.
function $readOnMutation() {
  $callableEmit("mutation", "", true);
}
// The window's own focus and blur, not an element's: a script can dispatch
// a focus that bubbles, whose target is the element.
function $readOnFocus(e) {
  if ($apply($readEventTarget, e, []) === $readWindow) $callableEmit("focused", "", $readTrusted(e));
}
function $readOnBlur(e) {
  if ($apply($readEventTarget, e, []) === $readWindow) $callableEmit("unfocused", "", $readTrusted(e));
}
function $readOnVisibility(e) {
  $callableEmit($readStatusVisible() ? "visible" : "hidden", "", $readTrusted(e));
}
function $readOnPageHide(e) {
  $callableEmit("pagehide", "", $readTrusted(e));
}

// `dom.read.watch()`: installs the observer and the four listeners, once;
// a second call changes nothing. A failure part way leaves what was
// installed in the lists, which the cleanup of the ending it causes removes.
function $domReadWatch() {
  if ($readClosed) throw new TypeError("dom.read.watch after the instance ended");
  if ($readObserver !== null) return null;
  const observer = new $readObserverCtor($readOnMutation);
  $apply($readObserve, observer, [
    $readDocument,
    { childList: true, characterData: true, attributes: true, subtree: true },
  ]);
  $readObserver = observer;
  const wanted = [
    [$readDocument, "visibilitychange", $readOnVisibility],
    [$readWindow, "focus", $readOnFocus],
    [$readWindow, "blur", $readOnBlur],
    [$readWindow, "pagehide", $readOnPageHide],
  ];
  for (const w of wanted) {
    $apply($readListen, w[0], [w[1], w[2]]);
    $readListeners.push(w);
  }
  return null;
}

// `dom.read.unwatch()`: disconnects the observer and removes each listener,
// then says how many are still installed: the ones whose removal threw,
// which stay in the lists (0 normally). Nothing listens once it returns 0.
// The source's `int` is a `bigint` (a capability's `int` result is one unless
// its range is proven, which `unwatch`'s is not), so the call gives one.
function $domReadUnwatch() {
  return $BigInt($readUnwatch());
}
function $readUnwatch() {
  let left = 0;
  if ($readObserver !== null) {
    try {
      $apply($readDisconnect, $readObserver, []);
      $readObserver = null;
    } catch (e) {
      left += 1;
    }
  }
  const kept = [];
  for (const w of $readListeners) {
    try {
      $apply($readUnlisten, w[0], [w[1], w[2]]);
    } catch (e) {
      kept.push(w);
      left += 1;
    }
  }
  $readListeners = kept;
  return left;
}

// `dom.read.after(ms, tag)`: a timer that reaches `event` as a "timer" item
// with `tag`, once. A tag that is already live is replaced (the old timer
// is cleared). `ms` 1 to 300,000, and at most `$readMaxTimers` live timers.
function $domReadAfter(ms, tag) {
  if ($readClosed) throw new TypeError("dom.read.after after the instance ended");
  if (!(ms >= 1 && ms <= $readMaxWaitMs)) throw new RangeError("dom.read.after: ms is 1 to 300000");
  $domReadCancel(tag);
  if ($readTimers.length >= $readMaxTimers) throw new RangeError("dom.read.after: too many timers");
  const timer = { tag: tag, handle: null };
  timer.handle = $setTimeout(() => {
    const at = $readTimers.indexOf(timer);
    if (at < 0) return;
    $readTimers.splice(at, 1);
    $callableEmit("timer", timer.tag, true);
  }, $Number(ms));
  $readTimers.push(timer);
  return null;
}

// `dom.read.cancel(tag)`: clears the live timer with `tag`, if any.
function $domReadCancel(tag) {
  for (let i = $readTimers.length - 1; i >= 0; i--) {
    const timer = $readTimers[i];
    if (timer.tag !== tag) continue;
    $clearTimeout(timer.handle);
    $readTimers.splice(i, 1);
  }
  return null;
}

// An ending's cleanup (callable.lsc's `$callableEnd`):
// unwatch, clear every timer, close the instance to `watch` and `after`,
// and count what is left: the listeners and observer `unwatch` could not
// remove and the timers that did not clear. 0 normally.
function $domReadCleanup() {
  $readClosed = true;
  let left = $readUnwatch();
  const kept = [];
  for (const timer of $readTimers) {
    try {
      $clearTimeout(timer.handle);
    } catch (e) {
      kept.push(timer);
      left += 1;
    }
  }
  $readTimers = kept;
  return left;
}
