// ---------------------------------------------------------------------
// Offline: any page module can be its scope's service worker
// (docs/j1-js-backend.md, "Offline: a page module is its scope's service
// worker"). Page builds carry this file after jsgen-runtime-dom.js.
//
// 1. The grant, on the module's script. `data-lsc-offline="<scope>"`, a
//    same-origin path that ends in `/`, has the page register
//    `data-lsc-offline-worker` (a same-origin path to a page module; by
//    default this module) as a module service worker for that scope, with
//    the declarations in one query parameter, `lsc-offline`, as JSON:
//    `shell`, the exact paths `data-lsc-offline-shell` names, which the
//    worker saves at install, all or nothing, with its own script;
//    and `pages`, the patterns `data-lsc-offline-pages` names (by
//    default the page's own path), whose server paint the worker keeps;
//    at activation it also saves each open page of the scope that a
//    pattern matches, so the page that registered it opens offline
//    too. Every page under a scope should carry the same grant, so
//    every page asks for the same worker URL and the browser installs it
//    once; a page that asks for another logs one line and still
//    registers. A LightScript worker is one whose script URL carries
//    `lsc-offline=`: a scope another worker holds is left alone, with
//    one line. `data-lsc-offline="off"` is the off switch: the
//    LightScript worker whose scope covers the page is dropped, with its
//    scope's two caches, and one line says so. A page with no grant
//    leaves every worker alone.
// 2. The worker. Evaluated in a `ServiceWorkerGlobalScope`, the module
//    runs no `main` (`$runMain` and `$runMainPlain` return first) and
//    adds its `install`, `activate` and `fetch` handlers. It answers only
//    a GET to its own origin, without `LSC-Fields`, for a shell path or,
//    for a navigation only, a declared page path; another navigation in
//    scope gets the browser's navigation preload of it, unsaved, so it
//    reaches the server once, its request started while the worker
//    starts; every other
//    request it leaves alone, so the browser sends it as with no worker.
//    Each answer
//    goes to the network first: a 200 that is no redirect, of type
//    `basic`, without `Cache-Control: no-store` and at most 4 MiB
//    refreshes the saved copy. When the network fails, answers 502, 503
//    or 504, or is slower than 4 s for a page or 2 s for a shell file,
//    the saved copy answers if there is one. The shell is kept in
//    `lsc-offline:<scope URL>`, the pages in `lsc-offline-pages:<scope
//    URL>`, at most 32, oldest out.
// 3. Sign-out. A reply from the page's own origin to any `net` call of
//    the page (`$pageFetched`, before the program sees it) marked
//    `LSC-Signed-Out: 1` deletes every `lsc-offline-pages:` cache and
//    the page's `storage` (the `lsc-storage` database, which then holds
//    the move's stop mark alone, and every `lsc:` key of `localStorage`,
//    where it lived before); from then
//    on every `storage` call on this page gives an `IoError`, until it
//    loads again; and it says so on the `BroadcastChannel`
//    `lsc-signed-out`. Every other page of the origin that hears it
//    clears too and fails its root (an island stopped before, unmounted
//    or failed, has closed its channel and hears nothing), so its program can neither write
//    what it held back nor send it under the next person's session.
//    The worker reads no marker: it cannot reach `localStorage`. (A
//    sign-out by a plain form is a navigation neither sees: its server
//    sends `Clear-Site-Data: "storage"`.)
// 4. Only this module runs in the worker's realm, so the worker uses the
//    built-ins directly. The page side captures at load the DOM, storage,
//    channel and service-worker methods it calls, as the rest of the page
//    tail does, but reads the registration's and its worker's properties
//    (`active`, `waiting`, `installing`, `scope`, `scriptURL`) live; it does not capture the string and array methods it
//    calls on values it built itself (`indexOf`, `slice`, `push`), nor the
//    URL and Promise objects it makes. A page's own script that replaced
//    those after load could change which worker `off` drops or what the
//    page registers, which it could do directly in any case: page script
//    is the page's author, on the page's side of the membrane, and the
//    module's program reaches none of it.
// ---------------------------------------------------------------------

const $swScope =
  typeof globalThis.ServiceWorkerGlobalScope === "function" &&
  typeof globalThis.document === "undefined" &&
  globalThis instanceof globalThis.ServiceWorkerGlobalScope;
