// ---------------------------------------------------------------------
// `fs.watch(path, recursive: r)`, `w.next()`, `w.next(timeout_ms: t)` and
// `now w.close()` (stdlib S2-02; docs/m11-files.md, "Watching a path").
// Only a program build contains this file, after jsgen-runtime-net.js.
//
// Native's watch (runtime/watch.lsc) keeps, for each directory it watches,
// the names in it, sorted by bytes, and takes what the system says only as
// a hint of where to look: a directory whose names may have changed is
// listed again and compared. This file does the same, with node's
// `fs.watch` for the hints, so both targets give the same events for the
// same changes:
// 1. The hints. On Linux, a node watcher on each directory (inotify); on
//    macOS, one recursive watcher on the root (FSEvents), whose names are
//    paths under it. A `rename` hint, or one with no name, makes the
//    directory dirty; a `change` hint for a name that is no directory
//    stats that name again. A watched file has a node watcher of its own.
// 2. A pass, 10 ms after a hint, or at once in `next`, lists at most 64
//    dirty directories again (`readdir`, then `lstat` of each name for its
//    inode, its type and its times), in a walk that enters each directory
//    from the root's real path without following a link, as every listing
//    under `fs.under` does (`$fsConfined`). A name gone is "removed", a new
//    one "created", a name gone and a name come with the same inode, device
//    and kind in one pass "renamed", and a name kept whose size, mtime or
//    ctime changed "modified". Native has no times in its listing and takes
//    "modified" from its hints alone; a change that both see gives one
//    "modified" either way.
// 3. The events wait in a queue of at most 4,096, with native's rules: one
//    the same as an event still waiting is dropped, and so is a "modified"
//    whose path has a "created" waiting; past the bound, and wherever the
//    watch cannot follow (a listing or a node watcher failed, a directory
//    deeper than 128 or whose name is not UTF-8), one "overflow" for the
//    root joins the queue.
// 4. Waiting. A task in `next` parks as an accept does (`$listenerAccept`),
//    counts as a host operation, and a ref'd timer holds node's event loop
//    while any task waits; the watchers and the pass timer are unref'd, so
//    an idle watch never keeps a finished program alive, as native's
//    process exits when `main` returns.
// ---------------------------------------------------------------------

import { watch as $fsWatchImport } from "node:fs";
import { EventEmitter as $EventEmitterImport } from "node:events";

const $fsWatchFn = $fsWatchImport;
const $emitterOn = $EventEmitterImport.prototype.on;
// `FSWatcher.prototype.close`, which node does not export: taken from the
// first watcher's prototype, as an own data property.
let $watcherCloseFn = null;
const $watchTree = process.platform === "darwin";
const $watchDirOptions = $ObjectFreeze({ __proto__: null, persistent: false, recursive: false, encoding: "buffer" });
const $watchTreeOptions = $ObjectFreeze({ __proto__: null, persistent: false, recursive: true, encoding: "buffer" });
const $watchMaxEvents = 4096;
const $watchBudget = 64;
const $watchMaxDepth = 128;
const $watchPassMs = 10;
const $watchKeepMs = 2147483647;

class $WatchStamp extends $Stamp {
  #w;
  constructor(o, w) {
    super(o);
    this.#w = w;
  }
  static state(h) {
    return h.#w;
  }
  static is(h) {
    return typeof h === "object" && h !== null && #w in h;
  }
}

const $watchOf = $WatchStamp.state;
const $isWatch = $WatchStamp.is;

// A watch: the path as given and its real path, the outermost prefix of
// its `fs.under` narrowing ("" for the root `fs`), its directories, the
// events waiting, and the tasks waiting in `next`.
function $WatchState(given, root, outer, recursive) {
  this.wGiven = given;
  this.wRoot = root;
  this.wOuter = outer;
  this.wRecursive = recursive;
  this.wDirectory = false;
  // A watched file's identity, size and times, and its node watcher.
  this.wIno = -1n;
  this.wDev = -1n;
  this.wSize = -1n;
  this.wMtime = -1n;
  this.wCtime = -1n;
  this.wFile = null;
  // The file's node watcher closed by `$watchPause`, to start again, and
  // whether a start since failed (`$watchResume`).
  this.wPaused = false;
  this.wFailed = false;
  // The root's recursive watcher on macOS.
  this.wTree = null;
  this.wDirs = new $Array(0);
  this.wDirCount = 0;
  this.wFree = new $Array(0);
  this.wFreeCount = 0;
  // Each directory followed, by its path relative to the root.
  this.wByRel = new $MapCtor();
  this.wCands = new $Array(0);
  this.wCandCount = 0;
  // How many directories are dirty; whether a pass's "created" are left
  // for the passes after, and the candidate they go on from.
  this.wDirtyCount = 0;
  this.wCreating = false;
  this.wCreateAt = 0;
  this.wEvents = new $Array(0);
  this.wHead = 0;
  this.wEnd = 0;
  // The last "created" or "modified" waiting for each path, and how many
  // "created", "removed", "renamed" and "overflow" events have joined the
  // queue (native's `waitsLike`).
  this.wKeys = new $MapCtor();
  this.wShape = 0;
  this.wOverflow = false;
  this.wEnded = false;
  this.wClosed = false;
  // Whether this watch counts in `$watchOpen` (`$watchHandle`).
  this.wCounted = false;
  this.wGone = false;
  this.wTimer = null;
  this.wKeep = null;
  this.wWaitHead = null;
  this.wWaitTail = null;
  // The directories with names a `change` hint marked, to state again at
  // the next pass (`$watchRestat`, `$watchRestale`).
  this.wStaleDirs = new $Array(0);
  this.wStaleDirCount = 0;
  // macOS: memory that V8 counts as external, for what FSEvents holds
  // outside its heap (`$watchHeldBytes`).
  this.wHeld = null;
}
$WatchState.prototype = $NoProto;

// A directory: its path relative to the root ("" for the root), its
// parent's index, its depth, its entries sorted by bytes, its state (1
// followed, 2 removed in this pass, which keeps its path for the pass's
// events), whether it is dirty, and its node watcher (Linux).
function $WatchDir(rel, parent, depth) {
  this.dRel = rel;
  this.dParent = parent;
  this.dDepth = depth;
  this.dEntries = new $Array(0);
  this.dCount = 0;
  this.dState = 1;
  // Set by `$watchNewDir`, which counts it.
  this.dDirty = false;
  this.dWatcher = null;
  // A pass's marks (`$watchMarkRemovals`); whether its next listing gives
  // no "created" (followed on a retry, or listed after its listings
  // failed); whether its listing failed, which its parent's listings try
  // again; whether a listing of it worked.
  this.dMark = 0;
  this.dQuiet = false;
  this.dRetry = false;
  this.dListed = false;
  // The directory's inode and birth time, -1n when not known: a directory
  // made at its path after it went is another one (native's `lostDir`).
  this.dIno = -1n;
  this.dBirth = -1n;
  // A listing in parts (`$watchListDir`): its names read and the entries
  // stated so far, or null; and whether a hint came while it was in
  // parts, so the directory is listed again once it is whole.
  this.dPartial = null;
  this.dAgain = false;
  // Its entries a `change` hint marked, from `dStaleAt` on, and whether it
  // is in the watch's `wStaleDirs`.
  this.dStale = new $Array(0);
  this.dStaleCount = 0;
  this.dStaleAt = 0;
  this.dStaleQueued = false;
  // Its node watcher closed by `$watchPause`, to start again, and whether
  // a start since failed (`$watchResume`).
  this.dPaused = false;
  this.dFailed = false;
}
$WatchDir.prototype = $NoProto;

// A directory's names, read, and the first `at` of them stated into
// `items`.
function $WatchPartial(raw, n) {
  this.raw = raw;
  this.n = n;
  this.at = 0;
  this.items = new $Array(0);
}
$WatchPartial.prototype = $NoProto;

// A name in a directory: its bytes, its text (lossy), whether the bytes
// are UTF-8, and its `lstat`: inode, device, kind (4 a directory, 8 a
// regular file, 10 a link, 0 another or unknown), size, mtime and ctime;
// and the index of its directory record when the watch follows it.
function $WatchEntry(name, text, valid, st) {
  this.eName = name;
  this.eText = text;
  this.eValid = valid;
  this.eIno = st === null ? -1n : st.ino;
  this.eDev = st === null ? -1n : st.dev;
  this.eType = st === null ? 0 : $watchKind(st.mode);
  this.eSize = st === null ? -1n : st.size;
  this.eMtime = st === null ? -1n : st.mtimeNs;
  this.eCtime = st === null ? -1n : st.ctimeNs;
  // Its birth time, 0n where the file system keeps none: a file made in a
  // freed inode has a new one, so it never reads as the old file renamed.
  this.eBirth = st === null ? -1n : st.birthtimeNs;
  this.eSub = -1;
  // Gone in a pass that gave its name another file.
  this.eReplaced = false;
  // From its listing to its "created" or "renamed": a removal in the same
  // pass gives it no "removed" (native's `newBit`).
  this.eNew = false;
  // A directory the watch could not follow, tried again at its parent's
  // listings (native's `retryBit`); a name come with no "created"
  // (native's `quietBit`).
  this.eRetry = false;
  this.eQuiet = false;
  // Marked by a `change` hint, to be stated again (`$watchRestat`).
  this.eStale = false;
  // Listed, then not there for its `lstat` (`$watchStatGone`).
  this.eVanished = false;
  // A record `$watchCompare` kept for a name gone before its `lstat`: the
  // next such reading in a row is not kept again (native's `vanishedBit`).
  this.eKeptGone = false;
}
$WatchEntry.prototype = $NoProto;

// One pass's name gone (2) or come (1), its pair's index, and its twin's:
// for a name replaced, its file gone and its file come (native's).
function $WatchCand(kind, dir, entry) {
  this.cKind = kind;
  this.cDir = dir;
  this.cEntry = entry;
  this.cPair = -1;
  this.cTwin = -1;
}
$WatchCand.prototype = $NoProto;

function $WatchEvent(kind, path, from, key, shape) {
  this.vKind = kind;
  this.vPath = path;
  this.vFrom = from;
  this.vKey = key;
  this.vShape = shape;
}
$WatchEvent.prototype = $NoProto;

