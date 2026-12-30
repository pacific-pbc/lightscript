// ---------------------------------------------------------------------
// The observe runtime: the membrane's part that runs lsc/ui's `ui.lengthOf`
// (`on_length:`, `lsc-length`: an element's computed length of a CSS
// property, whole px, again when it differs, looked at a frame after an
// attribute changes anywhere or the window resizes) and `ui.landed`
// (`on_landed:`, `lsc-landed`: the items that land in marked containers
// inside the element, one voice each, per batch). A page build carries this
// file after jsgen-runtime-scroll.js only when the page's code makes a
// `ui.LengthOf` or `ui.Landed` (js.lsc's `jsLazyPageRuntimes()`, part `"observe"`), so a page that
// only scrolls ships none of it. It is the membrane's code, under the
// membrane's sink rules (tests/dom_membrane.rs), and reaches the scroll
// runtime only through `$sObs`, which the last statement here sets.
const $sGetAttr = $mMethod($domElementProto, "getAttribute");
const $sAttrOptions = { __proto__: null, attributes: true, subtree: true };
const $sItemOptions = { __proto__: null, childList: true, subtree: true };
const $oNodes = $mMap();

function $oState(info) {
  let st = $mGet($oNodes, info.id);
  if (st !== undefined) return st;
  st = {
    __proto__: null,
    info,
    // A computed length reported (its property, or null; the px last sent),
    // and landed items reported (container and voice attributes, or null; the
    // observer of them; whether the first frame has passed).
    len: null,
    lenSent: -1,
    box: null,
    voice: null,
    lmo: null,
    ready: false,
    pend: false,
  };
  $mPut($oNodes, info.id, st);
  return st;
}

// The element's computed `prop` in whole px, "-" when it is no length in px,
// rem or em. rem and em resolve against the root's and the element's font size.
function $oLength(n, prop) {
  if ($mComputed === null) return "-";
  const cs = $apply($mComputed, $mGlobal, [n]);
  const t = $apply($mGetProp, cs, [prop]).trim();
  const u = t.endsWith("rem") ? "rem" : t.endsWith("em") ? "em" : t.endsWith("px") ? "px" : "";
  const v = u === "" ? NaN : $Number(t.slice(0, t.length - u.length));
  if (v !== v || v < 0) return "-";
  let base = 1;
  if (u === "em") base = $oFont(cs);
  else if (u === "rem") base = $oFont($apply($mComputed, $mGlobal, [$apply($mDocEl, $domDocument, [])]));
  const raw = v * base;
  if (!(raw <= 1000000)) return "-";
  return "" + ((raw + 0.5) | 0);
}

function $oFont(cs) {
  const f = $Number($apply($mGetProp, cs, ["font-size"]).replace("px", ""));
  return f === f ? f : 16;
}

function $oLengthStep(st) {
  const v = $oLength(st.info.node, st.len);
  if (v === st.lenSent) return;
  st.lenSent = v;
  $mEnqueue("lsc-length", st.info, v, false, "", null, 0, "");
}

// What can change a computed length without the view: an attribute (class,
// style, a theme's) anywhere on the page, or the window's size. One observer
// and one listener for all the lengths; each asks its element for a frame.
let $oLenMO = null;
function $oLenAsk() {
  $apply($mapForEachFn, $oNodes, [(st) => {
    if (st.len !== null) $oSchedule(st);
  }]);
}
function $oLenStop() {
  if ($oLenMO === null) return;
  let any = false;
  $apply($mapForEachFn, $oNodes, [(st) => {
    if (st.len !== null) any = true;
  }]);
  if (any) return;
  $apply($sDisconnect, $oLenMO, []);
  $oLenMO = null;
  $apply($mUnlisten, $mGlobal, ["resize", $oLenAsk, $sPassive]);
}
function $oLenWatch() {
  if ($oLenMO !== null || $sMO === null) return;
  $oLenMO = new $sMO($oLenAsk);
  $apply($sObserve, $oLenMO, [$apply($mDocEl, $domDocument, []), $sAttrOptions]);
  $apply($mListen, $mGlobal, ["resize", $oLenAsk, $sPassive]);
}


function $oSchedule(st) {
  if (st.pend) return;
  st.pend = true;
  if ($mFrame === null) $oFrame(st);
  else $apply($mFrame, $mGlobal, [() => $oFrame(st)]);
}

function $oFrame(st) {
  st.pend = false;
  const info = st.info;
  if (info.dead) $oSweep();
  if (info.dead || $mGet($oNodes, info.id) !== st) return;
  try {
    st.ready = true;
    if (st.len !== null) $oLengthStep(st);
  } catch (e) {
    $domConsoleLine("lsc: the membrane dropped an observation: " + $errorText(e));
  }
}