const $offlineNavigator = globalThis.navigator;
const $offlineContainer =
  !$swScope && $offlineNavigator !== null && typeof $offlineNavigator === "object" && "serviceWorker" in $offlineNavigator
    ? $offlineNavigator.serviceWorker
    : null;
const $offlineContainerP =
  typeof globalThis.ServiceWorkerContainer === "function" ? globalThis.ServiceWorkerContainer.prototype : null;
const $offlineRegisterFn = $offlineContainerP === null ? null : $offlineContainerP.register;
const $offlineGetRegistrationFn = $offlineContainerP === null ? null : $offlineContainerP.getRegistration;
const $offlineRegistrationP =
  typeof globalThis.ServiceWorkerRegistration === "function" ? globalThis.ServiceWorkerRegistration.prototype : null;
const $offlineDropFn = $offlineRegistrationP === null ? null : $offlineRegistrationP.unregister;
const $offlineCaches = typeof globalThis.caches === "object" ? globalThis.caches : null;
const $offlineCachesP = typeof globalThis.CacheStorage === "function" ? globalThis.CacheStorage.prototype : null;
const $offlineCacheNames = $offlineCachesP === null ? null : $offlineCachesP.keys;
const $offlineCacheDelete = $offlineCachesP === null ? null : $offlineCachesP.delete;
const $offlineEncode = globalThis.encodeURIComponent;
// Trusted Types: a page under `require-trusted-types-for 'script'` must
// allow the policy `lsc-offline` in its CSP's `trusted-types`, which
// passes only the one worker URL this page computed.
const $offlineTrusted = typeof globalThis.trustedTypes === "object" && globalThis.trustedTypes !== null ? globalThis.trustedTypes : null;
const $offlineCreatePolicy =
  $offlineTrusted === null || typeof $offlineTrusted.createPolicy !== "function" ? null : $offlineTrusted.createPolicy;
const $offlinePolicyP = $mProto("TrustedTypePolicy");
const $offlineCreateScriptURL = $mMethod($offlinePolicyP, "createScriptURL");
// Why the page's Trusted Types refused the policy `lsc-offline`, "" while
// they have not, for the line that says why the worker was refused.
let $offlinePolicyWhy = "";
// The worker URL the first LightScript module of this page registers,
// on the document under a registered symbol, neither writable nor
// configurable. Under a CSP that names `lsc-offline` once, a second
// module's `createPolicy("lsc-offline")` throws, so a second module with
// the same grant leaves the registration to the first, and one with
// another grant registers none and says so. A page script can set it
// first; that only stops this page's own offline, as leaving out the
// grant would.
const $offlineKey = typeof Symbol === "function" ? Symbol.for("lsc.offline") : null;
const $offlineDescribe = Object.getOwnPropertyDescriptor;
const $offlineDefine = Object.defineProperty;
// The worker URL an earlier module of this page registered, or null when
// this module is the first (it records `url`) or the record is not lsc's.
function $offlineFirst(url) {
  try {
    if ($offlineKey === null || !$domPage) return null;
    const d = $offlineDescribe($domDocument, $offlineKey);
    if (d === undefined) {
      $offlineDefine($domDocument, $offlineKey, { value: url, writable: false, enumerable: false, configurable: false });
      return null;
    }
    return typeof d.value === "string" ? d.value : null;
  } catch (e) {
    return null;
  }
}
const $offlineChannelCtor = typeof globalThis.BroadcastChannel === "function" ? globalThis.BroadcastChannel : null;
// The page's timer, for `$offlineAfter` alone.
const $offlineSetTimeout = typeof globalThis.setTimeout === "function" ? globalThis.setTimeout : null;
// A promise that settles once `ms` of the page's clock pass: how long a
// storage call the browser aborted waits for the `close` a forced close
// sends after it (the dom runtime's `$idbRun`).
function $offlineAfter(ms) {
  return new $Promise((ok) => {
    if ($offlineSetTimeout === null) ok(null);
    else $apply($offlineSetTimeout, globalThis, [() => ok(null), ms]);
  });
}
const $offlineChannelP = $offlineChannelCtor === null ? null : $offlineChannelCtor.prototype;
const $offlinePost = $offlineChannelP === null ? null : $offlineChannelP.postMessage;
const $offlineChannelClose = $offlineChannelP === null ? null : $offlineChannelP.close;
const $offlineOnMessage = $offlineChannelP === null ? undefined : $findSetter($offlineChannelP, "onmessage");
const $offlineEventP = $mProto("MessageEvent");
const $offlineEventData = $offlineEventP === null ? undefined : $findGetter($offlineEventP, "data");
// The page's `localStorage`, read once at load (offline, item 3).
const $offlineArea = (() => {
  // Only a page has one; node warns when a module reads it.
  if ($swScope || typeof globalThis.document !== "object" || globalThis.document === null) return null;
  try {
    return globalThis.localStorage;
  } catch (e) {
    return null;
  }
})();
const $offlineChannelName = "lsc-signed-out";
// This page's own word on the channel, which its listener does not heed.
const $offlineSelf = "page:" + $String(globalThis.Math.random());
const $mResUrl = $mGetter($mResponseP, "url");
// The page's own location, as the page tail captured it at load.
const $offlineLocation = $swScope ? null : $loadPlace;
const $offlineParam = "lsc-offline=";
const $offlinePagesPrefix = "lsc-offline-pages:";
const $offlineSignedOutKey = "lsc!signed-out";
// Item 3: this page saw a sign-out, so its `storage` refuses every call.
let $offlineSignedOutHere = false;
const $offlinePageWait = 4000;
const $offlineShellWait = 2000;
// A saved page is one person's server paint: 32 bounds how much of it a
// device keeps and how much of the origin's quota it takes from
// `storage` (the browser evicts an origin's data whole when short). A
// response over 4 MiB is no shell, and would take that much quota. A hit
// is no error: a page past 32 drops the oldest, and a large response
// passes unsaved, each with one line.
const $offlinePagesMost = 32;
const $offlineBodyMost = 4194304;