// A task's wait in `next`: the event handed to it (`raw`, a `$WatchEvent`)
// stays here until its frame resumes, so a stop that comes first gives it
// back (`$watchNextTask`).
function $WatchWait(task) {
  this.task = task;
  this.timer = null;
  this.next = null;
  this.raw = null;
}
$WatchWait.prototype = $NoProto;

function $watchKind(mode) {
  const kind = mode & 0o170000n;
  if (kind === 0o040000n) return 4;
  if (kind === 0o100000n) return 8;
  if (kind === 0o120000n) return 10;
  return 0;
}

// An `lstat` with `ctimeNs` too, which `$statOf` leaves out.
function $watchStatOf(st) {
  const rec = $statOf(st);
  rec.ctimeNs = $statField(st, "ctimeNs");
  rec.birthtimeNs = $statField(st, "birthtimeNs");
  return rec;
}

// ---------------------------------------------------------------------
// Paths and bytes.
// ---------------------------------------------------------------------

// `a` and `b` joined by "/", as native's `appendPart` and `fs.walk` join
// them: no "/" after an empty `a` or one that ends in "/".
function $watchJoin(a, b) {
  if (b === "") return a;
  if (a === "") return b;
  if ($codePointAt(a, a.length - 1) === 47) return a + b;
  return a + "/" + b;
}

// The path of `text` in the directory `d` as the program would write it.
function $watchPathOf(w, d, text) {
  return $watchJoin($watchJoin(w.wGiven, d.dRel), text);
}

// -1, 0 or 1: how the bytes `a` sort against `b`.
function $watchOrder(a, b) {
  const x = $byteLength(a);
  const y = $byteLength(b);
  const n = x < y ? x : y;
  for (let i = 0; i < n; i++) {
    if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
  }
  return x < y ? -1 : x > y ? 1 : 0;
}

// The entry of `d` named `name` (bytes), by binary search, or -1.
function $watchFind(d, name) {
  let low = 0;
  let high = d.dCount;
  while (low < high) {
    const middle = (low + high) >> 1;
    const order = $watchOrder(d.dEntries[middle].eName, name);
    if (order === 0) return middle;
    if (order < 0) low = middle + 1;
    else high = middle;
  }
  return -1;
}

// The bytes `u8` as a name node opens: a copy with an own `href` of
// `undefined`, which node never reads as a URL (`$fsName`).
function $watchBytesName(u8) {
  const n = $byteLength(u8);
  const copy = new $Uint8ArrayCtor(n);
  for (let i = 0; i < n; i++) copy[i] = u8[i];
  $ObjectDefineProperty(copy, "href", $fsHrefUndefined);
  return copy;
}

// `lstat` of the name `entry` in the directory the walk entered, or null.
// Under node's permission model a name must be a string, so one that is
// not UTF-8 is not read.
// `$watchStatGone` when the name went between the listing and its
// `lstat` (ENOENT).
function $watchStatHere(name, text, valid) {
  try {
    if (valid) return $watchStatOf($fsLstatSyncImport($fsName(text), $fsBigStats));
    if ($permissionModel) return null;
    return $watchStatOf($fsLstatSyncImport($watchBytesName(name), $fsBigStats));
  } catch (e) {
    return $fsCode(e) === "ENOENT" ? $watchStatGone : null;
  }
}

// A name listed that went before its `lstat`. One the directory held
// already keeps its record (`$watchCompare`), once in a row (`eKeptGone`),
// as native keeps it where
// getdents gives its type (native compares names by getdents' inode and
// type, and states one only where the listing gives none): with no stat
// it read as another file at its path, so a directory being removed gave
// "created" before its "removed" (tests/fs_watch.rs,
// a_tree_made_and_removed_leaves_nothing_behind, under load). Its going
// hints its directory, which is listed again. A new name is kept as any
// unstated one, as before.
const $watchStatGone = $ObjectFreeze({ __proto__: null });

// Sorts `items[0..n)` by name, merging runs through a second array.
function $watchSort(items, n) {
  let from = items;
  let to = new $Array(n);
  for (let width = 1; width < n; width *= 2) {
    for (let low = 0; low < n; low += 2 * width) {
      const middle = low + width < n ? low + width : n;
      const high = middle + width < n ? middle + width : n;
      let i = low;
      let j = middle;
      for (let k = low; k < high; k++) {
        if (j >= high || (i < middle && $watchOrder(from[j].eName, from[i].eName) >= 0)) {
          $listSet(to, k, from[i]);
          i += 1;
        } else {
          $listSet(to, k, from[j]);
          j += 1;
        }
      }
    }
    const swap = from;
    from = to;
    to = swap;
  }
  return from;
}

// ---------------------------------------------------------------------
// The queue.
// ---------------------------------------------------------------------

function $watchWaiting(w) {
  return w.wEnd - w.wHead;
}

function $watchAppend(w, event) {
  if (w.wHead > 0 && w.wHead === w.wEnd) {
    w.wEvents = new $Array(0);
    w.wHead = 0;
    w.wEnd = 0;
  }
  $listSet(w.wEvents, w.wEnd, event);
  w.wEnd += 1;
}

// One "overflow" for the root joins the queue, unless one waits.
function $watchOverflow(w) {
  if (w.wOverflow) return;
  w.wOverflow = true;
  w.wShape += 1;
  $watchAppend(w, new $WatchEvent("overflow", w.wGiven, null, null, w.wShape));
}

// An event joins the queue: a "modified" dropped when a "created" or
// "modified" of its path waits with no "created", "removed", "renamed" or
// "overflow" after it (native's `waitsLike`), an "overflow" in its place
// when 4,096 wait.
function $watchPush(w, kind, path, from) {
  if (kind === "modified") {
    const like = $apply($mapGetFn, w.wKeys, [path]);
    if (like !== undefined && like.vShape === w.wShape) return;
  }
  if ($watchWaiting(w) - (w.wOverflow ? 1 : 0) >= $watchMaxEvents) {
    $watchOverflow(w);
    return;
  }
  if (kind !== "modified") w.wShape += 1;
  const keyed = kind === "created" || kind === "modified";
  const event = new $WatchEvent(kind, path, from, keyed ? path : null, w.wShape);
  if (keyed) $apply($mapSetFn, w.wKeys, [path, event]);
  $watchAppend(w, event);
}

function $watchPushAt(w, kind, d, text) {
  $watchPush(w, kind, $watchPathOf(w, d, text), null);
}

// The first event waiting, out of the queue, or null when none waits.
function $watchTake(w) {
  if (w.wHead >= w.wEnd) return null;
  const event = w.wEvents[w.wHead];
  w.wHead += 1;
  if (event.vKind === "overflow") w.wOverflow = false;
  if (event.vKey !== null && $apply($mapGetFn, w.wKeys, [event.vKey]) === event) {
    $apply($mapDeleteFn, w.wKeys, [event.vKey]);
  }
  return event;
}

// The event `event` as the program's `WatchEvent`.
function $watchValue(event) {
  return $watchEventMake(event.vKind, event.vPath, event.vFrom);
}

// S2-02 third review: an event taken for a task that stopped before its
// frame resumed goes back to the head of the queue, for the next `next`,
// and to a task that waits (a cancel between the take and the resume
// dropped it, with no "overflow"). An "overflow" goes back only when none
// waits since; a watch closed since has no events.
function $watchGiveBack(w, wait) {
  const event = wait.raw;
  wait.raw = null;
  if (w.wClosed) return;
  if (event.vKind === "overflow") {
    if (w.wOverflow) return;
    w.wOverflow = true;
  }
  if (w.wHead > 0) {
    w.wHead -= 1;
    $listSet(w.wEvents, w.wHead, event);
  } else {
    const n = w.wEnd;
    const events = new $Array(n + 1);
    $listSet(events, 0, event);
    for (let i = 0; i < n; i++) $listSet(events, i + 1, w.wEvents[i]);
    w.wEvents = events;
    w.wEnd = n + 1;
  }
  if (event.vKey !== null && $apply($mapGetFn, w.wKeys, [event.vKey]) === undefined) {
    $apply($mapSetFn, w.wKeys, [event.vKey, event]);
  }
  $watchDeliver(w);
}

// ---------------------------------------------------------------------
// Directories.
// ---------------------------------------------------------------------

function $watchLive(w, index) {
  return index >= 0 && index < w.wDirCount && w.wDirs[index] !== null && w.wDirs[index].dState === 1;
}

function $watchNewDir(w, rel, parent, depth) {
  const d = new $WatchDir(rel, parent, depth);
  let index;
  if (w.wFreeCount > 0) {
    w.wFreeCount -= 1;
    index = w.wFree[w.wFreeCount];
  } else {
    index = w.wDirCount;
    w.wDirCount += 1;
  }
  $listSet(w.wDirs, index, d);
  $apply($mapSetFn, w.wByRel, [rel, index]);
  $watchSetDirty(w, d, true);
  return index;
}

function $watchCloseWatcher(watcher) {
  if (watcher === null || $watcherCloseFn === null) return;
  try {
    $apply($watcherCloseFn, watcher, []);
  } catch (e) {
    // Closed already.
  }
}

// A node watcher on `path` (a real path) that calls `hint(type, name)`,
// or the error code when node refuses one.
function $watchStartWatcher(w, path, options, hint) {
  let watcher;
  try {
    watcher = $fsWatchFn($fsName(path), options, hint);
  } catch (e) {
    return $fsCode(e);
  }
  if ($watcherCloseFn === null) {
    const close = $ownValue($ObjectGetPrototypeOf(watcher), "close");
    if (typeof close === "function") $watcherCloseFn = close;
  }
  try {
    $apply($emitterOn, watcher, [
      "error",
      () => {
        $watchCloseWatcher(watcher);
        if (w.wClosed || w.wEnded) return;
        $watchOverflow(w);
        $watchMarkAll(w);
        $watchSchedule(w);
      },
    ]);
  } catch (e) {
    $watchCloseWatcher(watcher);
    return $noErrno;
  }
  return watcher;
}

