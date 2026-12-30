// ---------------------------------------------------------------------
// `dom.page`: a classic page script's reach into its page (`--target script`; page_grants.lsc;
// the classic script build, Q2 Option 1). A script build
// carries this file when the program lists `dom.page` or `storage.local`
// (script_target.lsc, `scriptUsesPage`). The script never holds an element: the membrane hands out
// small integer ids, sets text only through `textContent`, writes no `href`, `src` or `on*`
// attribute, makes no `script`, `style` or `template`, and holds `$pgGrants`, the lists baked into
// the file from the source's `page_grants`, which every operation checks again as a
// `SandboxError`: the compiler already refused what these refuse, so a refusal here is defence in
// depth. The grant is a seatbelt and an honest list for reviewers, not isolation from code that
// already runs with the page's origin.
//
// Events: the grants' `listen` and `observe` reach the source's `pub fn event(mut s, e)`, one at
// a time and in order: a `listen` event inside the browser's dispatch, an `observe` event (one for
// each mutation record) from the observer's microtask after the change. One that arrives while `main`
// or `event` runs waits in a queue of at most 64, and one more ends the script as failed (a queue
// that dropped events would make the source's view a guess). An event the membrane's own
// `dispatch` causes is dropped, and so is a mutation record that the script's own attribute write
// (`setAttr`, `setHidden`, `setStyle`) causes: a script that writes what it observes would otherwise
// call its `event` again from each microtask, with no queue to fill, and freeze the page. A throw ends the script: its listeners and observers are removed
// and `ScriptError: <message>` goes to `console.error`; the page keeps working.

const $pgDocument = document;
const $pgQueryAll = Document.prototype.querySelectorAll;
const $pgQueryAllIn = Element.prototype.querySelectorAll;
const $pgClosestFn = Element.prototype.closest;
const $pgGetAttribute = Element.prototype.getAttribute;
const $pgSetAttribute = Element.prototype.setAttribute;
const $pgLocalNameGet = Object.getOwnPropertyDescriptor(Element.prototype, "localName").get;
const $pgNodeTypeGet = Object.getOwnPropertyDescriptor(Node.prototype, "nodeType").get;
const $pgTextGet = Object.getOwnPropertyDescriptor(Node.prototype, "textContent").get;
const $pgTextSet = Object.getOwnPropertyDescriptor(Node.prototype, "textContent").set;
const $pgParentGet = Object.getOwnPropertyDescriptor(Node.prototype, "parentNode").get;
const $pgAppendChild = Node.prototype.appendChild;
const $pgCreateElement = Document.prototype.createElement;
const $pgCreateText = Document.prototype.createTextNode;
const $pgAddListener = EventTarget.prototype.addEventListener;
const $pgRemoveListener = EventTarget.prototype.removeEventListener;
const $pgDispatchFn = EventTarget.prototype.dispatchEvent;
const $pgHiddenSet = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "hidden").set;
const $pgStyleGet = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "style").get;
const $pgSetProperty = CSSStyleDeclaration.prototype.setProperty;
const $pgValueGet = {
  input: Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").get,
  textarea: Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").get,
  select: Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").get,
};
const $pgValueSet = {
  input: Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set,
  textarea: Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set,
  select: Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set,
};
const $pgListLength = Object.getOwnPropertyDescriptor(NodeList.prototype, "length").get;
const $pgListItem = NodeList.prototype.item;
const $pgMutationObserver = typeof MutationObserver === "function" ? MutationObserver : null;
const $pgEventClass = Event;
const $pgConsoleError = console.error;
const $pgConsole = console;
let $pgLocal = null;
try {
  $pgLocal = globalThis.localStorage || null;
} catch (err) {
  $pgLocal = null;
}
const $pgGetItem = typeof Storage === "function" ? Storage.prototype.getItem : null;
const $pgSetItem = typeof Storage === "function" ? Storage.prototype.setItem : null;
const $pgRemoveItem = typeof Storage === "function" ? Storage.prototype.removeItem : null;

// The most elements a script holds, matches one query gives, UTF-16 units one write or key takes.
// The harm each prevents: a page that fires without end growing the table and the work without
// limit.
const $pgMaxElements = 4096;
const $pgMaxMatches = 512;
const $pgMaxText = 65536;
const $pgMaxStyle = 256;
const $pgMaxValue = 1048576;
const $pgMaxQueue = 64;