// The URL without the worker's own `lsc-offline` parameter, which the
// page adds last.
function $offlineStrip(url) {
  const a = url.lastIndexOf("?" + $offlineParam);
  const b = url.lastIndexOf("&" + $offlineParam);
  const at = a > b ? a : b;
  return at < 0 ? url : url.slice(0, at);
}

// The path and query of a same-origin URL, or null.
function $offlinePathOf(url, origin) {
  try {
    const u = new $mUrl(url);
    if (u.origin !== origin) return null;
    return u.pathname + u.search;
  } catch (e) {
    return null;
  }
}

// Item 3: whether `res` marks a sign-out; if so the saved pages and the
// page's `storage` go first. It never throws.
async function $offlineSignedOut(res) {
  let marked = false;
  try {
    marked =
      $apply($mHeaderGet, $apply($mResHeaders, res, []), ["lsc-signed-out"]) === "1" &&
      $offlineLocation !== null &&
      $offlinePathOf($apply($mResUrl, res, []), $offlineLocation.origin) !== null;
  } catch (e) {
    return;
  }
  if (!marked) return;
  $offlineSignedOutHere = true;
  await $offlineClear();
  try {
    if ($offlineChannelCtor !== null) {
      const c = new $offlineChannelCtor($offlineChannelName);
      $apply($offlinePost, c, [$offlineSelf]);
      $apply($offlineChannelClose, c, []);
    }
  } catch (e) {
    $domConsoleLine("lsc: a sign-out could not reach the origin's other pages: " + $errorText(e));
  }
}

// Another page of the origin got the marker: end this one first, so its
// program writes and sends nothing more, then clear.
async function $offlineHeard() {
  $offlineSignedOutHere = true;
  // Held across the stop, so the island's end leaves the `storage`
  // connection to the clear (the dom runtime's `storage` item 10).
  $idbHold();
  try {
    $domFail("lsc: another page of this site signed out, so this page stopped: load it again to go on");
    await $offlineClear();
  } finally {
    $idbRelease();
  }
}

// Listens for item 3's word from the origin's other pages.
function $offlineListen() {
  if ($offlineChannelCtor === null) return;
  try {
    const c = new $offlineChannelCtor($offlineChannelName);
    $apply($offlineOnMessage, c, [
      (e) => {
        if ($apply($offlineEventData, e, []) !== $offlineSelf) $pageSettle($offlineHeard());
      },
    ]);
    // The channel ends with the island (the dom runtime's header, item
    // 6): an island the page unmounted, or one that failed, hears no
    // later sign-out.
    $islandOnEnd(() => {
      $apply($offlineOnMessage, c, [null]);
      $apply($offlineChannelClose, c, []);
    });
  } catch (e) {
    // A page with no channel hears no other page.
  }
}