// The real path of the directory `d`.
function $watchRealOf(w, d) {
  if (d.dRel === "") return w.wRoot;
  return w.wRoot === "/" ? "/" + d.dRel : w.wRoot + "/" + d.dRel;
}

// The directory `index`'s own node watcher (Linux): null, or the error
// code.
function $watchDirStart(w, index) {
  if ($watchTree) return null;
  const d = w.wDirs[index];
  const watcher = $watchStartWatcher(w, $watchRealOf(w, d), $watchDirOptions, (type, name) =>
    $watchHint(w, d, type, name),
  );
  if (typeof watcher === "string") return watcher;
  d.dWatcher = watcher;
  return null;
}

function $watchMarkAll(w) {
  for (let i = 0; i < w.wDirCount; i++) if ($watchLive(w, i)) $watchSetDirty(w, w.wDirs[i], true);
}

// Frees each directory a pass removed.
function $watchReap(w) {
  for (let i = 0; i < w.wDirCount; i++) {
    const d = w.wDirs[i];
    if (d === null || d.dState !== 2) continue;
    if ($apply($mapGetFn, w.wByRel, [d.dRel]) === i) $apply($mapDeleteFn, w.wByRel, [d.dRel]);
    $listSet(w.wDirs, i, null);
    $listSet(w.wFree, w.wFreeCount, i);
    w.wFreeCount += 1;
  }
}

// ---------------------------------------------------------------------
// Listing a directory again.
// ---------------------------------------------------------------------

// Runs `act()` in the directory `rel` under the root, entered from the
// root's real path one directory at a time with no link followed
// (`$fsConfined`; from "/" on the root `fs`): its result, or the error
// code of the walk.
function $watchIn(w, rel, act) {
  const op = { __proto__: null, fsCode: null };
  const target = rel === "" ? w.wRoot : w.wRoot === "/" ? "/" + rel : w.wRoot + "/" + rel;
  return $fsConfined(op, w.wOuter === "" ? "/" : w.wOuter, target === "/" ? "/." : target + "/.", act, (code) =>
    code === null ? $noErrno : code,
  );
}

// The names of the directory the walk entered, as a `$WatchPartial`, or
// an error code.
function $watchReadHere() {
  let raw;
  try {
    raw = $fsReaddirSync(".", $fsAsBuffer);
  } catch (e) {
    return $fsCode(e);
  }
  const n = raw.length;
  const names = new $Array(0);
  let count = 0;
  for (let i = 0; i < n; i++) {
    const name = raw[i];
    const len = $byteLength(name);
    if ((len === 1 && name[0] === 46) || (len === 2 && name[0] === 46 && name[1] === 46)) continue;
    $listSet(names, count, name);
    count += 1;
  }
  return new $WatchPartial(names, count);
}

// States the names of `p` from `p.at`, at most `limit` of them (-1 for
// no bound), in the directory the walk entered.
function $watchStatNames(p, limit) {
  const end = limit < 0 || p.n - p.at <= limit ? p.n : p.at + limit;
  for (let i = p.at; i < end; i++) {
    const name = p.raw[i];
    const len = $byteLength(name);
    const strict = $utf8Decode(name, len, true);
    const valid = strict !== null;
    const text = valid ? strict : $utf8Lossy(name, len);
    const copy = new $Uint8ArrayCtor(len);
    for (let k = 0; k < len; k++) copy[k] = name[k];
    const stat = $watchStatHere(copy, text, valid);
    const entry = new $WatchEntry(copy, text, valid, stat === $watchStatGone ? null : stat);
    entry.eVanished = stat === $watchStatGone;
    $listSet(p.items, i, entry);
    p.raw[i] = null;
  }
  p.at = end;
}

// Native lists a directory whole, outside the loop's lock
// (runtime/watch.lsc, `runPass`); node's thread is its loop, and node
// states each name it lists, so a directory of 20,000 names held the loop
// for half a second (the S2-02 second review's ticker). So node lists a
// directory in parts: a pass states at most this many names, and a
// directory with more is listed on over the passes after, its names as
// they were read at the first. A hint for it meanwhile lists it again
// once it is whole (`dAgain`).
const $watchPassStats = 2048;

// The entries of `d`, the directory the walk entered, sorted: all of them
// once at most `limit` more names are stated (-1 for no bound), else null,
// with the rest for the next call. An error code when the listing failed,
// "RACE" when another directory has its path now.
function $watchListDir(d, limit) {
  if (d.dIno >= 0n) {
    let st;
    try {
      st = $fsLstatSyncImport(".", $fsBigStats);
    } catch (e) {
      d.dPartial = null;
      return $fsCode(e);
    }
    if ($statField(st, "ino") !== d.dIno || $statField(st, "birthtimeNs") !== d.dBirth) {
      d.dPartial = null;
      return "RACE";
    }
  }
  if (d.dPartial === null) {
    const read = $watchReadHere();
    if (typeof read === "string") return read;
    d.dPartial = read;
  }
  const p = d.dPartial;
  $watchStatNames(p, limit);
  if (p.at < p.n) return null;
  d.dPartial = null;
  return $watchSort(p.items, p.n);
}

// Whether a failed listing means the directory is not there (any more):
// missing, no directory, or a link where the walk wanted one.
function $watchNotThere(code) {
  return code === "ENOENT" || code === "ENOTDIR" || code === "ELOOP" || code === "RACE";
}

// Lists the directory `index` again and compares (native's `relist`),
// stating at most `limit` names (-1 for no bound): the listing may take
// more than one call (`$watchListDir`). How many names it stated.
function $watchRelist(w, index, limit) {
  const d = w.wDirs[index];
  const before = d.dPartial === null ? 0 : d.dPartial.at;
  const listed = $watchIn(w, d.dRel, () => $watchListDir(d, limit));
  const stated = d.dPartial === null ? 0 : d.dPartial.at - before;
  if (listed === null) return stated;
  const again = d.dAgain;
  d.dAgain = false;
  d.dPartial = null;
  $watchSetDirty(w, d, again);
  if (typeof listed === "string") {
    if (!$watchNotThere(listed)) {
      // Its parent's next listing tries it again; a directory never listed
      // gives no "created" for the names it held all along.
      $watchOverflow(w);
      d.dRetry = true;
      if (!d.dListed) d.dQuiet = true;
    }
    // Not at its path: the parent's listing says whether it went or moved
    // (native's `relist`); the root's absence ends the watch.
    else if (index === 0) w.wGone = true;
    else if ($watchLive(w, d.dParent)) $watchSetDirty(w, w.wDirs[d.dParent], true);
    return stated;
  }
  // A listing that works after one that failed: the program listed the
  // tree again without it.
  if (d.dRetry && d.dQuiet) $watchOverflow(w);
  d.dRetry = false;
  d.dListed = true;
  $watchCompare(w, index, listed, listed.length);
  d.dQuiet = false;
  $watchRetryDirs(w, index);
  return listed.length - before;
}

// Each directory in the directory `index` that the watch could not follow,
// or whose listing failed: tried again (native's `retryDirs`).
function $watchRetryDirs(w, index) {
  if (!w.wRecursive) return;
  const d = w.wDirs[index];
  for (let i = 0; i < d.dCount; i++) {
    const e = d.dEntries[i];
    if (e.eNew || e.eType !== 4) continue;
    if (e.eSub >= 0) {
      if ($watchLive(w, e.eSub) && w.wDirs[e.eSub].dRetry) $watchSetDirty(w, w.wDirs[e.eSub], true);
    } else if (e.eRetry) {
      e.eRetry = false;
      $watchFollow(w, index, e, true);
    }
  }
}

function $watchCompare(w, index, fresh, n) {
  const d = w.wDirs[index];
  const old = d.dEntries;
  const m = d.dCount;
  let i = 0;
  let j = 0;
  let vanished = false;
  while (i < m || j < n) {
    const a = i < m ? old[i] : null;
    const b = j < n ? fresh[j] : null;
    const order = a === null ? 1 : b === null ? -1 : $watchOrder(a.eName, b.eName);
    if (order < 0) {
      $watchAddCand(w, 2, index, a);
      i += 1;
    } else if (order > 0) {
      $watchAddCand(w, 1, index, b);
      j += 1;
    } else {
      // The bound (as native's `compare`): a held name gone before its
      // `lstat` twice in a row, as a stale listing gives it (an NFS, FUSE or
      // SMB cache that lists a name `lstat` no longer finds), is not kept
      // again: it falls to the comparison below with no stat, as before the
      // record was kept, and lists nothing again. Without it, each pass
      // would list the directory again at once for as long as the cache
      // stays stale. A fresh record, from a "same" match, starts unmarked.
      if (b.eVanished && !a.eKeptGone) {
        // Gone before its `lstat`: the record it had stays, and the
        // directory is listed again, so its going is seen even when the
        // hint for it came before this listing. Marked, so this happens
        // once in a row.
        a.eKeptGone = true;
        $listSet(fresh, j, a);
        vanished = true;
      } else if (a.eIno === b.eIno && a.eBirth === b.eBirth && (a.eType === 4) === (b.eType === 4)) {
        // The same file: its record stays, with its new times.
        if (a.eType !== 4 && (a.eSize !== b.eSize || a.eMtime !== b.eMtime || a.eCtime !== b.eCtime)) {
          $watchPushAt(w, "modified", d, b.eText);
        }
        b.eSub = a.eSub;
        b.eRetry = a.eRetry;
      } else {
        // Replaced: the new file's event stands for the name (`$watchDrop`).
        a.eReplaced = true;
        const was = $watchAddCand(w, 2, index, a);
        const come = $watchAddCand(w, 1, index, b);
        w.wCands[was].cTwin = come;
        w.wCands[come].cTwin = was;
      }
      i += 1;
      j += 1;
    }
  }
  d.dEntries = fresh;
  d.dCount = n;
  if (vanished) $watchSetDirty(w, d, true);
}

function $watchAddCand(w, kind, index, entry) {
  if (kind === 1) {
    entry.eNew = true;
    entry.eQuiet = w.wDirs[index].dQuiet;
  }
  const at = w.wCandCount;
  $listSet(w.wCands, at, new $WatchCand(kind, index, entry));
  w.wCandCount += 1;
  return at;
}

