// The accepting paste: what an accepting paste listener (`ui.onPasteOnly`)
// takes from the clipboard, carried after the page's own code only when it
// calls `ui.onPasteOnly` (jsgen-runtime-dom.js declares `$pRun`, which this
// sets; the membrane reads the clipboard, keeps the browser's default from a
// paste this takes and queues its record).
// Whether a code unit is white space as String.prototype.trim counts it.
function $pWs(c) {
  return c <= 32 || c === 127 || (c >= 128 && c <= 160) || c === 0x1680 || (c >= 0x2000 && c <= 0x200a) || c === 0x2028 || c === 0x2029 || c === 0x202f || c === 0x205f || c === 0x3000 || c === 0xfeff;
}
// The text without white space at its ends (built-ins only through the membrane's captured copies).
function $pTrim(text) {
  let from = 0;
  let to = text.length;
  while (from < to && $pWs($mCodeAt(text, from))) from++;
  while (to > from && $pWs($mCodeAt(text, to - 1))) to--;
  return $mCut(text, from, to);
}
// Whether trimmed text is one http or https address: no white space in it, a host after the scheme.
function $pIsUrl(text) {
  const lower = $mLower(text);
  const at = $mStarts(lower, "https://") ? 8 : $mStarts(lower, "http://") ? 7 : 0;
  if (at === 0 || text.length === at) return false;
  let host = true;
  for (let i = 0; i < text.length; i++) {
    const c = $mCodeAt(text, i);
    if ($pWs(c)) return false;
    if (i === at && (c === 47 || c === 63 || c === 35 || c === 58)) host = false;
  }
  return host;
}
// What an accepting listener takes: `accepts` is the listener's kinds (1 for a
// URL, 2 for files), `kind` is "files" when the clipboard holds files, and
// `text` its plain text. The record's value, or null for a paste left to the
// browser: a clipboard with files, where files are accepted, whole, its text
// as it is; else text that is one URL, trimmed.
function $pTake(accepts, kind, text) {
  const trimmed = $pTrim(text);
  const url = (accepts & 1) !== 0 && $pIsUrl(trimmed);
  if ((accepts & 2) !== 0 && kind === "files") return url ? trimmed : text;
  return url ? trimmed : null;
}
// An accepting listener's kinds, as bits: 1 for a URL, 2 for files, 0 when the value is no such list.
function $pKinds(value) {
  return value === "accept:url" ? 1 : value === "accept:files" ? 2 : value === "accept:url,files" ? 3 : 0;
}
// An accepting paste: only what the listener names is taken, queued once as
// the record's value; the rest, and any paste into a readonly field, is the browser's.
function $pPaste(e, info, mode, kind, text) {
  const taken = $pTake($pKinds(mode), kind, text);
  if (taken === null || $apply($mHasAttr, info.node, ["readonly"])) return;
  $apply($mPrevent, e, []);
  $mEnqueue("paste", info, taken, false, kind, null, 0, "");
}
$pRun = {
  __proto__: null,
  ok: (value) => $pKinds(value) !== 0,
  paste: $pPaste,
};