// Item 3's clear: the page's `storage` and every saved page.
async function $offlineClear() {
  try {
    if ($storageP !== null && $storageKey !== null && typeof $storageLength === "function" && $offlineArea !== null) {
      const area = $offlineArea;
      for (let i = $apply($storageLength, area, []) - 1; i >= 0; i--) {
        const k = $apply($storageKey, area, [i]);
        if (typeof k === "string" && $mStarts(k, "lsc:")) $apply($storageRemove, area, [k]);
      }
      // The key tells a later open to empty the IndexedDB store too, if
      // this clear cannot (below, where it is spent once it has). No
      // grant can name this key (`!` is in none).
      $apply($storageSet, area, [$offlineSignedOutKey, "1"]);
    }
  } catch (e) {
    $domConsoleLine("lsc: a sign-out could not clear storage: " + $errorText(e));
  }
  try {
    // This clear emptied the database: the key the clear above left for
    // it is spent; a page whose connection went leaves it for the next
    // open, which empties what is left and writes the stop mark.
    const emptied = await $idbClear();
    if (emptied && $offlineArea !== null && $storageRemove !== null) $apply($storageRemove, $offlineArea, [$offlineSignedOutKey]);
  } catch (e) {
    $domConsoleLine("lsc: a sign-out could not clear storage's database: " + $errorText(e));
  }
  try {
    if ($offlineCaches !== null && $offlineCacheNames !== null) {
      const names = await $apply($offlineCacheNames, $offlineCaches, []);
      for (const name of names) {
        if ($mStarts(name, $offlinePagesPrefix)) await $apply($offlineCacheDelete, $offlineCaches, [name]);
      }
    }
  } catch (e) {
    $domConsoleLine("lsc: a sign-out could not clear the saved pages: " + $errorText(e));
  }
}

// Reads `data-lsc-offline` and its lists from the module's script and
// starts the registration (or the drop) without waiting for it. "" when
// all is well, else why the root fails.
function $offlineOpen(script) {
  $offlineListen();
  const scope = $apply($domGetAttribute, script, ["data-lsc-offline"]);
  if ($offlineContainer === null || $offlineContainer === undefined || $offlineRegisterFn === null || $mUrl === null) {
    if (scope !== null) $domConsoleLine("lsc: this browser has no service workers, so the page runs online only");
    return "";
  }
  const origin = $offlineLocation.origin;
  const modulePath = $offlinePathOf($domModuleUrl, origin);
  if (scope === null) return "";
  if (scope === "off") {
    $pageSettle($offlineForget());
    return "";
  }
  if (!$mPatternOk(scope) || scope.indexOf("*") >= 0 || scope.indexOf("?") >= 0 || !scope.endsWith("/")) {
    return "data-lsc-offline holds \"" + scope + "\", which is not a same-origin path that ends in /";
  }
  const named = $apply($domGetAttribute, script, ["data-lsc-offline-worker"]);
  let worker = modulePath;
  if (named !== null) {
    if (!$mPatternOk(named) || named.indexOf("*") >= 0) {
      return "data-lsc-offline-worker holds \"" + named + "\", which is not an exact same-origin path";
    }
    worker = named;
  }
  if (worker === null) {
    return "data-lsc-offline needs a worker on the page's own origin: this module, " + $domModuleUrl + ", is not, so name one with data-lsc-offline-worker";
  }
  const shell = [];
  let bad = "";
  const shellText = $apply($domGetAttribute, script, ["data-lsc-offline-shell"]);
  $mEachWord(shellText === null ? "" : shellText, (w) => {
    if (w === "") return true;
    if (!$mPatternOk(w) || w.indexOf("*") >= 0) {
      bad = "data-lsc-offline-shell holds \"" + w + "\", which is not an exact same-origin path";
      return false;
    }
    shell.push(w);
    return true;
  });
  if (bad !== "") return bad;
  const pages = $mList();
  bad = $mReadPaths(script, "data-lsc-offline-pages", pages);
  if (bad !== "") return bad;
  if (pages.n === 0) $mAdd(pages, $offlineLocation.pathname);
  const patterns = [];
  for (let i = 0; i < pages.n; i++) patterns.push($mGet(pages.m, i));
  const config = { shell: shell, pages: patterns };
  const sep = worker.indexOf("?") >= 0 ? "&" : "?";
  const url = origin + worker + sep + $offlineParam + $apply($offlineEncode, globalThis, [$textJson.stringify(config)]);
  $pageSettle($offlineRegister(url, scope));
  return "";
}