// A `change` hint for `name` in `d`: the name is marked, and the next pass
// states it again (`$watchRestale`); a name not there makes `d` dirty. The
// S2-02 third review: each hint stated its name at once, in a walk from
// the root (`$watchIn`) on node's only thread, so 17,000 writes a second
// to a thousand files held the loop 11 s.
function $watchRestat(w, d, name) {
  const at = $watchFind(d, name);
  if (at < 0) {
    $watchSetDirty(w, d, true);
    return;
  }
  const e = d.dEntries[at];
  // A directory not followed, as one that a `chmod` lets be read now: its
  // parent's listing tries it again.
  if (e.eType === 4) {
    if (e.eRetry || (e.eSub >= 0 && $watchLive(w, e.eSub) && w.wDirs[e.eSub].dRetry)) $watchSetDirty(w, d, true);
    return;
  }
  // Its "created" waits for a later pass: nothing comes before it.
  if (e.eNew || e.eStale) return;
  e.eStale = true;
  $listSet(d.dStale, d.dStaleCount, e);
  d.dStaleCount += 1;
  if (!d.dStaleQueued) {
    d.dStaleQueued = true;
    $listSet(w.wStaleDirs, w.wStaleDirCount, d);
    w.wStaleDirCount += 1;
  }
}

// The names `change` hints marked, stated again, at most `limit` of them,
// each directory's in one walk from the root: a new size or time is
// "modified", and a name gone or replaced makes its directory dirty. How
// many it stated.
function $watchRestale(w, limit) {
  let stated = 0;
  const n = w.wStaleDirCount;
  let i = 0;
  for (; i < n && stated < limit; i++) {
    const d = w.wStaleDirs[i];
    stated += $watchRestaleDir(w, d, limit - stated);
    if (d.dStaleQueued) break;
  }
  if (i >= n) {
    w.wStaleDirs = new $Array(0);
    w.wStaleDirCount = 0;
  } else if (i > 0) {
    const rest = new $Array(n - i);
    for (let k = i; k < n; k++) $listSet(rest, k - i, w.wStaleDirs[k]);
    w.wStaleDirs = rest;
    w.wStaleDirCount = n - i;
  }
  return stated;
}

function $watchUnstale(d) {
  for (let k = d.dStaleAt; k < d.dStaleCount; k++) d.dStale[k].eStale = false;
  d.dStale = new $Array(0);
  d.dStaleCount = 0;
  d.dStaleAt = 0;
  d.dStaleQueued = false;
}

function $watchRestaleDir(w, d, limit) {
  if (d.dState !== 1) {
    $watchUnstale(d);
    return 0;
  }
  const from = d.dStaleAt;
  const end = d.dStaleCount - from > limit ? from + limit : d.dStaleCount;
  const stats = new $Array(end - from);
  const walked = $watchIn(w, d.dRel, () => {
    for (let k = from; k < end; k++) {
      const e = d.dStale[k];
      $listSet(stats, k - from, $watchStatHere(e.eName, e.eText, e.eValid));
    }
    return null;
  });
  if (typeof walked === "string") {
    $watchUnstale(d);
    $watchSetDirty(w, d, true);
    return end - from;
  }
  for (let k = from; k < end; k++) {
    const e = d.dStale[k];
    e.eStale = false;
    // A listing since took its place, and compared its times.
    const at = $watchFind(d, e.eName);
    if (at < 0 || d.dEntries[at] !== e || e.eNew) continue;
    const st = stats[k - from];
    // Gone before its `lstat` (`$watchStatGone`) is named, not left to the
    // marker having no `ino`.
    if (st === null || st === $watchStatGone || st.ino !== e.eIno) {
      $watchSetDirty(w, d, true);
      continue;
    }
    if (st.size !== e.eSize || st.mtimeNs !== e.eMtime || st.ctimeNs !== e.eCtime) {
      e.eSize = st.size;
      e.eMtime = st.mtimeNs;
      e.eCtime = st.ctimeNs;
      $watchPushAt(w, "modified", d, e.eText);
    }
  }
  d.dStaleAt = end;
  if (end >= d.dStaleCount) {
    d.dStale = new $Array(0);
    d.dStaleCount = 0;
    d.dStaleAt = 0;
    d.dStaleQueued = false;
  }
  return end - from;
}

// ---------------------------------------------------------------------
// A pass (native's `settle`).
// ---------------------------------------------------------------------

// Native's `passNames` and `passCreations`.
const $watchPassNames = 4096;
const $watchPassCreations = 1024;

// Whether the directory `d` is dirty, with the count of those that are.
function $watchSetDirty(w, d, dirty) {
  if (dirty && d.dPartial !== null) d.dAgain = true;
  if (d.dDirty === dirty) return;
  d.dDirty = dirty;
  w.wDirtyCount += dirty ? 1 : -1;
}

// Whether a pass has work: a dirty directory, "created" left, the root
// gone, a name to state again.
function $watchDue(w) {
  return w.wDirtyCount > 0 || w.wCreating || w.wGone || w.wStaleDirCount > 0;
}

// Lists at most `budget` dirty directories (-1 for no bound), and no more
// once 4,096 names changed in those it listed, or once it stated 2,048
// names (`$watchPassStats`; with a budget only); then gives the events, at
// most 1,024 "created" unless `quiet`. "Created" left over come first in
// the passes after, before any directory is listed again. Whether work is
// left (native's `settle`).
function $watchSettle(w, budget, quiet) {
  // The names `change` hints marked first, as natively a write's
  // "modified" comes at its hint.
  // Half the pass's stats, while directories wait to be listed.
  const share = w.wDirtyCount > 0 ? $watchPassStats / 2 : $watchPassStats;
  const restated = budget >= 0 && w.wStaleDirCount > 0 ? $watchRestale(w, share) : 0;
  if (w.wCreating) {
    if (!$watchCreations(w, quiet)) return true;
    $watchEndPass(w);
    return w.wDirtyCount > 0 || w.wStaleDirCount > 0;
  }
  if (!w.wGone) {
    let listed = 0;
    let stated = restated;
    for (let i = 0; i < w.wDirCount && w.wDirtyCount > 0; i++) {
      if (budget >= 0 && listed >= budget) break;
      if (listed > 0 && w.wCandCount >= $watchPassNames) break;
      if (budget >= 0 && stated >= $watchPassStats) break;
      if ($watchLive(w, i) && w.wDirs[i].dDirty) {
        stated += $watchRelist(w, i, budget >= 0 ? $watchPassStats - stated : -1);
        listed += 1;
        if (w.wGone) break;
      }
    }
  }
  if (w.wGone) {
    w.wCands = new $Array(0);
    w.wCandCount = 0;
    $watchRootGone(w, quiet);
    $watchReap(w);
    return false;
  }
  if (w.wCandCount > 0) {
    $watchPair(w);
    $watchEmit(w, quiet);
    w.wCreating = true;
    w.wCreateAt = 0;
    if (!$watchCreations(w, quiet)) return true;
  }
  $watchEndPass(w);
  return w.wDirtyCount > 0 || w.wStaleDirCount > 0;
}

function $watchEndPass(w) {
  w.wCreating = false;
  w.wCreateAt = 0;
  w.wCands = new $Array(0);
  w.wCandCount = 0;
  $watchReap(w);
}

// The key a name gone and a name come pair by: inode, device, birth time
// and kind (a directory or not).
function $watchPairKey(e) {
  return `${e.eIno}:${e.eDev}:${e.eBirth}:${e.eType === 4 ? 1 : 0}`;
}

// Each name come takes the first name gone, not yet taken, with its key:
// by a map of the names gone, so a pass is linear in its names, where a
// scan for each pair took seconds on a burst of thousands (the S2-02
// second review). A pass with no name gone pairs nothing.
function $watchPair(w) {
  const n = w.wCandCount;
  let gone = 0;
  let came = 0;
  for (let i = 0; i < n; i++) {
    const c = w.wCands[i];
    if (c.cKind === 1 && c.cEntry.eIno >= 0n) came += 1;
    else if (c.cKind === 2 && c.cEntry.eIno >= 0n) gone += 1;
  }
  if (gone === 0 || came === 0) return;
  const byKey = new $MapCtor();
  for (let k = 0; k < n; k++) {
    const g = w.wCands[k];
    if (g.cKind !== 2 || g.cEntry.eIno < 0n) continue;
    const key = $watchPairKey(g.cEntry);
    let slot = $apply($mapGetFn, byKey, [key]);
    if (slot === undefined) {
      slot = { __proto__: null, items: new $Array(0), count: 0, next: 0 };
      $apply($mapSetFn, byKey, [key, slot]);
    }
    $listSet(slot.items, slot.count, k);
    slot.count += 1;
  }
  for (let i = 0; i < n; i++) {
    const c = w.wCands[i];
    if (c.cKind !== 1 || c.cEntry.eIno < 0n) continue;
    const slot = $apply($mapGetFn, byKey, [$watchPairKey(c.cEntry)]);
    if (slot === undefined) continue;
    while (slot.next < slot.count && w.wCands[slot.items[slot.next]].cPair >= 0) slot.next += 1;
    if (slot.next >= slot.count) continue;
    const k = slot.items[slot.next];
    slot.next += 1;
    w.wCands[k].cPair = i;
    c.cPair = k;
  }
}

// Native's `emitChanges`: each pair, "renamed", but one over a name whose
// old file is replaced; then what was under each name replaced, a name
// gone in it first; then the pairs left; then each name gone unpaired,
// "removed", deepest first. Each name come unpaired is "created" after
// these (`$watchCreations`). A candidate done is kind 3.
function $watchEmit(w, quiet) {
  const n = w.wCandCount;
  $watchRenames(w, quiet, false);
  // What was under a name replaced and not renamed away, before the
  // name's new file takes its path: each name gone under it, deepest
  // first, then the rest of it.
  const marks = $watchMarkRemovals(w);
  for (let i = 0; i < n; i++) {
    const c = w.wCands[i];
    if (c.cKind !== 2 || c.cPair >= 0 || !c.cEntry.eReplaced) continue;
    if ($watchDying(w, c.cDir)) {
      // Its directory goes too, and the new file with it, unseen: the old
      // one's "removed" comes with the rest.
      c.cEntry.eReplaced = false;
    } else {
      if (c.cEntry.eSub >= 0) $watchRemoveGone(w, c.cEntry.eSub, quiet);
      $watchDrop(w, c.cDir, c.cEntry, quiet);
      c.cKind = 3;
    }
  }
  if (marks) $watchClearMarks(w);
  $watchRenames(w, quiet, true);
  $watchRemoveGone(w, -1, quiet);
}

