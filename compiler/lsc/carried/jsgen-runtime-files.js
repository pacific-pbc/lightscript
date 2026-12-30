// ---------------------------------------------------------------------
// The files runtime: the membrane's part that runs a mounted file input,
// `ui.fileInput(on_files:, files_edit:)`, which tells the app its files'
// names, sizes, types and times, never their bytes.
// A page build carries this file after jsgen-runtime-dom.js only when the
// page's code references `ui.onFiles`, which `ui.fileInput` calls (js.lsc's
// `jsLazyPageRuntimes()`, part `"files"`; node_build.lsc), so a page that draws no file input
// ships none of it. It is the membrane's code, under the membrane's sink
// rules (tests/dom_membrane.rs), and reaches the membrane only through
// `$fRun`, which jsgen-runtime-dom.js declares null and the last statement
// here sets: with it null, the membrane refuses an input of type file, its
// `accept`, `capture` and `multiple`, and the `lsc-files` and
// `lsc-files-edit` listeners.
//
// It also builds an upload's body (`ui.upload`; jsgen-runtime-dom.js's
// `$pageSend`, a "files" body): the upload's text fields, then the files the
// input holds as it is sent, under its `name`, as `multipart/form-data`.
//
// A file input that listens for `lsc-files` sends one record of the whole
// list it holds each time the list changes: a pick (the input's own
// `change`), a drop or a paste of files onto the input itself (its own
// `dragover`, `drop` and `paste`, and no other element's), an edit
// (`lsc-files-edit`), and once at the end of the patch list that made it
// (`mount`), with the files chosen in the server's first paint moved in
// where its id is the painted input's. Each record raises the page-wide
// list generation. Its type is "lsc-files", its key how the list changed
// (`pick`, `drop`, `paste`, `edit`, `mount`), and its value
// "<generation> <refused>", then three lines a file: "<size> <last modified
// ms>", "=" and its type, and "=" and its name, or "!" for a name that is
// not well-formed Unicode. A backslash in a type or a name is written "\\"
// and a line break "\n". lib/ui's `filesRecord` reads it.
//
// The privacy rules (the decision's "Privacy model"): no bytes, `File`,
// `Blob` or object URL leave this file, only each file's four fields, and
// only in the record of the input that holds it; the input's `value` (its
// fakepath) is never read (jsgen-runtime-dom.js's `$mSetAttr` gives a file
// input no control record, so the membrane reads no value of it); and no
// console line holds a name or an exception's text, which could quote one:
// a failure writes a fixed line with the input's id and counts.
const $fFiles = $mGetter($mInputP, "files");
const $fSetFiles = $mSetter($mInputP, "files");
const $fFileP = $mProto("File");
const $fName = $mGetter($fFileP, "name");
const $fModified = $mGetter($fFileP, "lastModified");
const $fSize = $mGetter($mProto("Blob"), "size");
const $fType = $mGetter($mProto("Blob"), "type");
const $fItem = $mMethod($mProto("FileList"), "item");
const $fDrag = $mGetter($mProto("DragEvent"), "dataTransfer");
const $fTypes = $mGetter($mProto("DataTransfer"), "types");
const $fItems = $mGetter($mProto("DataTransfer"), "items");
const $fAdd = $mMethod($mProto("DataTransferItemList"), "add");
const $fTransfer = typeof $mGlobal.DataTransfer === "function" ? $mGlobal.DataTransfer : null;
const $fForm = $mGlobal.FormData;
const $fFormAdd = $mMethod($mProto("FormData"), "append");
// Whether this browser can build a list and set it on an input, which a
// drop, a paste and a removal need (a pick and a clear do not).
const $fWrite =
  $fSetFiles !== undefined && $fTransfer !== null && $fItems !== undefined && $fAdd !== null && $mDataFiles !== undefined;
// The list generation, page-wide: 1 to 1,000,000, then 1 again (lib/ui's
// `FilesRecord.list`), so a stale edit matches again only after a million records.
let $fGen = 0;
// The file inputs patch lists made, whose first record waits for the end
// of the list (`$fSettle`), and the edits they asked for, each `[info, spec]`.
let $fMade = $mList();
let $fAsked = $mList();
// The server's first paint's file inputs, by element id, kept by `$fMount`
// from the paint it replaces until the first list settles, so that a new
// input with the same id takes what the user chose there.
let $fPaint = $mMap();

