// The caret runtime (the caret design's Q2, Q3, Q4 and Q5), carried after
// the page's own code only when it references `ui.onInput`, as every
// builder's `on_input:` does, or `selectionAs`, as a builder's
// `selection:` does (compiler/lsc/js.lsc's `jsLazyPageRuntimes()`, part
// `"caret"`). jsgen-runtime-dom.js declares `$cRun`, which this sets:
// without it an input record carries no selection. It reads a text field's
// selection after an edit, as the browser counts it, and the edit's
// `inputType` ("" from a script's plain event), for its input record
// (`sel`: `[start, end, backward, inputType, composing]`, with -1 for the
// offsets of a field whose type has no selection API, such as email, whose
// getters give null: its record carries the inputType and composing flag
// alone), and
// moves a waiting record's selection through the replay of its edit
// (`move`): inside the edit, to the same place in what it typed; before or
// after it, as far from the edit as it was. A record keeps its selection
// in UTF-16 units until `$pageTake` hands it out, when `take` turns it
// into UTF-8 bytes of the record's final value (`bytes`, Q1's snap), so
// lib/ui only stores what it gets. It also writes what the app gives, by
// wrapping the membrane's `$mApply`, `$mSetValue`, `$mRebase`, `$mOnInput`,
// `$mOnComposition` and `$mEmailValue` (below): a field's `selection:`
// (the `range` patch, kept in `want` until the field's `value` patch),
// converted from bytes of the app's text and put after the value (Q2
// Option 1), or held while the field composes and put at the
// composition's end, which closes with one input record (Q4 Option 1); and
// the caret through the app's rewrite of the text (Q6). The membrane's
// budget (tests/dom_membrane.rs) counts none of it.
const $cInDir = $mGetter($mInputP, "selectionDirection");
const $cAreaDir = $mGetter($mAreaP, "selectionDirection");
const $cInputEvP = $mProto("InputEvent");
const $cInputKind = $mGetter($cInputEvP, "inputType");
// Between UTF-16 offsets and UTF-8 bytes of `s`: with `u`, the bytes
// before its UTF-16 offset `x`; without, the UTF-16 offset at its byte `x`
// (Q1's snap). An `x` inside a character gives that character's start, or
// its end when `late`; past `s`, all of it. A lone surrogate counts the 3
// bytes of the U+FFFD it becomes.
const $cAt = (s, x, late, u) => {
  let b = 0;
  let i = 0;
  while (i < s.length) {
    const c = $codePointAt(s, i);
    const k = c > 0xffff ? 2 : 1;
    const w = c < 0x80 ? 1 : c < 0x800 ? 2 : k + 2;
    const p = u ? i : b;
    if (p >= x || (p + (u ? k : w) > x && !late)) break;
    b += w;
    i += k;
  }
  return u ? b : i;
};
// A `range` patch's value, "start end" in bytes (end first when backward),
// as `[low, high, backward]`, or null when it is not two offsets (a
// hand-built `ui.Attr`, Q2 item 6).
const $cRange = (w) => {
  const i = typeof w === "string" ? $apply($mIndexOf, w, [" "]) : 0;
  if (i < 1) return null;
  const a = $mCut(w, 0, i);
  const z = $mCut(w, i + 1);
  const x = $Number(a);
  const y = $Number(z);
  if (!(x >= 0 && y >= 0 && $String(x) === a && $String(y) === z)) return null;
  return x > y ? [y, x, true] : [x, y, false];
};
// The membrane's functions the caret runtime wraps, as the box size runtime
// wraps `$mApply`: what it adds runs only on a page that carries it.
const $cApply = $mApply;
const $cSetValue = $mSetValue;
const $cRebase = $mRebase;
const $cOnInput = $mOnInput;
const $cOnComposition = $mOnComposition;
const $cEmail = $mEmailValue;
// Puts `s`, `[start, end, direction]` in UTF-16 units, on a focused field
// (a field with no selection API keeps its own).
const $cSelect = (info, s) => {
  if ($mActiveEl() !== info.node) return;
  try {
    $apply(info.tag === "textarea" ? $mAreaRange : $mInRange, info.node, s);
  } catch (e) {}
};
// The selection of the record whose edit `$mRebase` last replayed, which
// the trim that follows it moves (a url field's, Q2 item 7), and whether
// `$mSetValue` replayed any edit (waiting records, or typing the next
// `change` carries): then they win, with their own caret (Q2 item 2).
let $cS = null;
let $cW = false;
$mPut($mOps, "range", true);
// A selection with no offsets (an email field's) is not moved.
$mRebase = (b, a, cur, sel) => {
  if (sel && sel[0] < 0) sel = null;
  $cS = sel;
  $cW = true;
  return $cRebase(b, a, cur, sel);
};
$mEmailValue = (v) => {
  const s = $cS;
  $cS = null;
  if (s) $cRun.trim(v, s);
  return $cEmail(v);
};
// The `range` patch (a `selection:`, "start end" in bytes of the value that
// follows, end first when backward) waits in `want` for the field's `value`
// patch; one on a node that is no control is ignored.
$mApply = (o) => {
  if (o.op !== "range") return $cApply(o);
  const info = $mGet($mById, o.id);
  if (info && info.ctl) info.ctl.want = o.value;
};
// The `value` patch, as the membrane makes it, then the caret. Unless the
// value was the one the app already gave (`known` stays) or replayed edits
// won, the caret goes through the app's rewrite of the text: a rewrite
// that keeps the length keeps its offset (Q6 Option 5), any other is
// mapped as one edit (`$mP` and `$mS` as the membrane's `$mCommon` left
// them). Then the range, if a `selection:` sent one (Q2 Option 1):
// converted from bytes of `v`, through a url field's trim; held while the
// field composes; never while the field's edits wait (Q2 item 2), which
// records no pair, so the same pair is put once the app has taken them;
// put only on a focused field, and not kept for later (Q2 item 5); and
// when the value was not written, only for a pair that differs from the
// last one given while the field did not compose and no edit of it
// waited, put or not (a field without focus took none), since the last
// render that gave none, and only where the field shows `v` (`seen`, the
// text the membrane last left in it).
$mSetValue = (info, v) => {
  const c = info.ctl;
  const k = c.known;
  const dom = $mValueOf(info);
  const old = c.held !== null ? c.held : dom;
  const text = $mIsText(info);
  let x = c.held !== null ? c.caret : text && $apply(info.tag === "textarea" ? $mAreaStart : $mInStart, info.node, []);
  if (typeof x !== "number") x = old.length;
  $cS = null;
  $cW = false;
  $cSetValue(info, v);
  const tv = c.known;
  // Edits that wait win (Q2 item 2), even when they give back the value the
  // app knows, which `$cSetValue` then leaves as it is: a record of the field
  // (`$mGroupWaits`, which also counts a radio's of the same name in its form).
  const won = ($cW && tv !== k) || $mGroupWaits(info);
  if (text && !won && tv !== k) {
    const y = old.length === tv.length ? x : $mMapAt(x, old, tv, $mP, $mS);
    if (c.composing) c.caret = y;
    else if (tv !== dom) $cSelect(info, [y, y]);
  }
  const p = c.want + "|" + v;
  const w = $cRange(c.want);
  c.want = c.hsel = null;
  if (!w) c.pair = null;
  if (!w || won) return;
  const a = $cAt(v, w[0], false);
  const s = [a, w[1] > w[0] ? $cAt(v, w[1], true) : a, w[2] ? "backward" : "forward"];
  if ($mInputType(info) === "url") {
    $cRun.trim(v, s);
    v = $cEmail(v);
  }
  if (c.composing) c.hsel = s;
  else if ($mValueOf(info) !== dom || (p !== c.pair && c.seen === v)) {
    c.pair = p;
    $cSelect(info, s);
  }
};
// An input after a composition's end that repeats its closing record sends
// nothing (Q4 item 5).
$mOnInput = (type, target, ev) => {
  const info = $mInfo(target);
  const c = info && info.ctl;
  if (c && type === "input") {
    const k = c.close;
    c.close = null;
    if (k === $mValueOf(info) && !c.composing) return;
  }
  $cOnInput(type, target, ev);
};
// A composition's end, as the membrane makes it (the commit's own edit to
// the held text); then the range the app gave while it composed, unless the
// commit changed the text after its last input event, and one input record
// with the final text and the field's selection, not composing (Q4 items 3
// to 5).
$mOnComposition = (type, target) => {
  const info = $mInfo(target);
  const c = info && info.ctl;
  const moved = c && $mValueOf(info) !== c.seen;
  $cOnComposition(type, target);
  if (!c || c.composing) return;
  const v = $mValueOf(info);
  const h = c.hsel;
  c.hsel = c.close = null;
  if (h && !moved) $cSelect(info, h);
  if (!$mListens(info, "input")) return;
  const s = $cRun.sel("input", info, null);
  if (s) s[3] = "insertCompositionText";
  c.seq++;
  $mEnqueue("input", info, v, false, "", null, c.seq, c.base, s);
  c.base = c.seen = c.close = v;
};
$cRun = {
  __proto__: null,
  // An input event's selection, and whether the field composes (Q4).
  sel: (type, info, ev) => {
    if (type !== "input" || !$mIsText(info)) return null;
    const c = info.ctl;
    // An edit since the app's last range while composing: it was for other text.
    c.hsel = null;
    const t = info.tag === "textarea";
    const n = info.node;
    const dir = t ? $cAreaDir : $cInDir;
    // No selection API (email): -1 for both offsets, which `take` hands out
    // as none.
    return [
      $apply(t ? $mAreaStart : $mInStart, n, []) ?? -1,
      $apply(t ? $mAreaEnd : $mInEnd, n, []) ?? -1,
      dir !== undefined && $apply(dir, n, []) === "backward",
      $cInputKind !== undefined && $apply($mIsProtoOf, $cInputEvP, [ev]) ? $apply($cInputKind, ev, []) : "",
      c.composing,
    ];
  },
  // A url field's trim of `s` (the membrane's `$mEmailValue`), with the
  // selection `sel` (UTF-16 offsets into `s`) moved through it: an end goes
  // to where the trimmed text up to it ends, so an end inside a run the
  // trim takes goes to where that run was (Q2 item 7).
  trim: (s, sel) => {
    const n = $cEmail(s).length;
    for (let i = 0; i < 2; i++) {
      const y = $cEmail($mCut(s, 0, sel[i]) + "x").length - 1;
      sel[i] = y < n ? y : n;
    }
  },
  // `p` and `e`: where the edit starts and ends in the record's text; `from`:
  // where it starts in the text it is made to; `$mAt`: where it ends there.
  move: (sel, p, e, from) => {
    for (let i = 0; i < 2; i++) {
      const x = sel[i];
      sel[i] = x < p ? (from > p - x ? from - p + x : 0) : x > e ? $mAt + x - e : from + x - p;
    }
  },
  // The selection `sel` (UTF-16 offsets into `s`) in UTF-8 bytes of `s`,
  // as `[start, end, backward]` (the caret design's Q1 and Q3), or null for
  // a negative offset. A start inside a surrogate pair goes to that
  // character's start, a non-empty range's end to its end; past `s` is its
  // end; an end before the start is the start; an empty range is forward.
  bytes: (s, sel) => {
    const a = sel[0];
    const z = sel[1];
    if (a < 0 || z < 0) return null;
    const from = $cAt(s, a, false, true);
    const to = z > a ? $cAt(s, z, true, true) : from;
    return [from, to, sel[2] && to > from];
  },
  // `$pageTake`'s record `r` for the queued edit `e`, with its selection in
  // bytes (-1 for none), its inputType and whether it was composing
  // (lsc/page's `recordOf` reads items 11 to 15).
  take: (r, e) => {
    const q = $cRun.bytes(e.value, e.sel) || [-1, -1];
    return [r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], r[9], r[10], $String(q[0]), $String(q[1]), q[2] ? "true" : "false", e.sel[3], e.sel[4] ? "true" : "false"];
  },
};