// Each name come unpaired, "created", from the cursor, and the watch
// follows it: at most 1,024 unless `quiet`. Whether none is left
// (native's `emitCreations`).
function $watchCreations(w, quiet) {
  const n = w.wCandCount;
  let given = 0;
  let i = w.wCreateAt;
  for (; i < n; i++) {
    if (!quiet && given >= $watchPassCreations) {
      w.wCreateAt = i;
      return false;
    }
    const c = w.wCands[i];
    if (c.cKind !== 1 || c.cPair >= 0 || !$watchLive(w, c.cDir)) continue;
    c.cEntry.eNew = false;
    if (!quiet && !c.cEntry.eQuiet) $watchPushAt(w, "created", w.wDirs[c.cDir], c.cEntry.eText);
    c.cEntry.eQuiet = false;
    $watchFollow(w, c.cDir, c.cEntry, false);
    given += 1;
  }
  w.wCreateAt = i;
  return true;
}

// The pairs' "renamed": one whose name's old file is renamed too waits for
// that one. With `all` false, one over a name replaced waits, and so does
// one that waits on it; with `all` true, a cycle goes as the listings
// found it. A name moved into a directory the pass removed is "removed".
// A rename frees its old name, and the pair that takes it goes next
// (`$watchRenameChain`), as natively.
function $watchRenames(w, quiet, all) {
  const n = w.wCandCount;
  let blocking = true;
  for (;;) {
    let waiting = false;
    let done = false;
    for (let i = 0; i < n; i++) {
      if (!$watchReadyPair(w, i, all)) continue;
      if (blocking && $watchNameTaken(w, i)) {
        waiting = true;
        continue;
      }
      $watchRenameChain(w, i, quiet, all, blocking);
      done = true;
    }
    if (!waiting) break;
    if (done) continue;
    if (!all) break;
    blocking = false;
  }
}

function $watchReadyPair(w, at, all) {
  const c = w.wCands[at];
  if (c.cKind !== 1 || c.cPair < 0) return false;
  return all || !$watchOverReplaced(w, at);
}

// Gives the pair come `first`, then, while the pair that takes the name its
// old file left (that file's twin) may go, that one, and so on.
function $watchRenameChain(w, first, quiet, all, blocking) {
  let at = first;
  while (at >= 0) {
    const c = w.wCands[at];
    const gone = w.wCands[c.cPair];
    const next = gone.cTwin;
    if ($watchLive(w, c.cDir)) {
      $watchMoved(w, c, gone, quiet);
    } else {
      // Moved into a directory this pass removed: gone with it.
      $watchDrop(w, gone.cDir, gone.cEntry, quiet);
      gone.cKind = 3;
    }
    c.cKind = 3;
    at = -1;
    if (next >= 0 && $watchReadyPair(w, next, all) && !(blocking && $watchNameTaken(w, next))) at = next;
  }
}

// Each name gone unpaired in the directory `top` or under it (in every
// directory when `top` is -1, else only when `$watchMarkRemovals` marked
// it), deepest first: "removed", after each entry under it. One under
// `top` goes with it, so a name replaced there is removed, not replaced.
// The names go in order by a count of each depth, then in the order the
// listings found them.
function $watchRemoveGone(w, top, quiet) {
  if (top >= 0 && !$watchMarked(w, top, 2)) return;
  const n = w.wCandCount;
  let deepest = -1;
  let matched = 0;
  for (let i = 0; i < n; i++) {
    if (!$watchRemovable(w, i, top)) continue;
    const depth = w.wDirs[w.wCands[i].cDir].dDepth;
    if (depth > deepest) deepest = depth;
    matched += 1;
  }
  if (matched === 0) return;
  const starts = new $Array(deepest + 1);
  for (let level = 0; level <= deepest; level++) $listSet(starts, level, 0);
  for (let i = 0; i < n; i++) {
    if (!$watchRemovable(w, i, top)) continue;
    starts[deepest - w.wDirs[w.wCands[i].cDir].dDepth] += 1;
  }
  let running = 0;
  for (let level = 0; level <= deepest; level++) {
    const held = starts[level];
    starts[level] = running;
    running += held;
  }
  const order = new $Array(matched);
  for (let i = 0; i < n; i++) {
    if (!$watchRemovable(w, i, top)) continue;
    const level = deepest - w.wDirs[w.wCands[i].cDir].dDepth;
    $listSet(order, starts[level], i);
    starts[level] += 1;
  }
  for (let k = 0; k < matched; k++) {
    const c = w.wCands[order[k]];
    if (top >= 0) c.cEntry.eReplaced = false;
    $watchDrop(w, c.cDir, c.cEntry, quiet);
    c.cKind = 3;
  }
}

function $watchRemovable(w, i, top) {
  const c = w.wCands[i];
  return c.cKind === 2 && c.cPair < 0 && $watchUnder(w, c.cDir, top);
}

// Whether the directory record `index` is `top` or under it; every one
// is, when `top` is -1.
function $watchUnder(w, index, top) {
  if (top < 0) return true;
  for (let at = index, hops = 0; at >= 0 && hops <= w.wDirCount; hops++) {
    if (at === top) return true;
    const d = w.wDirs[at];
    if (d === null) return false;
    at = d.dParent;
  }
  return false;
}

// Whether the pair come at `at` takes a name whose old file is gone, not
// renamed away, and not removed yet: its twin.
function $watchOverReplaced(w, at) {
  const t = w.wCands[at].cTwin;
  if (t < 0) return false;
  const g = w.wCands[t];
  return g.cKind === 2 && g.cPair < 0;
}

// Native's `markRemovals`: 1 on a directory that a name gone, not renamed
// and not removed yet, names; 2 on each directory such a name is in, and
// each above it. Set only when a name replaced waits.
function $watchMarkRemovals(w) {
  const n = w.wCandCount;
  let any = false;
  for (let i = 0; i < n; i++) {
    const c = w.wCands[i];
    if (c.cKind === 2 && c.cPair < 0 && c.cEntry.eReplaced) {
      any = true;
      break;
    }
  }
  if (!any) return false;
  for (let i = 0; i < n; i++) {
    const c = w.wCands[i];
    if (c.cKind !== 2 || c.cPair >= 0) continue;
    const sub = c.cEntry.eSub;
    if (sub >= 0 && sub < w.wDirCount && w.wDirs[sub] !== null) w.wDirs[sub].dMark |= 1;
    for (let up = c.cDir, hops = 0; up >= 0 && up < w.wDirCount && hops <= w.wDirCount; hops++) {
      const d = w.wDirs[up];
      if (d === null || (d.dMark & 2) !== 0) break;
      d.dMark |= 2;
      up = d.dParent;
    }
  }
  return true;
}

function $watchMarked(w, index, mark) {
  if (index < 0 || index >= w.wDirCount) return false;
  const d = w.wDirs[index];
  return d !== null && (d.dMark & mark) !== 0;
}

function $watchClearMarks(w) {
  for (let i = 0; i < w.wDirCount; i++) {
    const d = w.wDirs[i];
    if (d !== null) d.dMark = 0;
  }
}

// Whether this pass removes the directory record `index` (native's
// `dying`).
function $watchDying(w, index) {
  for (let at = index, hops = 0; at > 0 && hops <= w.wDirCount; hops++) {
    if ($watchMarked(w, at, 1)) return true;
    const d = w.wDirs[at];
    if (d === null) return false;
    at = d.dParent;
  }
  return false;
}

// Whether the name the pair come at `at` takes had a file, renamed away
// in this pass, whose "renamed" has not gone yet: its twin is paired with
// a name come not given yet (native's `nameTaken`).
function $watchNameTaken(w, at) {
  const t = w.wCands[at].cTwin;
  if (t < 0) return false;
  const g = w.wCands[t];
  return g.cKind === 2 && g.cPair >= 0 && g.cPair !== at && w.wCands[g.cPair].cKind === 1;
}

function $watchMoved(w, came, gone, quiet) {
  const from = $watchPathOf(w, w.wDirs[gone.cDir], gone.cEntry.eText);
  const d = w.wDirs[came.cDir];
  if (!quiet) $watchPush(w, "renamed", $watchPathOf(w, d, came.cEntry.eText), from);
  came.cEntry.eNew = false;
  // A directory not followed is tried again under its new name.
  came.cEntry.eRetry = gone.cEntry.eRetry;
  const sub = gone.cEntry.eSub;
  if (sub < 0) return;
  if (!came.cEntry.eValid) {
    $watchRemoveTree(w, sub, true);
    $watchOverflow(w);
    return;
  }
  came.cEntry.eSub = sub;
  $watchMoveTree(w, sub, came.cDir, $watchJoin(d.dRel, came.cEntry.eText));
  // Listed again at its new path: a name made in it around the move.
  $watchSetDirty(w, w.wDirs[sub], true);
}