const $pgIds = [];
const $pgIdOf = new Map();
const $pgMade = new Set();
const $pgListeners = [];
const $pgObservers = [];
const $pgDelivers = [];
const $pgQueue = [];
let $pgEvent = null;
let $pgBox = null;
let $pgEnded = false;
let $pgBusy = false;
let $pgSelf = false;

class $PgSandboxError extends Error {
  constructor(message) {
    super("SandboxError: " + message);
  }
}

function $pgDeny(what) {
  throw new $PgSandboxError(what);
}

function $pgHas(list, text) {
  return $apply(Array.prototype.indexOf, list, [text]) >= 0;
}

function $pgStr(v, what) {
  if (typeof v !== "string") $pgDeny(what + " takes a string");
  return v;
}

function $pgIdFor(el) {
  const known = $pgIdOf.get(el);
  if (known !== undefined) return known;
  if ($pgIds.length >= $pgMaxElements) $pgDeny("the script holds " + $pgMaxElements + " elements already");
  $pgIds.push(el);
  const id = $pgIds.length;
  $pgIdOf.set(el, id);
  return id;
}

function $pgEl(id) {
  const n = Number(id);
  const el = $pgIds[n - 1];
  if (!(n >= 1) || el === undefined) $pgDeny("no element " + String(id));
  return el;
}

function $pgIdList(list, what) {
  const count = $apply($pgListLength, list, []);
  if (count > $pgMaxMatches) {
    $pgDeny(what + " matches " + count + " elements, over the " + $pgMaxMatches + " one query gives");
  }
  const out = [];
  for (let i = 0; i < count; i++) out.push($BigInt($pgIdFor($apply($pgListItem, list, [i]))));
  return out;
}

function $pgSelect(selector) {
  $pgStr(selector, "select");
  if (!$pgHas($pgGrants.select, selector)) $pgDeny("select " + selector + " is not granted");
  return $pgIdList($apply($pgQueryAll, $pgDocument, [selector]), "select " + selector);
}

function $pgWithin(n, selector) {
  $pgStr(selector, "within");
  if (!$pgHas($pgGrants.within, selector)) $pgDeny("within " + selector + " is not granted");
  return $pgIdList($apply($pgQueryAllIn, $pgEl(n), [selector]), "within " + selector);
}

function $pgClosest(n, selector) {
  $pgStr(selector, "closest");
  if (!$pgHas($pgGrants.within, selector)) $pgDeny("closest " + selector + " is not granted");
  const found = $apply($pgClosestFn, $pgEl(n), [selector]);
  return found === null ? null : $BigInt($pgIdFor(found));
}

function $pgAttr(n, name) {
  $pgStr(name, "attr");
  if (!$pgHas($pgGrants.read, "attr:" + name)) $pgDeny("reading attribute " + name + " is not granted");
  const v = $apply($pgGetAttribute, $pgEl(n), [name]);
  return typeof v === "string" ? v : null;
}

// The attributes a script may write, the allow-list compiler/lsc/page_grants.lsc's `pageWritable`
// holds: text and state that load and run nothing. Any other is refused, whatever the grants say.
const $pgWritableNames = ["class", "title", "lang", "dir", "role", "tabindex", "alt", "placeholder", "disabled", "readonly", "required", "open"];
// The `data-*` names a page framework acts on, compiler/lsc/page_grants.lsc's `pageDataRuns`: htmx,
// Turbo, Rails UJS, Stimulus (with `data-<identifier>-target` and `data-<identifier>-<name>-value`,
// `-param` and `-outlet`), Unpoly, Knockout and Bootstrap 5 load a URL or run code for them. These
// are the frameworks we know of, not a proof: a page running another one is not covered.
const $pgDataRunNames = ["data-method", "data-remote", "data-url", "data-params", "data-confirm", "data-disable-with", "data-controller", "data-action", "data-bind"];
function $pgDataMiddle(low, suffix) {
  if (!low.endsWith(suffix) || low.length <= 5 + suffix.length) return "";
  return low.slice(5, low.length - suffix.length);
}
function $pgDataRuns(low) {
  for (const p of ["data-hx-", "data-turbo", "data-up-", "data-bs-"]) if (low.startsWith(p)) return true;
  if ($pgDataMiddle(low, "-target").length > 0) return true;
  for (const x of ["-value", "-param", "-outlet"]) if ($pgDataMiddle(low, x).includes("-")) return true;
  return $pgDataRunNames.includes(low);
}
function $pgWriteRefused(name) {
  const low = name.toLowerCase();
  const word = (s) => {
    for (let i = 0; i < s.length; i++) {
      const c = s.charCodeAt(i);
      if (!((c >= 97 && c <= 122) || (c >= 48 && c <= 57) || c === 45)) return false;
    }
    return s.length > 0;
  };
  if (low.startsWith("aria-")) return !word(low);
  if (low.startsWith("data-")) return low.startsWith("data-lsc-") || $pgDataRuns(low) || !word(low);
  return !$pgWritableNames.includes(low);
}