// `url` as a TrustedScriptURL where the page enforces Trusted Types, from
// a policy that passes that URL alone; else `url` itself.
function $offlineTrustedUrl(url) {
  if ($offlineCreatePolicy === null || $offlineCreateScriptURL === null) return url;
  let policy;
  try {
    policy = $apply($offlineCreatePolicy, $offlineTrusted, [
      "lsc-offline",
      {
        createScriptURL: (u) => {
          if (u !== url) throw new $ErrorCtor("the lsc-offline policy passes only this page's worker URL");
          return u;
        },
      },
    ]);
  } catch (e) {
    // A page whose CSP names no lsc-offline policy: the plain URL, which
    // a page that does not enforce Trusted Types takes; one that does
    // refuses it, and the line then gives this reason.
    $offlinePolicyWhy = $errorText(e);
    return url;
  }
  return $apply($offlineCreateScriptURL, policy, [url]);
}

// Registers `url` for `scope`, unless a worker that is no LightScript
// worker (another app's own) holds the scope (item 1).
async function $offlineRegister(url, scope) {
  const first = $offlineFirst(url);
  if (first === url) return;
  if (first !== null) {
    $domConsoleLine(
      "lsc: data-lsc-offline: another LightScript module of this page registered the worker " + first +
        ", and this module's grant names " + url + ", so this module registers none: a page's modules must declare the same offline grant"
    );
    return;
  }
  try {
    const held = await $apply($offlineGetRegistrationFn, $offlineContainer, [scope]);
    const w = held === undefined || held === null ? null : held.active || held.waiting || held.installing;
    if (w !== null && new $mUrl(held.scope).pathname === scope) {
      if ($offlineStrip(w.scriptURL) === w.scriptURL) {
        $domConsoleLine(
          "lsc: data-lsc-offline: another service worker, " + w.scriptURL + ", holds the scope " + scope + ", so this page does not replace it"
        );
        return;
      }
      if (w.scriptURL !== url) {
        $domConsoleLine(
          "lsc: data-lsc-offline: this page's grant differs from the one the scope " + scope +
            "'s worker was registered with, so it replaces that worker: pages under one scope must declare the same offline grant"
        );
      }
    }
    await $apply($offlineRegisterFn, $offlineContainer, [$offlineTrustedUrl(url), { type: "module", scope: scope, updateViaCache: "none" }]);
  } catch (e) {
    // The browser's own error, the two causes the page owner can fix, and
    // the policy's refusal where there was one: a page whose CSP lists
    // other policies refuses `lsc-offline` yet may take the plain URL,
    // so that refusal is a clue, not the cause.
    $domConsoleLine(
      "lsc: data-lsc-offline: the browser refused the worker for " + scope + ": " + $errorText(e) +
        " (a scope wider than the worker's folder needs the server to send Service-Worker-Allowed: " + scope +
        " with it, and a page under Trusted Types needs trusted-types lsc-offline in its CSP)" +
        ($offlinePolicyWhy === "" ? "" : "; and the page's Trusted Types refused the policy lsc-offline (" + $offlinePolicyWhy + ")")
    );
  }
}

// The off switch (item 1): drops the LightScript worker whose scope
// covers this page, and its scope's two caches, with one line.
async function $offlineForget() {
  try {
    const r = await $apply($offlineGetRegistrationFn, $offlineContainer, []);
    if (r === undefined || r === null) return;
    const w = r.active || r.waiting || r.installing;
    if (w === null || $offlineStrip(w.scriptURL) === w.scriptURL) return;
    const scope = r.scope;
    await $apply($offlineDropFn, r, []);
    $domConsoleLine("lsc: data-lsc-offline=\"off\": the offline worker for " + scope + " is removed, with its saved pages");
    if ($offlineCaches !== null && $offlineCacheDelete !== null) {
      await $apply($offlineCacheDelete, $offlineCaches, ["lsc-offline:" + scope]);
      await $apply($offlineCacheDelete, $offlineCaches, [$offlinePagesPrefix + scope]);
    }
  } catch (e) {
    // Nothing to forget, or no way to: the page runs on.
  }
}