// The directory `sub` and each under it take the path `rel` in place of
// the one they had, and their node watchers start again there (Linux),
// since a watcher on macOS follows a path, not a directory.
function $watchMoveTree(w, sub, parent, rel) {
  const moving = w.wDirs[sub];
  const old = moving.dRel;
  const depth = w.wDirs[parent].dDepth + 1;
  const shift = depth - moving.dDepth;
  for (let i = 0; i < w.wDirCount; i++) {
    if (!$watchLive(w, i)) continue;
    const d = w.wDirs[i];
    let next = null;
    if (i === sub) next = rel;
    else if (d.dRel.length > old.length && $codePointAt(d.dRel, old.length) === 47 && $cut(d.dRel, 0, old.length) === old) {
      next = rel + $cut(d.dRel, old.length, d.dRel.length);
    }
    if (next === null) continue;
    if ($apply($mapGetFn, w.wByRel, [d.dRel]) === i) $apply($mapDeleteFn, w.wByRel, [d.dRel]);
    d.dRel = next;
    d.dDepth += shift;
    // Listed again at its new path (native's `moveTree`).
    $watchSetDirty(w, d, true);
    $apply($mapSetFn, w.wByRel, [next, i]);
    if (d.dWatcher !== null) {
      $watchCloseWatcher(d.dWatcher);
      d.dWatcher = null;
      const failed = $watchDirStart(w, i);
      // Moved or removed again since: its listing says where it went.
      if (failed !== null && $watchNotThere(failed)) $watchSetDirty(w, d, true);
      else if (failed !== null) {
        // Any other failure: one "overflow", and the retry timer tries
        // it again until it starts, as after a pause (`$watchResume`). Only a Linux watch has a
        // watcher per directory.
        if (!d.dFailed) $watchOverflow(w);
        d.dPaused = true;
        d.dFailed = true;
        $watchArmRetry();
      }
    }
  }
  moving.dParent = parent;
}

// The watch follows a name come into the directory `index`: a directory,
// when recursive, gets a record, dirty so that its names are listed. One
// it cannot follow is an "overflow", and its parent's listings try it
// again (`retry`, native's `follow`): with no event while it fails, and
// once followed, its names listed with no "created" and one "overflow".
function $watchFollow(w, index, entry, retry) {
  if (entry.eType !== 4 || !w.wRecursive) return;
  const d = w.wDirs[index];
  const depth = d.dDepth + 1;
  if (depth > $watchMaxDepth || !entry.eValid) {
    if (!retry) $watchOverflow(w);
    return;
  }
  const sub = $watchNewDir(w, $watchJoin(d.dRel, entry.eText), index, depth);
  const failed = $watchDirStart(w, sub);
  if (failed !== null) {
    $watchSetDirty(w, w.wDirs[sub], false);
    $apply($mapDeleteFn, w.wByRel, [w.wDirs[sub].dRel]);
    $listSet(w.wDirs, sub, null);
    $listSet(w.wFree, w.wFreeCount, sub);
    w.wFreeCount += 1;
    if ($watchNotThere(failed)) {
      if (!retry) $watchSetDirty(w, d, true);
    } else {
      if (!retry) $watchOverflow(w);
      entry.eRetry = true;
    }
    return;
  }
  w.wDirs[sub].dIno = entry.eIno;
  w.wDirs[sub].dBirth = entry.eBirth;
  entry.eSub = sub;
  if (retry) {
    w.wDirs[sub].dQuiet = true;
    $watchOverflow(w);
  }
}

// A name gone for good: "removed", after each entry under it.
function $watchDrop(w, index, entry, quiet) {
  if (entry.eSub >= 0) $watchRemoveTree(w, entry.eSub, quiet);
  if (!quiet && !entry.eReplaced && !entry.eNew) $watchPushAt(w, "removed", w.wDirs[index], entry.eText);
}

function $watchRemoveTree(w, sub, quiet) {
  if (!$watchLive(w, sub)) return;
  const d = w.wDirs[sub];
  for (let i = 0; i < d.dCount; i++) $watchDrop(w, sub, d.dEntries[i], quiet);
  d.dEntries = new $Array(0);
  d.dCount = 0;
  $watchCloseWatcher(d.dWatcher);
  d.dWatcher = null;
  $watchSetDirty(w, d, false);
  d.dState = 2;
}

// The root went: each entry under it is "removed", deepest first, then
// the root, and the watch ends.
function $watchRootGone(w, quiet) {
  w.wGone = false;
  if (w.wDirectory && $watchLive(w, 0)) $watchRemoveTree(w, 0, quiet);
  if (!quiet) $watchPush(w, "removed", w.wGiven, null);
  $watchEnd(w);
}

// The watch ends: every node watcher closes, and the events waiting stay.
function $watchEnd(w) {
  w.wEnded = true;
  $watchLeaveLinux(w);
  for (let i = 0; i < w.wDirCount; i++) {
    const d = w.wDirs[i];
    if (d === null) continue;
    $watchCloseWatcher(d.dWatcher);
    d.dWatcher = null;
  }
  $watchCloseWatcher(w.wTree);
  w.wTree = null;
  $watchCloseWatcher(w.wFile);
  w.wFile = null;
  if (w.wTimer !== null) {
    $clearTimeout(w.wTimer);
    w.wTimer = null;
  }
}

// ---------------------------------------------------------------------
// Hints.
// ---------------------------------------------------------------------

// A pass 10 ms from now, unless one is due; its timer is unref'd.
function $watchSchedule(w) {
  if (w.wTimer !== null || w.wClosed || w.wEnded) return;
  const timer = $setTimeout(() => {
    w.wTimer = null;
    if ($dead) return;
    $watchPass(w);
  }, $watchPassMs);
  try {
    $apply($timerUnref, timer, []);
  } catch (e) {
    // A timer that stays ref'd only holds the loop 10 ms longer.
  }
  w.wTimer = timer;
}

// Linux: the kernel's queue of inotify events, one for every node watcher
// in the process (libuv's one inotify descriptor), holds at most
// /proc/sys/fs/inotify/max_queued_events, 16,384 by default. Past it the
// kernel drops events and queues one IN_Q_OVERFLOW, whose watch descriptor
// is -1, and libuv, which has no watcher for it, drops that too: node never
// says, and a name made meanwhile never came as "created" (tests/fs_watch.rs,
// `a_file_made_while_the_storm_overflows_still_comes`).
// libuv reads the queue until the kernel has nothing more, in one turn of
// the loop, so a turn whose hints reach the bound read a queue that may
// have overflowed, and `$watchPause` then drops what the closed watchers
// would have had: each open watch lists every directory again, with one
// "overflow", as native does on IN_Q_OVERFLOW (`hint` in
// runtime/watch.lsc). The bound is the host's max_queued_events where it
// is lower than 16,384, else 16,384 (`$watchQueueBound`), read once: a
// host that raised it can get an "overflow" the kernel did not give, which
// only lists again, and one that changes it while the program runs is
// counted at the value it read.
//
// That read also has no end while a writer keeps the queue fed: under a
// storm of writes on a busy host, one turn took 60,697 hints and 967 ms,
// and 10 ms sleeps woke 1,047 and 1,703 ms late (tests/fs_watch.rs,
// `a_storm_of_writes_does_not_hold_the_loop`, with its CPUs shared). So at
// the bound the watches' node watchers also close (`$watchPause`): the
// kernel queues no more for them, libuv skips, in C, what it still holds,
// and the turn ends. The next turn starts them again (`$watchResume`), and
// the listing the "overflow" asked for gives what changed meanwhile: names
// come and gone by the listing, and "modified" by each name's size and
// times.
// The bound is the host's max_queued_events where it is below 16,384, its
// default, else 16,384, read once at the first hint counted
// (`$watchQueueBound`): a lower one is where the kernel drops events
// first, and a higher one would let a turn hold the loop longer (below).
let $watchKernelQueue = 0;
const $watchDefaultQueue = 16384;
// Where `$watchQueueBound` reads the host's bound. A `let`, so that
// tests/fs_watch.rs's `queue_hook`, in a built script's own copy, can point
// it at a file of its own, as tests/node_fs.rs's `writable_hook` points
// `$fsTreeProcFd`.
let $watchQueueFile = "/proc/sys/fs/inotify/max_queued_events";

function $watchQueueBound() {
  if ($watchKernelQueue > 0) return $watchKernelQueue;
  let bound = $watchDefaultQueue;
  try {
    const read = $cgFileNumber($cgPut(0, $watchQueueFile));
    if (read >= 1n && read < $BigInt($watchDefaultQueue)) bound = $Number(read);
  } catch (e) {
    // The default stands.
  }
  $watchKernelQueue = bound;
  return bound;
}
// The open Linux watches, each one's state by itself.
const $watchOpenLinux = new $MapCtor();
let $watchTurnHints = 0;
let $watchTurnArmed = false;

function $watchJoinLinux(w) {
  if (!$watchTree) $apply($mapSetFn, $watchOpenLinux, [w, w]);
}

function $watchLeaveLinux(w) {
  $apply($mapDeleteFn, $watchOpenLinux, [w]);
}

function $watchTurnEnd() {
  $watchTurnArmed = false;
  $watchTurnHints = 0;
  // A watcher whose start failed is left to the retry timer; every other
  // paused watcher starts again here, once for each pause.
  if ($watchPausedFresh) $watchResume(false);
}

// Whether a watcher whose start failed waits for the retry timer, and
// whether `$watchPause` closed watchers since the last `$watchResume`.
let $watchPausedAny = false;
let $watchPausedFresh = false;

// Closes the node watchers of every open Linux watch, each marked to start
// again.
function $watchPause() {
  $watchPausedAny = true;
  $watchPausedFresh = true;
  $apply($mapForEachFn, $watchOpenLinux, [
    (w) => {
      if (w.wClosed || w.wEnded) return;
      if (w.wFile !== null) {
        $watchCloseWatcher(w.wFile);
        w.wFile = null;
        w.wPaused = true;
      }
      for (let i = 0; i < w.wDirCount; i++) {
        const d = w.wDirs[i];
        if (d === null || d.dWatcher === null) continue;
        $watchCloseWatcher(d.dWatcher);
        d.dWatcher = null;
        d.dPaused = true;
      }
    },
  ]);
}