// An attribute write of the script's own: the records the page made before it are delivered first, and
// the records the write itself makes are dropped, so a script is not given back its own write.
function $pgOwnWrite(write) {
  for (const d of $pgDelivers) {
    const before = d[0].takeRecords();
    if (before.length > 0) d[1](before);
  }
  write();
  for (const d of $pgDelivers) d[0].takeRecords();
}

function $pgSetAttr(n, name, value) {
  $pgStr(name, "setAttr");
  $pgStr(value, "setAttr");
  if (!$pgHas($pgGrants.write, "attr:" + name) || $pgWriteRefused(name)) {
    $pgDeny("writing attribute " + name + " is not granted");
  }
  if (value.length > $pgMaxText) $pgDeny("an attribute value is over " + $pgMaxText + " UTF-16 units");
  const el = $pgEl(n);
  $pgOwnWrite(() => $apply($pgSetAttribute, el, [name, value]));
  return null;
}

function $pgControl(el) {
  const name = $apply($pgLocalNameGet, el, []);
  return name === "input" || name === "textarea" || name === "select" ? name : null;
}

function $pgValue(n) {
  if (!$pgHas($pgGrants.read, "value")) $pgDeny("reading value is not granted");
  const el = $pgEl(n);
  const kind = $pgControl(el);
  if (kind === null) return null;
  const v = $apply($pgValueGet[kind], el, []);
  return typeof v === "string" ? v : null;
}

function $pgText(n) {
  if (!$pgHas($pgGrants.read, "text")) $pgDeny("reading text is not granted");
  const v = $apply($pgTextGet, $pgEl(n), []);
  return typeof v === "string" ? v : "";
}

function $pgSetValue(n, text) {
  $pgStr(text, "setValue");
  if (!$pgHas($pgGrants.write, "value")) $pgDeny("writing value is not granted");
  if (text.length > $pgMaxValue) $pgDeny("a value is over " + $pgMaxValue + " UTF-16 units");
  const el = $pgEl(n);
  const kind = $pgControl(el);
  if (kind === null) $pgDeny("value is written on an input, a textarea or a select");
  $apply($pgValueSet[kind], el, [text]);
  return null;
}

// Whether `el` is an element whose text the browser runs, as CSS or as code: a `<style>` or a
// `<script>`, HTML's or SVG's. No script writes text into one: `setText` on it, or on a text node in
// it, and `append` into it, are refused.
function $pgRunsText(el) {
  if (el === null || $apply($pgNodeTypeGet, el, []) !== 1) return false;
  const name = $apply($pgLocalNameGet, el, []);
  return name === "style" || name === "script";
}

function $pgSetText(n, text) {
  $pgStr(text, "setText");
  if (!$pgHas($pgGrants.write, "text")) $pgDeny("writing text is not granted");
  if (text.length > $pgMaxText) $pgDeny("text is over " + $pgMaxText + " UTF-16 units");
  const el = $pgEl(n);
  const host = $apply($pgNodeTypeGet, el, []) === 1 ? el : $apply($pgParentGet, el, []);
  if ($pgRunsText(host)) $pgDeny("setText writes no text into a style or script element, which would run it");
  $apply($pgTextSet, el, [text]);
  return null;
}

function $pgSetHidden(n, flag) {
  if (!$pgHas($pgGrants.write, "hidden")) $pgDeny("writing hidden is not granted");
  const el = $pgEl(n);
  if ($apply($pgNodeTypeGet, el, []) !== 1) $pgDeny("hidden is written on an element");
  $pgOwnWrite(() => $apply($pgHiddenSet, el, [flag === true]));
  return null;
}