// The input, as a console line names it: its id in the view, or its node.
function $fWho(info) {
  const id = $apply($domGetAttribute, info.node, ["id"]);
  return typeof id === "string" && $mStarts(id, $mPrefix) ? "#" + $mCut(id, $mPrefix.length) : "node " + $String(info.id);
}
function $fLine(info, what) {
  $domConsoleLine("lsc: a file input (" + $fWho(info) + ") " + what);
}
// `s`, a name or a type, as a record writes it: a backslash doubled, a line
// break as "\n"; null where `s` holds a lone surrogate, which is not
// well-formed Unicode and is never repaired into other text.
function $fText(s) {
  if (typeof s !== "string") return null;
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = $mCodeAt(s, i);
    if (c >= 0xdc00 && c <= 0xdfff) return null;
    if (c >= 0xd800 && c <= 0xdbff) {
      const d = i + 1 < s.length ? $mCodeAt(s, i + 1) : 0;
      if (d < 0xdc00 || d > 0xdfff) return null;
      out += $mCut(s, i, i + 2);
      i++;
    } else out += c === 92 ? "\\\\" : c === 10 ? "\\n" : $mCut(s, i, i + 1);
  }
  return out;
}
// The list `node` holds, and its length.
function $fList(node) {
  const files = $apply($fFiles, node, []);
  return files === null || files === undefined ? null : files;
}
function $fCount(files) {
  return files === null ? 0 : $apply($mFilesLength, files, []);
}
// Queues the record of the list `info`'s input holds now, which raises the
// generation; `refused` is how many files a drop or a paste offered that it
// did not take.
function $fSend(info, via, refused) {
  const files = $fList(info.node);
  const n = $fCount(files);
  $fGen = $fGen >= 1000000 ? 1 : $fGen + 1;
  info.fgen = $fGen;
  let v = $String($fGen) + " " + $String(refused);
  for (let i = 0; i < n; i++) {
    const f = $apply($fItem, files, [i]);
    const ms = $apply($fModified, f, []);
    const type = $fText($apply($fType, f, []));
    const name = $fText($apply($fName, f, []));
    v +=
      "\n" + $String($apply($fSize, f, [])) + " " +
      $String(typeof ms === "number" && ms % 1 === 0 && ms >= -8.64e15 && ms <= 8.64e15 ? ms : 0) +
      "\n=" + (type === null ? "" : type) + "\n" + (name === null ? "!" : "=" + name);
  }
  $mEnqueue("lsc-files", info, v, false, via, null, 0, "");
}
function $fSpace(c) {
  return c === 32 || c === 9 || c === 10 || c === 12 || c === 13;
}
function $fWord(w) {
  return w.length >= 1 && w.length <= 64 && $mAll(w, (c) => $mIsLowerC(c) || $mIsDigit(c) || c === 43 || c === 45 || c === 46);
}
// The types an `accept` lists, each trimmed, or null where it is not lib/ui's
// `acceptOk` list: at most 256 long, 1 to 16 between commas, each an
// extension (".pdf": 1 to 16 letters and digits) or a MIME type (two
// lowercase words of letters, digits, + - and ., the second may be *).
function $fParts(accept) {
  if (accept.length > 256) return null;
  const out = [];
  let from = 0;
  for (let i = 0; i <= accept.length; i++) {
    if (i < accept.length && $mCodeAt(accept, i) !== 44) continue;
    let a = from;
    let b = i;
    from = i + 1;
    while (a < b && $fSpace($mCodeAt(accept, a))) a++;
    while (b > a && $fSpace($mCodeAt(accept, b - 1))) b--;
    const t = $mCut(accept, a, b);
    const slash = $apply($mIndexOf, t, ["/"]);
    const sub = $mCut(t, slash + 1);
    const ok = $mStarts(t, ".")
      ? t.length >= 2 && t.length <= 17 && $mAll($mCut(t, 1), (c) => $mIsLetter(c) || $mIsDigit(c))
      : slash > 0 && $fWord($mCut(t, 0, slash)) && (sub === "*" || $fWord(sub));
    if (!ok || out.length === 16) return null;
    out[out.length] = $mLower(t);
  }
  return out;
}
// Whether file `f` fits `parts`, an `accept`'s types (null: anything): its
// name ends with an extension, its type is in a family ("image/*"), or its
// type is one, case aside, as the picker offers them.
function $fFits(f, parts) {
  if (parts === null) return true;
  const name = $mLower($apply($fName, f, []));
  const type = $mLower($apply($fType, f, []));
  for (let i = 0; i < parts.length; i++) {
    const t = parts[i];
    if ($mStarts(t, ".")) {
      if (name.length >= t.length && $mCut(name, name.length - t.length) === t) return true;
    } else if ($mCut(t, t.length - 1) === "*") {
      if ($mStarts(type, $mCut(t, 0, t.length - 1))) return true;
    } else if (type === t) return true;
  }
  return false;
}
// Sets `files`, a list of `File`s, as the input's own list, through a
// `DataTransfer`, as the browser's own drop does.
function $fPut(info, files) {
  const dt = new $fTransfer();
  const items = $apply($fItems, dt, []);
  for (let i = 0; i < files.length; i++) $apply($fAdd, items, [files[i]]);
  $apply($fSetFiles, info.node, [$apply($mDataFiles, dt, [])]);
}
// Whether a drag carries files: its types name "Files" (its list is
// empty until the drop).
function $fHasFiles(dt) {
  const t = $fTypes === undefined ? null : $apply($fTypes, dt, []);
  if (t === null || t === undefined) return false;
  for (let i = 0; i < t.length; i++) if (t[i] === "Files") return true;
  return false;
}
// A drop or a paste of files onto the input: the files that fit its
// `accept`, all of them with `multiple` or else the first, become its list;
// the rest are refused. One that offers none of them keeps the list it had.
function $fTake(e, info, data, via) {
  const files = $mDataFiles === undefined ? null : $apply($mDataFiles, data, []);
  const n = $fCount(files);
  if (n === 0) return;
  $apply($mPrevent, e, []);
  if (!$fWrite) {
    $fLine(info, "took none of " + $String(n) + " files: this browser cannot set an input's files");
    return;
  }
  const node = info.node;
  const accept = $apply($domGetAttribute, node, ["accept"]);
  const parts = typeof accept === "string" ? $fParts(accept) : null;
  const many = $apply($mHasAttr, node, ["multiple"]);
  const keep = [];
  for (let i = 0; i < n && (many || keep.length === 0); i++) {
    const f = $apply($fItem, files, [i]);
    if ($fFits(f, parts)) keep[keep.length] = f;
  }
  if (keep.length > 0) $fPut(info, keep);
  $fSend(info, via, n - keep.length);
}
// The input's own change, dragover, drop and paste. A drag or a paste
// without files, onto a disabled input, or a paste while the input does not
// have focus, is the browser's.
function $fOn(e, info) {
  let type = "";
  try {
    type = $apply($mType, e, []);
    if (info.dead) return;
    if (type === "change") {
      $fSend(info, "pick", 0);
      return;
    }
    const node = info.node;
    const paste = type === "paste";
    const data = paste ? ($mClipData === undefined ? null : $apply($mClipData, e, [])) : $fDrag === undefined ? null : $apply($fDrag, e, []);
    if (data === null || $apply($mHasAttr, node, ["disabled"]) || (paste && $mActiveEl() !== node)) return;
    if (paste || type === "drop") $fTake(e, info, data, type);
    else if ($fHasFiles(data)) $apply($mPrevent, e, []);
  } catch (err) {
    $fLine(info, "dropped a " + type + " event");
  }
}
// A `ui.filesEdit`: on the input's current list (its `list` is the
// generation of the input's last record), a clear empties it as the
// browser's own `value = ""` does, and a removal keeps the files at no
// index it names; on a stale one, nothing. Either way the input sends the
// list it holds then.
function $fEdit(info, s) {
  if (s.list === info.fgen) {
    if (s.clear) $apply($mInSetValue, info.node, [""]);
    else if (!$fWrite) $fLine(info, "removed none of its files: this browser cannot set an input's files");
    else {
      const files = $fList(info.node);
      const n = $fCount(files);
      const keep = [];
      for (let i = 0; i < n; i++) {
        let gone = false;
        for (let k = 0; k < s.at.length; k++) if (s.at[k] === i) gone = true;
        if (!gone) keep[keep.length] = $apply($fItem, files, [i]);
      }
      if (keep.length < n) $fPut(info, keep);
    }
  }
  $fSend(info, "edit", 0);
}
// An edit spec's parts, or null: "c <list> <request>", a clear, or
// "r <list> <request> <index>,<index>...", a removal; the list 1 to
// 1,000,000, the request 0 to 1,000,000, and 1 to 1,000 indices, each 0 to
// 999,999 (lib/ui's `filesEdit`).
function $fSpec(value) {
  const w = [];
  const words = $mEachWord(value, (x) => {
    w[w.length] = x;
    return w.length <= 4;
  });
  if (!words) return null;
  const clear = w[0] === "c";
  if (w.length !== (clear ? 3 : 4) || (!clear && w[0] !== "r") || !$mWhole(w[1], 1, 1000000) || !$mWhole(w[2], 0, 1000000)) return null;
  const at = [];
  if (!clear) {
    const s = w[3];
    let from = 0;
    for (let i = 0; i <= s.length; i++) {
      if (i < s.length && $mCodeAt(s, i) !== 44) continue;
      const d = $mCut(s, from, i);
      from = i + 1;
      if (!$mWhole(d, 0, 999999) || at.length === 1000) return null;
      at[at.length] = $Number(d);
    }
  }
  return { __proto__: null, clear, list: $Number(w[1]), req: w[2], at };
}
function $fEventProblem(tag, name, value) {
  if (name === "lsc-files") return tag !== "input" ? "on_files is only for a file input" : value === "" ? "" : "lsc-files takes no value";
  // An unlisten carries no spec (""), so taking files_edit off a mounted input passes.
  if (name === "lsc-files-edit") return tag !== "input" ? "files_edit is only for a file input" : value === "" || $fSpec(value) !== null ? "" : "a files edit is ui.filesEdit's spec";
  return null;
}
function $fAttrProblem(tag, name, value) {
  if (name === "type") return tag === "input" && value === "file" ? "" : null;
  if (name !== "accept" && name !== "capture" && name !== "multiple") return null;
  if (tag !== "input") return name + " is only for a file input";
  if (name === "accept") return $fParts(value) !== null ? "" : "accept is not a list of 1 to 16 types, each a MIME type or an extension, between commas";
  if (name === "capture") return value === "user" || value === "environment" ? "" : "capture is user or environment";
  return value === "" ? "" : "multiple takes no value";
}
// A listen or unlisten of `lsc-files` or `lsc-files-edit`, on a file input
// only. The first `lsc-files` listens on the node itself and waits for the
// list's end to send its `mount` record. An edit is asked for when it is
// first put on the input and each time its request changes; one on an
// input this list made is not run, since its `mount` record tells the app
// the list it holds.
function $fListen(info, name, value, op) {
  if (name !== "lsc-files" && name !== "lsc-files-edit") return false;
  if ($apply($mInType, info.node, []) !== "file") throw new $ErrorCtor(name + " is only for a file input");
  info.ctl = null;
  if (name === "lsc-files-edit") {
    const s = op === "unlisten" ? null : $fSpec(value);
    if (s === null) info.freq = undefined;
    else if (info.freq !== s.req) {
      info.freq = s.req;
      $mAdd($fAsked, [info, s]);
    }
    return true;
  }
  if (info.fon === undefined) {
    info.fon = (e) => $fOn(e, info);
    info.fnew = true;
    $mAdd($fMade, info);
  }
  const on = op !== "unlisten";
  if (on !== info.fheard) {
    info.fheard = on;
    $mEachWord("change dragover drop paste", (t) => {
      $apply(on ? $mListen : $mUnlisten, info.node, [t, info.fon]);
      return true;
    });
  }
  return true;
}
// At mount, before the server's paint goes: its file inputs, as `$mMount`
// keeps typed text (an instance's only where `instances`, the paint's
// instances, are the list's).
function $fMount(instances) {
  $fPaint = $mMap();
  const all = $apply($mQueryAll, $domRoot, ["input[type=file]"]);
  for (let i = 0; i < $apply($domListLength, all, []); i++) {
    const el = $apply($domListItem, all, [i]);
    const id = $apply($domGetAttribute, el, ["id"]);
    if (typeof id !== "string" || !$mStarts(id, $mPrefix)) continue;
    if (!instances && $mIsDigit($mCodeAt(id, $mPrefix.length))) continue;
    $mPut($fPaint, id, el);
  }
}
// A made input's first record: the paint's files moved in where the ids
// match (the same `FileList`), else its own empty list.
function $fArrive(info) {
  const id = $apply($domGetAttribute, info.node, ["id"]);
  const old = typeof id === "string" && $mHas($fPaint, id) ? $mGet($fPaint, id) : null;
  if (old !== null) {
    $mDrop($fPaint, id);
    const files = $fList(old);
    const n = $fCount(files);
    if (n > 0 && $fSetFiles === undefined) $fLine(info, "lost the " + $String(n) + " files chosen before the page mounted: this browser cannot set an input's files");
    else if (n > 0) $apply($fSetFiles, info.node, [files]);
  }
  $fSend(info, "mount", 0);
}
// At the end of each applied patch list, once its records route against
// the tree it drew: the edits it asked for, then each made input's first
// record. The server's paint is used by the first list alone.
function $fSettle() {
  const asked = $fAsked;
  const made = $fMade;
  $fAsked = $mList();
  $fMade = $mList();
  for (let i = 0; i < asked.n; i++) {
    const a = $mGet(asked.m, i);
    const info = a[0];
    try {
      if (!info.dead && !info.fnew && info.fheard) $fEdit(info, a[1]);
    } catch (err) {
      $fLine(info, "could not run an edit");
    }
  }
  for (let i = 0; i < made.n; i++) {
    const info = $mGet(made.m, i);
    info.fnew = false;
    try {
      if (!info.dead) $fArrive(info);
    } catch (err) {
      $fLine(info, "could not send its first list");
    }
  }
  $fPaint = $mMap();
}
// An upload's body (`ui.upload`): a `FormData` of `form`'s names and values
// in turn, as text fields, first, so a server that streams the body reads a
// forgery token before any file, then the files the mounted file input with
// `on_files` whose view id is `id` holds now, each under the input's `name`;
// or why there is none, as a fixed text that names the id or a field and
// never a file. The input's `name` is the one the app gave it (`info.rn`;
// non-radio controls keep their unprefixed name on the page). No field may take it, or
// `_method`, which would send a method the page does not declare. lsc/page
// sends it only as a POST, which `$pageSend` has checked against the page's
// `data-lsc-posts`, of names and values in turn (an odd one fails to build).
// The files go from the input to the request: no byte is read here.
function $fBody(id, form) {
  const node = $mIdOk(id) ? $apply($domById, $domDocument, [$mPrefix + id]) : null;
  const info = node !== null && $mInside($domRoot, node) ? $mInfo(node) : null;
  const input = "file input \"" + id + "\"";
  if (info === null || info.dead || !info.fheard) return "no " + input;
  const files = $fList(node);
  const n = $fCount(files);
  if (n === 0) return input + " holds no files";
  const name = info.rn !== undefined ? info.rn : "";
  if (name === "") return input + " has no name";
  try {
    const body = new $fForm();
    for (let i = 0; i < form.length; i += 2) {
      if (form[i] === name || $mLower(form[i]) === "_method") return "an upload's field may not be named " + form[i];
      $apply($fFormAdd, body, [$pageCrlf(form[i]), $pageCrlf(form[i + 1])]);
    }
    for (let i = 0; i < n; i++) $apply($fFormAdd, body, [name, $apply($fItem, files, [i])]);
    return body;
  } catch (err) {
    return input + " could not build its upload";
  }
}

$fRun = {
  __proto__: null,
  attrProblem: $fAttrProblem,
  eventProblem: $fEventProblem,
  listen: $fListen,
  mount: $fMount,
  settle: $fSettle,
  body: $fBody,
};