// Whether `el` is still inside `root` after the batch: it was not removed in
// the batch (a node that moved is in `gone` too, and its descendants stay
// theirs), and walking up from it reaches `root`. The callback runs after the
// whole batch, so the parents are where the batch left them.
function $oLive(el, root, gone) {
  if ($mHas(gone, el)) return false;
  let c = el;
  while (c !== null) {
    if (c === root) return true;
    c = $apply($mParent, c, []);
  }
  return false;
}

// The items that landed in a batch: each element that is a direct child of
// an element with the container attribute, alone or inside a bigger piece that
// landed whole, once, not one the batch also removed, not text; its voice is
// the voice attribute of the item or its nearest ancestor that has one.
function $oItems(st, records) {
  if (st.info.dead || st.box === null || !st.ready) return;
  const gone = $mMap();
  for (let i = 0; i < records.length; i++) {
    const nodes = $apply($sRemoved, records[i], []);
    for (let j = 0; j < nodes.length; j++) $mPut(gone, nodes[j], true);
  }
  const seen = $mMap();
  const voices = [];
  const visit = (el) => {
    if ($mHas(gone, el) || $mHas(seen, el)) return;
    $mPut(seen, el, true);
    const parent = $apply($mParent, el, []);
    if (parent !== null && $apply($sNodeType, parent, []) === 1 && $apply($mHasAttr, parent, [st.box])) {
      let v = null;
      let up = el;
      while (up !== null && $apply($sNodeType, up, []) === 1) {
        if ($apply($mHasAttr, up, [st.voice])) {
          v = $apply($sGetAttr, up, [st.voice]);
          break;
        }
        up = $apply($mParent, up, []);
      }
      voices.push(v !== null && $oWord(v) ? v : "");
      return;
    }
    let c = $apply($mFirstEl, el, []);
    while (c !== null) {
      visit(c);
      c = $apply($mNextEl, c, []);
    }
  };
  for (let i = 0; i < records.length; i++) {
    const nodes = $apply($sAdded, records[i], []);
    for (let j = 0; j < nodes.length; j++) {
      if ($apply($sNodeType, nodes[j], []) === 1 && $oLive(nodes[j], st.info.node, gone)) visit(nodes[j]);
    }
  }
  if (voices.length === 0) return;
  $mEnqueue("lsc-landed", st.info, voices.join(","), false, "", null, 0, "");
}


// 1 to 64 letters, digits, _ or -.
function $oWord(w) {
  if (w.length < 1 || w.length > 64) return false;
  for (let i = 0; i < w.length; i++) {
    const c = w.charCodeAt(i);
    if (!((c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95 || c === 45)) return false;
  }
  return true;
}

// "<container> <voice>" as two names, or null.
function $oLanded2(value) {
  const sp = value.indexOf(" ");
  if (sp < 1) return null;
  const a = value.slice(0, sp);
  const b = value.slice(sp + 1);
  return $oWord(a) && $oWord(b) ? [a, b] : null;
}

function $oUnlanded(st) {
  if (st.lmo === null) return;
  $apply($sDisconnect, st.lmo, []);
  st.lmo = null;
}

function $oProblem(name, value) {
  if (name === "lsc-length") return value === "" || $oWord(value) ? "" : "a length's property is 1 to 64 letters, digits, _ or -";
  return value === "" || $oLanded2(value) !== null ? "" : "landed items name a container attribute and a voice attribute";
}

function $oListen(info, name, value, op) {
  if (op === "unlisten") {
    $oDrop(info, name);
    return;
  }
  $oSweep();
  const st = $oState(info);
  if (name === "lsc-length") {
    if (value === "") return;
    st.len = value;
    st.lenSent = "";
    $oLenWatch();
  } else {
    const two = $oLanded2(value);
    if ($sMO === null || two === null) return;
    st.box = two[0];
    st.voice = two[1];
    if (st.lmo === null) {
      st.ready = false;
      st.lmo = new $sMO((records) => {
        try {
          $oItems(st, records);
        } catch (e) {
          $domConsoleLine("lsc: the membrane dropped a landing report: " + $errorText(e));
        }
      });
      $apply($sObserve, st.lmo, [info.node, $sItemOptions]);
    }
  }
  $oSchedule(st);
}

function $oDrop(info, name) {
  const st = $mGet($oNodes, info.id);
  if (st === undefined) return;
  if (name === "lsc-length") st.len = null;
  else {
    st.box = null;
    $oUnlanded(st);
  }
  if (st.len === null && st.box === null) $mDrop($oNodes, info.id);
  $oLenStop();
}

// An element that was removed lets go: swept as each listen arrives and as a
// frame finds it gone.
function $oSweep() {
  $apply($mapForEachFn, $oNodes, [
    (st, id) => {
      if (!st.info.dead) return;
      st.len = null;
      st.box = null;
      $oUnlanded(st);
      $mDrop($oNodes, id);
    },
  ]);
  $oLenStop();
}

$sObs = {
  __proto__: null,
  problem: $oProblem,
  listen: $oListen,
};