// Whether a style value could load or draw from outside the value, which no script's may: a
// function that takes a URL (`url()`, `image()`, `image-set()`, `cross-fade()`, `src()`),
// `element()` or `paint()`, in any case, or a backslash, which CSS reads as an escape and so could
// spell one.
function $pgStyleLoads(text) {
  const low = text.toLowerCase();
  if (low.includes("\\")) return true;
  for (const f of ["url(", "image(", "image-set(", "cross-fade(", "element(", "src(", "paint("]) {
    if (low.includes(f)) return true;
  }
  return false;
}

function $pgSetStyle(n, prop, text) {
  $pgStr(prop, "setStyle");
  $pgStr(text, "setStyle");
  if (!$pgHas($pgGrants.write, "style:" + prop)) $pgDeny("writing style " + prop + " is not granted");
  if (text.length > $pgMaxStyle) $pgDeny("a style value is over " + $pgMaxStyle + " UTF-16 units");
  if ($pgStyleLoads(text)) $pgDeny("a style value loads nothing: no url(), image(), image-set(), cross-fade(), element(), src(), paint() or backslash");
  const el = $pgEl(n);
  if ($apply($pgNodeTypeGet, el, []) !== 1) $pgDeny("a style is written on an element");
  $pgOwnWrite(() => $apply($pgSetProperty, $apply($pgStyleGet, el, []), [prop, text]));
  return null;
}

function $pgMake(tag, text) {
  $pgStr(tag, "make");
  $pgStr(text, "make");
  if (!$pgHas($pgGrants.make, tag)) $pgDeny("making " + tag + " is not granted");
  if (text.length > $pgMaxText) $pgDeny("text is over " + $pgMaxText + " UTF-16 units");
  let node;
  if (tag === "#text") {
    node = $apply($pgCreateText, $pgDocument, [text]);
  } else {
    node = $apply($pgCreateElement, $pgDocument, [tag]);
    $apply($pgTextSet, node, [text]);
  }
  const id = $pgIdFor(node);
  $pgMade.add(node);
  return $BigInt(id);
}

function $pgAppend(parent, child) {
  const p = $pgEl(parent);
  const c = $pgEl(child);
  if (!$pgMade.has(c)) $pgDeny("append takes an element that make gave");
  if ($apply($pgNodeTypeGet, p, []) !== 1) $pgDeny("append goes onto an element");
  if ($pgRunsText(p)) $pgDeny("append puts nothing into a style or script element, which would run it");
  $apply($pgAppendChild, p, [c]);
  return null;
}

function $pgListen(n, kind) {
  $pgStr(kind, "listen");
  if (!$pgHas($pgGrants.listen, kind)) $pgDeny("listening for " + kind + " is not granted");
  const el = $pgEl(n);
  const id = $pgIdFor(el);
  for (const known of $pgListeners) {
    if (known[0] === el && known[1] === kind) return null;
  }
  const handler = (ev) => $pgArrive(kind, id, "", ev.isTrusted === true);
  $apply($pgAddListener, el, [kind, handler]);
  $pgListeners.push([el, kind, handler]);
  return null;
}

function $pgObserve(n, name) {
  $pgStr(name, "observe");
  if (!$pgHas($pgGrants.observe, name)) $pgDeny("observing " + name + " is not granted");
  if ($pgMutationObserver === null) return false;
  const el = $pgEl(n);
  const id = $pgIdFor(el);
  const deliver = (records) => {
    for (const r of records) $pgArrive("attribute", id, name, true);
  };
  const watcher = new $pgMutationObserver(deliver);
  watcher.observe(el, { attributes: true, attributeFilter: [name] });
  $pgObservers.push(watcher);
  $pgDelivers.push([watcher, deliver]);
  return true;
}

// `dispatch(n, "input")`: the script's own event, which its `event` is not given.
function $pgDispatch(n, kind) {
  $pgStr(kind, "dispatch");
  if (!$pgHas($pgGrants.dispatch, kind)) $pgDeny("dispatching " + kind + " is not granted");
  const el = $pgEl(n);
  const was = $pgSelf;
  $pgSelf = true;
  try {
    $apply($pgDispatchFn, el, [new $pgEventClass(kind, { bubbles: true })]);
  } finally {
    $pgSelf = was;
  }
  return null;
}