// The worker's declarations, from its own URL (item 1).
function $swConfig() {
  const href = import.meta.url;
  const stripped = $offlineStrip(href);
  let raw = null;
  try {
    raw = stripped === href ? null : JSON.parse(decodeURIComponent(href.slice(stripped.length + 1 + $offlineParam.length)));
  } catch (e) {
    raw = null;
  }
  const origin = globalThis.location.origin;
  const paths = (list, star) =>
    (Array.isArray(list) ? list : []).filter((p) => typeof p === "string" && $mPatternOk(p) && (star || p.indexOf("*") < 0));
  const shell = paths(raw === null ? null : raw.shell, false);
  const own = $offlinePathOf(stripped, origin);
  if (own !== null) shell.push(own);
  return { origin, shell: new Set(shell), pages: paths(raw === null ? null : raw.pages, true) };
}

function $swPageOk(config, path) {
  if (path.length > 100000) return false;
  for (const p of config.pages) if ($mPatternMatches(p, path)) return true;
  return false;
}

function $swShellCache() {
  return "lsc-offline:" + globalThis.registration.scope;
}

function $swPagesCache() {
  return $offlinePagesPrefix + globalThis.registration.scope;
}

function $swKey(config, path) {
  return new Request(config.origin + path);
}

function $swLine(line) {
  try {
    console.warn(line);
  } catch (e) {
    // The worker runs on without its line.
  }
}

// Whether `r` may be saved (item 2); a declared page that says
// `no-store` logs one line, since it then never opens offline.
function $swSavable(r, path) {
  if (r.status !== 200 || r.type !== "basic" || r.redirected) return false;
  const cc = r.headers.get("Cache-Control");
  if (cc !== null) {
    for (const part of cc.split(",")) {
      if (part.split("=")[0].trim().toLowerCase() === "no-store") {
        $swLine("lsc: offline: " + path + " came with Cache-Control: no-store, so it is not saved and will not open offline");
        return false;
      }
    }
  }
  const n = r.headers.get("Content-Length");
  return n === null || !(Number(n) > $offlineBodyMost);
}

// `r`'s body as a Blob, or null once it passes `most` bytes. A stated
// Content-Length over it never gets here (`$swSavable`); a body with none,
// or with a stated length its bytes outrun, is read a part at a time and
// dropped as soon as it passes, so the worker never holds more than
// `most` bytes of it.
async function $swBodyUpTo(r, most) {
  if (r.body === null) return new Blob([]);
  const reader = r.body.getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const got = await reader.read();
    if (got.done) break;
    size += got.value.byteLength;
    if (size > most) {
      await reader.cancel().catch(() => null);
      return null;
    }
    parts.push(got.value);
  }
  return new Blob(parts);
}

// The worker's saves, one at a time, in the order their bodies were read
// (`$swSave`): a save that counted the pages while another was between
// its count and its put would keep more than 32.
let $swSaving = Promise.resolve();

// Saves `r` under `path`, in the shell's cache or the pages'. Its body is
// read at once; the cache work waits its turn behind the saves before it.
async function $swSave(config, path, r, page) {
  const body = await $swBodyUpTo(r, $offlineBodyMost);
  if (body === null) {
    $swLine("lsc: offline: " + path + " is over 4 MiB, so it is not saved");
    return;
  }
  const turn = $swSaving.then(() => $swPut(config, path, r, body, page));
  $swSaving = turn.catch(() => null);
  return turn;
}

// One save's cache work: a page goes last in line, and the oldest go
// first, before the put, so the pages' cache never holds more than 32,
// not even while a save is under way or after the browser stops the
// worker in the middle of one. A page saved before keeps its copy all
// the while: the count leaves its own key out and never drops it, and
// the put replaces it and puts it last in line (the Cache API's put), so
// an offline visit while it is refreshed still finds it.
async function $swPut(config, path, r, body, page) {
  const cache = await caches.open(page ? $swPagesCache() : $swShellCache());
  const key = $swKey(config, path);
  if (page) {
    const kept = (await cache.keys()).filter((k) => k.url !== key.url);
    for (let i = 0; i + $offlinePagesMost <= kept.length; i++) {
      $swLine("lsc: offline: " + kept[i].url + " is dropped, the oldest of more than 32 saved pages");
      await cache.delete(kept[i]);
    }
  }
  await cache.put(key, new Response(body, { status: r.status, statusText: r.statusText, headers: r.headers }));
}