// Starts again each node watcher `$watchPause` closed. A directory gone
// since is listed again, and its parent's listing says where it went; a
// file gone since ends its watch with "removed" (`$watchFileHint`). Any
// other failure gives one "overflow", on its first failed start alone, and
// the watcher stays paused and is tried again `$watchRetryMs` later, by
// one timer for every watch (`$watchRetryTimer`), until it starts. Each
// directory that starts is listed again, for what changed while it had no
// watcher, as a directory followed again is (`$watchFollow`); the file is
// stated again on each try.
// `retrying`: the retry timer's call, which also tries the watchers whose
// start failed; the turn's end leaves those to it.
function $watchResume(retrying) {
  $watchPausedAny = false;
  $watchPausedFresh = false;
  let again = false;
  $apply($mapForEachFn, $watchOpenLinux, [
    (w) => {
      if (w.wClosed || w.wEnded) return;
      if (w.wPaused) {
        if (w.wFailed && !retrying) {
          again = true;
          return;
        }
        const watcher = $watchFileWatcher(w);
        if (typeof watcher !== "string") {
          w.wPaused = false;
          w.wFailed = false;
          w.wFile = watcher;
        } else if (!$watchNotThere(watcher)) {
          if (!w.wFailed) $watchOverflow(w);
          w.wFailed = true;
          again = true;
        } else {
          w.wPaused = false;
        }
        $watchFileHint(w, true);
        return;
      }
      for (let i = 0; i < w.wDirCount; i++) {
        const d = w.wDirs[i];
        if (d === null || !d.dPaused) continue;
        if (!$watchLive(w, i)) {
          d.dPaused = false;
          continue;
        }
        if (d.dFailed && !retrying) {
          again = true;
          continue;
        }
        const failed = $watchDirStart(w, i);
        if (failed === null || $watchNotThere(failed)) {
          // Listed again after its start, not only at the "overflow": that
          // listing can run before the turn ends, while the program holds
          // the loop, and a name made between it and the start would get
          // no hint (tests/fs_watch.rs, x at 0o300: "late" made 400 ms
          // after the listing, 550 ms before the start, never came).
          d.dPaused = false;
          $watchSetDirty(w, d, true);
          d.dFailed = false;
        } else {
          if (!d.dFailed) $watchOverflow(w);
          d.dFailed = true;
          again = true;
        }
      }
      $watchSchedule(w);
      $watchDeliver(w);
    },
  ]);
  if (again) $watchArmRetry();
}

// A watcher waits for the retry timer (`$watchResume(true)`): the one
// timer is armed if it is not already.
function $watchArmRetry() {
  $watchPausedAny = true;
  if ($watchRetryTimer !== null) return;
  $watchRetryTimer = $setTimeout(() => {
    $watchRetryTimer = null;
    if ($dead || !$watchPausedAny) return;
    $watchResume(true);
  }, $watchRetryMs);
  try {
    $apply($timerUnref, $watchRetryTimer, []);
  } catch (e) {
    // A ref'd timer holds the loop $watchRetryMs longer at most.
  }
}

// How long a watcher that could not start again waits to be tried again,
// and the one timer that tries every such watcher (`$watchResume`).
const $watchRetryMs = 100;
let $watchRetryTimer = null;

// Counts a hint in this turn of the loop; at the bound, every open watch
// lists again, once a turn.
// Only where a turn's end can be seen and a watcher closed: with no
// `setImmediate` callback (a host whose prelude broke node's turns,
// `$nodeTurnsBroken`) the count would never reset, and with no close a
// pause would only add watchers. There, as before, nothing is counted.
function $watchCanCount() {
  return !$watchTree && $setImmediate !== undefined && $watcherCloseFn !== null && !$nodeTurnsBroken();
}

function $watchCountHint() {
  if (!$watchTurnArmed) {
    if (!$watchCanCount()) return;
    try {
      $setImmediate($watchTurnEnd);
    } catch (e) {
      return;
    }
    $watchTurnArmed = true;
  }
  $watchTurnHints += 1;
  if ($watchTurnHints !== $watchQueueBound()) return;
  $watchPause();
  $apply($mapForEachFn, $watchOpenLinux, [
    (w) => {
      if (w.wClosed || w.wEnded) return;
      $watchOverflow(w);
      if (w.wDirectory) {
        $watchMarkAll(w);
        $watchSchedule(w);
      }
      $watchDeliver(w);
    },
  ]);
}

// A node watcher's hint for the directory `d`: `name` is the entry's
// bytes, or null.
function $watchHint(w, d, type, name) {
  $watchCountHint();
  if (w.wClosed || w.wEnded || d.dState !== 1) return;
  if (type === "change" && name !== null && typeof name === "object") $watchRestat(w, d, name);
  else $watchSetDirty(w, d, true);
  $watchSchedule(w);
}

// macOS: the root's recursive watcher's hint, whose name is a path under
// the root (the root's own name for the root itself). The directory that
// holds the named entry takes the hint for it; when the watch does not
// follow that directory, the nearest one above it that it follows is
// dirty.
function $watchTreeHint(w, type, name) {
  if (w.wClosed || w.wEnded) return;
  if (name === null || typeof name !== "object") {
    if ($watchLive(w, 0)) $watchSetDirty(w, w.wDirs[0], true);
    $watchSchedule(w);
    return;
  }
  const len = $byteLength(name);
  let slash = len - 1;
  while (slash >= 0 && name[slash] !== 47) slash -= 1;
  const leaf = new $Uint8ArrayCtor(len - slash - 1);
  for (let i = slash + 1; i < len; i++) leaf[i - slash - 1] = name[i];
  let rel = slash > 0 ? $utf8Lossy(name, slash) : "";
  let exact = true;
  for (;;) {
    const index = $apply($mapGetFn, w.wByRel, [rel]);
    if (typeof index === "number" && $watchLive(w, index)) {
      const d = w.wDirs[index];
      if (exact) {
        $watchHint(w, d, type, leaf);
      } else {
        $watchSetDirty(w, d, true);
        $watchSchedule(w);
      }
      return;
    }
    if (rel === "") return;
    exact = false;
    let at = rel.length;
    while (at > 0 && $codePointAt(rel, at - 1) !== 47) at -= 1;
    rel = at > 0 ? $cut(rel, 0, at - 1) : "";
  }
}

// The watched file's node watcher, or the error code.
function $watchFileWatcher(w) {
  return $watchStartWatcher(w, w.wRoot, $watchDirOptions, () => {
    $watchCountHint();
    $watchFileHint(w, false);
  });
}

// A watched file's hint: still there, with the same inode, is "modified";
// gone or replaced, "removed", and the watch ends. With `changed` true, as
// for a catch-up (`$watchCatchUp`), only a new size or time is "modified".
function $watchFileHint(w, changed) {
  if (w.wClosed || w.wEnded) return;
  let st = null;
  try {
    st = $watchStatOf($fsLstatSyncImport($fsName(w.wRoot), $fsBigStats));
  } catch (e) {
    st = null;
  }
  if (st === null || st.ino !== w.wIno || st.dev !== w.wDev) {
    $watchPush(w, "removed", w.wGiven, null);
    $watchEnd(w);
  } else {
    const moved = st.size !== w.wSize || st.mtimeNs !== w.wMtime || st.ctimeNs !== w.wCtime;
    w.wSize = st.size;
    w.wMtime = st.mtimeNs;
    w.wCtime = st.ctimeNs;
    if (moved || !changed) $watchPush(w, "modified", w.wGiven, null);
  }
  $watchDeliver(w);
}

// macOS: node's watcher starts on a later turn of the loop (a kqueue for a
// file, FSEvents on a thread of libuv's for a directory), so a change made
// just after `fs.watch` may give no hint. Two passes, 100 ms and 1 s after
// the start, list every directory again or state the file again, and give
// what changed; their timers do not hold the process.
function $watchCatchUp(w) {
  if (!$watchTree) return;
  for (let i = 0; i < 2; i++) {
    const timer = $setTimeout(
      () => {
        if ($dead || w.wClosed || w.wEnded) return;
        if (!w.wDirectory) {
          $watchFileHint(w, true);
          return;
        }
        $watchMarkAll(w);
        $watchSchedule(w);
      },
      i === 0 ? 100 : 1000,
    );
    try {
      $apply($timerUnref, timer, []);
    } catch (e) {
      // A ref'd timer holds the loop a second at most.
    }
  }
}

// A pass, then the events to the tasks that wait. As natively, a pass runs
// only while a task waits and no event does: with none waiting, the hints
// wait as dirty directories, and with events waiting, the next pass waits
// for them to be taken, so "created" left from a pass (at most 1,024 a
// pass) come as fast as the program takes them, with no "overflow".
function $watchPass(w) {
  if (w.wClosed) return;
  if (!w.wEnded && w.wWaitHead !== null && w.wHead >= w.wEnd && $watchDue(w)) {
    $watchSettle(w, $watchBudget, false);
  }
  $watchDeliver(w);
  if (!w.wEnded && w.wWaitHead !== null && $watchDue(w)) $watchSchedule(w);
}

// ---------------------------------------------------------------------
// Waiting.
// ---------------------------------------------------------------------

// Hands each task that waits the next event, or null once the watch ended
// or closed, and wakes it. The event stays with the wait until the task's
// frame resumes (`$watchNextTask`).
function $watchDeliver(w) {
  const woken = new $Array(0);
  let n = 0;
  while (w.wWaitHead !== null) {
    let event = null;
    if (w.wHead < w.wEnd) event = $watchTake(w);
    else if (!w.wEnded && !w.wClosed) break;
    const value = event === null ? null : $watchValue(event);
    const wait = w.wWaitHead;
    wait.raw = event;
    w.wWaitHead = wait.next;
    if (w.wWaitHead === null) w.wWaitTail = null;
    wait.next = null;
    $timeoutStop(wait.timer);
    wait.timer = null;
    const t = wait.task;
    $hostEnd(t, true);
    t.onCancel = null;
    t.cancelOn = null;
    t.input = value;
    $listSet(woken, n, t);
    n += 1;
  }
  $watchKeep(w);
  $netWakeAll(woken, n);
}

// While a task waits, a ref'd timer holds node's event loop: the watchers
// and the pass timer do not.
function $watchKeep(w) {
  if (w.wWaitHead !== null && w.wKeep === null) {
    w.wKeep = $setTimeout(() => {
      w.wKeep = null;
      $watchKeep(w);
    }, $watchKeepMs);
  } else if (w.wWaitHead === null && w.wKeep !== null) {
    $clearTimeout(w.wKeep);
    w.wKeep = null;
  }
}