// `storage.local`'s `get`, `set` and `remove` of a script, `kind` 0, 1 and 2, at once: the key must
// be under a granted prefix (`SandboxError` otherwise); a failure of the browser's storage is an
// `IoError`, as on the `dom` target.
function $pgStore(kind, key, value) {
  const what = kind === 0 ? "storage.local.get" : kind === 1 ? "storage.local.set" : "storage.local.remove";
  $pgStr(key, what);
  let covered = false;
  for (const prefix of $pgGrants.storage) {
    if (key.length > prefix.length && key.startsWith(prefix)) covered = true;
  }
  if (!covered) $pgDeny(what + " " + key + ": the key is under no granted prefix");
  if (key.length > 128 || !/^[A-Za-z0-9_.:-]+$/.test(key)) {
    return $ioErrorMake(what + ": the key is 1 to 128 of A-Z a-z 0-9 _ . : -", "invalid");
  }
  if ($pgLocal === null || $pgGetItem === null) {
    return $ioErrorMake(what + " " + key + ": this page has no localStorage", "unsupported");
  }
  try {
    if (kind === 0) {
      const v = $apply($pgGetItem, $pgLocal, [key]);
      return typeof v === "string" ? v : null;
    }
    if (kind === 2) {
      $apply($pgRemoveItem, $pgLocal, [key]);
      return null;
    }
    if (typeof value !== "string") $pgDeny(what + " takes a string");
    if (value.length > $pgMaxValue) {
      return $ioErrorMake(what + " " + key + ": the value is over 1,048,576 UTF-16 units", "tooLarge");
    }
    $apply($pgSetItem, $pgLocal, [key, value]);
    return null;
  } catch (err) {
    if (err instanceof $PgSandboxError) throw err;
    return $ioErrorMake(what + " " + key + ": " + String(err && err.message), "other");
  }
}

// An event of the browser, stamped: delivered at once, or queued while `main` or `event` runs.
function $pgArrive(kind, id, name, trusted) {
  if ($pgEnded || $pgSelf || $pgEvent === null) return;
  if ($pgQueue.length >= $pgMaxQueue) {
    $pgEnd("the event queue is over " + $pgMaxQueue);
    return;
  }
  $pgQueue.push([kind, id, name, trusted]);
  $pgDrain();
}

function $pgDrain() {
  if ($pgBusy) return;
  $pgBusy = true;
  try {
    while ($pgQueue.length > 0 && !$pgEnded) {
      const q = $pgQueue.shift();
      const e = new $Struct("script.Event");
      e.kind = q[0];
      e.id = $BigInt(q[1]);
      e.name = q[2];
      e.trusted = q[3];
      $pgEvent($pgBox, e);
    }
  } catch (err) {
    $pgEnd(err);
  } finally {
    $pgBusy = false;
  }
}

// The end: once, the queue dropped, every listener and observer removed, and `ScriptError:
// <message>` reported. The page goes on without the script.
function $pgEnd(why) {
  if ($pgEnded) return;
  $pgEnded = true;
  $pgQueue.length = 0;
  for (const l of $pgListeners) {
    try {
      $apply($pgRemoveListener, l[0], [l[1], l[2]]);
    } catch (err) {
      // nothing more can be done for this one
    }
  }
  $pgListeners.length = 0;
  for (const o of $pgObservers) {
    try {
      o.disconnect();
    } catch (err) {
      // nothing more can be done for this one
    }
  }
  $pgObservers.length = 0;
  $pgDelivers.length = 0;
  let message = "";
  try {
    message = typeof why === "string" ? why : why && why.message !== undefined ? String(why.message) : String(why);
  } catch (err) {
    message = "error";
  }
  $apply($pgConsoleError, $pgConsole, ["ScriptError: " + message]);
}

// The start: `main`, whose value is the script's State when the source declares an `event`, and
// then the events that came while it ran.
function $pgRun(main, event) {
  $pgEvent = event;
  $pgBusy = true;
  try {
    const state = main();
    if (event !== null) $pgBox = new $Box(state);
  } catch (err) {
    $pgBusy = false;
    $pgEnd(err);
    return;
  }
  $pgBusy = false;
  $pgDrain();
}