// The network's answer, `{r}`, or its error, `{e}`, or `{late}` once `ms`
// pass first.
function $swRace(net, ms) {
  return new Promise((resolve) => {
    let done = false;
    const timer = setTimeout(() => {
      if (done) return;
      done = true;
      resolve({ late: true });
    }, ms);
    net.then(
      (r) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve({ r });
      },
      (e) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve({ e });
      },
    );
  });
}

async function $swAnswer(config, event, path, page) {
  const request = event.request;
  const net = page ? $swPreloaded(event) : fetch(request);
  // What the network answers, whenever it does: a good answer refreshes
  // the copy, from a clone taken before the page reads the body, while
  // the page gets the answer at once (`waitUntil` keeps the worker alive
  // for the save).
  const settle = net.then(
    (r) => {
      if ($swSavable(r, path)) {
        const copy = r.clone();
        return $swSave(config, path, copy, page).then(
          () => r,
          () => r,
        );
      }
      return r;
    },
    () => null,
  );
  event.waitUntil(settle.catch(() => null));
  const got = await $swRace(net, page ? $offlinePageWait : $offlineShellWait);
  if (got.r !== undefined) {
    const r = got.r;
    if (r.status !== 502 && r.status !== 503 && r.status !== 504) return r;
  }
  const copy = await caches.match($swKey(config, path), { cacheName: page ? $swPagesCache() : $swShellCache(), ignoreVary: true });
  if (copy !== undefined) return copy;
  // No copy: the network's own answer, whenever it comes, unheld by the
  // save, which goes on under `waitUntil`.
  const late = await net.catch(() => null);
  return late === null ? Response.error() : late;
}

// A navigation's network answer: the browser's preload of it, started
// while this worker started, or a fetch where there is none. A preload
// that failed (a reset connection, the network gone) is that failure,
// not a second fetch: the server may have taken the request before the
// connection broke, and would then see it twice. A declared page then
// opens from its copy; any other navigation fails as it would with no
// worker.
function $swPreloaded(event) {
  return $Promise.resolve(event.preloadResponse).then((r) => r || fetch(event.request));
}

// Adds the worker's handlers (item 2). They must be added while the
// module is first evaluated.
function $swStart() {
  const config = $swConfig();
  globalThis.addEventListener("install", (event) => {
    event.waitUntil(
      (async () => {
        const cache = await caches.open($swShellCache());
        await cache.addAll(
          [...config.shell].map((p) => new Request(p, { credentials: "same-origin", cache: "reload", redirect: "error" })),
        );
        await globalThis.skipWaiting();
      })(),
    );
  });
  globalThis.addEventListener("activate", (event) => {
    event.waitUntil(
      (async () => {
        // The open pages a pattern matches, such as the one that
        // registered this worker, which loaded before it ran: saved
        // before the claim, so a page this worker controls has its copy.
        for (const client of await globalThis.clients.matchAll({ type: "window", includeUncontrolled: true })) {
          const path = $offlinePathOf(client.url, config.origin);
          if (path === null || !$swPageOk(config, path)) continue;
          try {
            const r = await fetch(new Request(path, { credentials: "same-origin", cache: "reload", redirect: "manual" }));
            if ($swSavable(r, path)) await $swSave(config, path, r, true);
          } catch (e) {
            // That page is saved on its next load instead.
          }
        }
        // Navigation preload: the browser starts a page's request while
        // this worker starts, so a navigation waits only for the slower
        // of the two, not for both in turn; every navigation in scope then
        // takes the preload (below), so none reaches the server twice.
        const preload = globalThis.registration.navigationPreload;
        if (preload) {
          try {
            await preload.enable();
          } catch (e) {
            // Without it, a navigation waits for this worker to start.
            $swLine("lsc: offline: navigation preload could not be enabled: " + $errorText(e));
          }
        }
        await globalThis.clients.claim();
      })(),
    );
  });
  globalThis.addEventListener("fetch", (event) => {
    const request = event.request;
    if (request.method !== "GET" || request.headers.has("LSC-Fields")) return;
    const path = $offlinePathOf(request.url, config.origin);
    if (path === null) return;
    const page = request.mode === "navigate";
    if (page && !$swPageOk(config, path)) {
      // Not one of its pages: the browser's preload, kept nowhere, so
      // the request reaches the server once.
      event.respondWith($swPreloaded(event));
      return;
    }
    if (!page && !config.shell.has(path)) return;
    event.respondWith($swAnswer(config, event, path, page));
  });
}

if ($swScope) $swStart();