// `e <= w.next()` for the wait `wait`: the next event, null once the watch
// ended or closed. With none waiting, a pass due runs first, so a change
// made before the call is seen.
function $watchNext(w, wait) {
  const t = wait.task;
  if (!w.wClosed && !w.wEnded && w.wWaitHead === null && w.wHead >= w.wEnd && $watchDue(w)) {
    if (w.wTimer !== null) {
      $clearTimeout(w.wTimer);
      w.wTimer = null;
    }
    $watchSettle(w, $watchBudget, false);
  }
  if (w.wWaitHead === null && w.wHead < w.wEnd) {
    wait.raw = $watchTake(w);
    t.input = $watchValue(wait.raw);
    return $YIELD;
  }
  if (w.wWaitHead === null && (w.wClosed || w.wEnded)) {
    t.input = null;
    return $YIELD;
  }
  if (w.wWaitTail === null) w.wWaitHead = wait;
  else w.wWaitTail.next = wait;
  w.wWaitTail = wait;
  $hostStart(t, true);
  $watchKeep(w);
  if ($watchDue(w)) $watchSchedule(w);
  // S1-13: a stop ends the wait as its deadline would.
  t.onCancel = $watchCancel;
  t.cancelOn = w;
  return $PARK;
}

// The frame of `e <= w.next()`, and of `task w.next()`. The S2-02 third
// review: a cancel that came after the event was handed over and before
// the task resumed dropped it, with no "overflow", since the stop throws
// into the frame in place of the event. So the event stays with the wait
// until the frame resumes, and a stop gives it back (`$watchGiveBack`).
// Once the frame returns it, the caller's frame resumes with it in the same
// step: no stop comes between, and the task stops at its next wait, as
// natively (src/codegen/cancel.rs, `unwind_check_unless`).
function* $watchNextTask(h) {
  const w = $watchOf(h);
  const wait = new $WatchWait($current);
  try {
    const value = yield $watchNext(w, wait);
    wait.raw = null;
    return value;
  } finally {
    if (wait.raw !== null) $watchGiveBack(w, wait);
  }
}

// `e <= w.next(timeout_ms: ms)` (S1-12): `next()`, and a task still
// waiting at the deadline gets `IoError("timed out")`. A change that comes
// later waits in the watch for the next call.
function* $watchNextTimeoutTask(h, ms) {
  const w = $watchOf(h);
  const wait = new $WatchWait($current);
  try {
    const r = $watchNext(w, wait);
    if (r === $PARK) wait.timer = $timeoutArm($readDeadline(ms), () => $watchTimedOut(w, wait));
    const value = yield r;
    wait.raw = null;
    return value;
  } finally {
    if (wait.raw !== null) $watchGiveBack(w, wait);
  }
}

function $watchCancel(t, w) {
  for (let wait = w.wWaitHead; wait !== null; wait = wait.next) {
    if (wait.task !== t) continue;
    $timeoutStop(wait.timer);
    $watchTimedOut(w, wait);
    return;
  }
}

function $watchTimedOut(w, wait) {
  wait.timer = null;
  let prev = null;
  let at = w.wWaitHead;
  while (at !== null && at !== wait) {
    prev = at;
    at = at.next;
  }
  if (at === null) return;
  if (prev === null) w.wWaitHead = wait.next;
  else prev.next = wait.next;
  if (w.wWaitTail === wait) w.wWaitTail = prev;
  wait.next = null;
  const t = wait.task;
  $hostEnd(t, true);
  t.onCancel = null;
  t.cancelOn = null;
  t.input = $ioTimedOut();
  $watchKeep(w);
  $hostWake(t);
}

// `now w.close()`: the watch ends, its events are dropped, and each task
// that waits, now or later, gets null.
function $watchClose(h) {
  const w = $watchOf(h);
  if (w.wClosed) return;
  $watchRelease(w);
  $watchDeliver(w);
}

function $watchRelease(w) {
  w.wClosed = true;
  if (w.wCounted) {
    w.wCounted = false;
    $watchOpen -= 1;
    if ($watchOpen === 0) $loopPending -= 1;
  }
  $watchEnd(w);
  w.wEvents = new $Array(0);
  w.wHead = 0;
  w.wEnd = 0;
  w.wKeys = new $MapCtor();
  w.wOverflow = false;
  w.wDirs = new $Array(0);
  w.wDirCount = 0;
  w.wDirtyCount = 0;
  w.wFree = new $Array(0);
  w.wFreeCount = 0;
  w.wCands = new $Array(0);
  w.wCandCount = 0;
  w.wCreating = false;
  w.wByRel = new $MapCtor();
  w.wStaleDirs = new $Array(0);
  w.wStaleDirCount = 0;
  w.wHeld = null;
}

// A watch whose last copy went without `close()` (dropped, or held by a
// task that was stopped) is closed once node collects its handle, as
// natively its drop closes it: its node watchers no longer fire, and its
// listings go (the S2-02 second review: 10,000 dropped watches held 1.3 GB
// to 6.8 GB). Nothing a watch's watchers or timers hold refers to its
// handle, only to its state; a task that waits holds the handle.
//
// Node runs a `FinalizationRegistry`'s callbacks only from its event loop,
// and a program whose tasks never wait on the loop runs every slice at
// once (`$runSlice`): 10,000 watches started by tasks that were then
// cancelled, with no wait between, held 700 MB and grew. So while a watch
// is open, it counts once in `$loopPending`, as a pending stream read
// does: each slice then returns to the loop, and a sleep waits on a node
// timer rather than `Atomics.wait`. `$watchOpen` is how many are open.
let $watchOpen = 0;

const $FinalizationRegistryCtor = globalThis.FinalizationRegistry;
const $finalizationRegisterFn =
  typeof $FinalizationRegistryCtor === "function" ? $FinalizationRegistryCtor.prototype.register : null;
const $watchReleaser =
  $finalizationRegisterFn === null
    ? null
    : new $FinalizationRegistryCtor((w) => {
        if (!w.wClosed) $watchRelease(w);
      });

// macOS: an FSEvents watcher holds 115 KB to 200 KB of memory outside V8's
// heap, which V8 does not see, so a program that dropped watches never
// filled its heap, node never collected their handles, and the registry
// never closed them (the S2-02 third review: 5,000 dropped watches held
// 1 GB, and a source restarted by cancel 10,000 times 891 MB and
// climbing). So each watch on a directory holds this much in an
// `ArrayBuffer` too, which V8 counts as external memory: past 64 MB of it,
// V8 collects, and the registry closes what it found dropped. The buffer
// is never written, but a block the allocator reuses is zeroed, so a
// bigger one costs memory of its own: with 4 MB and 16 MB a source
// restarted 12,000 times held more than with 1 MB (Nov 5 2026).
const $watchHeldBytes = 1048576;

// The handle of the watch `w`, which `$watchReleaser` closes when it is
// collected.
function $watchHandle(w) {
  const h = $handle($WatchStamp, w);
  w.wCounted = true;
  $watchOpen += 1;
  if ($watchOpen === 1) $loopPending += 1;
  if ($watchReleaser !== null) $apply($finalizationRegisterFn, $watchReleaser, [h, w]);
  return h;
}

// ---------------------------------------------------------------------
// The start.
// ---------------------------------------------------------------------

// `fs.watch(path, recursive: r)`: the path is checked as `fs.readText`
// checks it (`$fsReadTextOp`), with its messages: "file I/O failed", of
// the error's kind, or a narrowing's "permission denied".
function* $fsWatchOp(op, c, path, recursive) {
  const prefixes = $fsChain(c, true, false);
  const capped = prefixes.length > 0;
  if (!$fsPathOk(path)) return capped ? $ioSandbox() : $fsTextFailed(op, path);
  $fsRealpathNow(op, path);
  if (op.fsErr !== null || typeof op.fsVal !== "string") {
    const inside = !capped || (yield $fsFailsInside(op, prefixes, path));
    return inside ? $fsTextFailed(op, path) : $ioSandbox();
  }
  const canonical = op.fsVal;
  const outer = yield $fsAllowed(op, prefixes, canonical, null);
  if (outer === null) return $ioSandbox();
  return $watchStart(path, canonical, outer, recursive === true);
}

function $watchFailed(code) {
  return $ioErrorText($msgFileFailed, $fsTextKind(code));
}

function $watchStart(given, root, outer, recursive) {
  let st;
  try {
    st = $watchStatOf($fsLstatSyncImport($fsName(root), $fsBigStats));
  } catch (e) {
    return $watchFailed($fsCode(e));
  }
  const w = new $WatchState(given, root, outer, recursive);
  if ((st.mode & 0o170000n) !== 0o040000n) {
    w.wIno = st.ino;
    w.wDev = st.dev;
    w.wSize = st.size;
    w.wMtime = st.mtimeNs;
    w.wCtime = st.ctimeNs;
    const watcher = $watchFileWatcher(w);
    if (typeof watcher === "string") return $watchFailed(watcher);
    w.wFile = watcher;
    $watchJoinLinux(w);
    $watchCatchUp(w);
    return $watchHandle(w);
  }
  w.wDirectory = true;
  $watchNewDir(w, "", -1, 0);
  // Another directory at the root's path ends the watch, as natively.
  w.wDirs[0].dIno = st.ino;
  w.wDirs[0].dBirth = st.birthtimeNs;
  if ($watchTree) {
    const watcher = $watchStartWatcher(w, root, recursive ? $watchTreeOptions : $watchDirOptions, (type, name) =>
      $watchTreeHint(w, type, name),
    );
    if (typeof watcher === "string") return $watchFailed(watcher);
    w.wTree = watcher;
    w.wHeld = new $ArrayBufferCtor($watchHeldBytes);
  } else {
    const failed = $watchDirStart(w, 0);
    if (failed !== null) return $watchFailed(failed);
  }
  // The listing every new watch starts with: no event.
  for (let rounds = 0; rounds < 1000000 && $watchSettle(w, -1, true); rounds++);
  if (w.wEnded) {
    $watchEnd(w);
    return $watchFailed("ENOENT");
  }
  $watchJoinLinux(w);
  $watchCatchUp(w);
  return $watchHandle(w);
}

function $fsOpWatch(c, path, recursive) {
  return $fsRunPath((op) => $fsWatchOp(op, c, path, recursive), path, $fsEmptyPath);
}
