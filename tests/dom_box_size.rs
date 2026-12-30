//! End-to-end headless Chrome CDP tests for `ui.onBoxSize` and
//! `ui.boxSizeRecord` (PAC-959):
//!
//! 1. Initial rendered border-box size (including border + padding + fractional
//!    subpixel float64 precision; proving authored `min-height` is not
//!    substituted and subpixel extents are not rounded downward).
//! 2. Dynamic resize triggers: multiline text wrapping / content changes,
//!    dynamic styles (`padding`), late web-font loading (`FontFace` metric
//!    change), and viewport/breakpoint resize.
//! 3. Hide (`display: none`) -> reports `0, 0`; show again -> reports restored
//!    border-box size.
//! 4. Element removal AND attribute removal (`unlisten`) with a queued
//!    observation -> disconnects/unobserves immediately, cancels queued
//!    observations, zero stale callbacks to destroyed/unobserved model.
//! 5. Independent sibling observers (`#sib-a`, `#sib-b`) -> each reports its
//!    own border-box size with zero cross-talk.
//! 6. Repeated mount/unmount cycles -> zero leaks, zero stale callbacks, fresh
//!    initial measurement on each remount.
//! 7. Deduplication of unchanged sizes (unrelated re-renders, non-sizing class
//!    toggles, and idle frames emit zero duplicate callbacks; no timers/polling).
//!
//! A missing Chrome is fetched, or fails the test (tests/support/chrome.rs);
//! `LSC_SKIP_CHROME=1` skips it.

#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/ci.rs"]
mod ci;

#[path = "support/chrome.rs"]
mod chrome;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/key_value.rs"]
mod key_value;

use cdp::Cdp;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Builds a minimal, self-contained OpenType/TrueType font with tall vertical
/// metrics (`ascent = 2200`, `descent = -600` on `unitsPerEm = 1000`) covering
/// printable ASCII (`0x20..=0x7E`), so the late `FontFace` test needs no
/// external font asset.
fn minimal_tall_ttf() -> Vec<u8> {
    fn put_u16(b: &mut Vec<u8>, v: u16) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn put_i16(b: &mut Vec<u8>, v: i16) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn put_u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn checksum(bytes: &[u8]) -> u32 {
        let mut sum: u32 = 0;
        for chunk in bytes.chunks(4) {
            let mut buf = [0u8; 4];
            buf[..chunk.len()].copy_from_slice(chunk);
            sum = sum.wrapping_add(u32::from_be_bytes(buf));
        }
        sum
    }

    // OS/2 (version 4, 96 bytes)
    let mut os2 = Vec::with_capacity(96);
    put_u16(&mut os2, 4); // version
    put_i16(&mut os2, 600); // xAvgCharWidth
    put_u16(&mut os2, 400); // usWeightClass
    put_u16(&mut os2, 5); // usWidthClass
    put_u16(&mut os2, 0); // fsType
    for _ in 0..10 {
        put_i16(&mut os2, 0); // subscript/superscript/strikeout
    }
    put_i16(&mut os2, 0); // sFamilyClass
    os2.extend_from_slice(&[0u8; 10]); // panose
    put_u32(&mut os2, 1); // ulUnicodeRange1 (Basic Latin)
    put_u32(&mut os2, 0);
    put_u32(&mut os2, 0);
    put_u32(&mut os2, 0);
    os2.extend_from_slice(b"TEST"); // achVendID
    put_u16(&mut os2, 0x0040); // fsSelection (REGULAR)
    put_u16(&mut os2, 0x0020); // usFirstCharIndex
    put_u16(&mut os2, 0x007E); // usLastCharIndex
    put_i16(&mut os2, 2200); // sTypoAscender
    put_i16(&mut os2, -600); // sTypoDescender
    put_i16(&mut os2, 200); // sTypoLineGap
    put_u16(&mut os2, 2200); // usWinAscent
    put_u16(&mut os2, 600); // usWinDescent
    put_u32(&mut os2, 1); // ulCodePageRange1
    put_u32(&mut os2, 0); // ulCodePageRange2
    put_i16(&mut os2, 500); // sxHeight
    put_i16(&mut os2, 700); // sCapHeight
    put_u16(&mut os2, 0); // usDefaultChar
    put_u16(&mut os2, 0x0020); // usBreakChar
    put_u16(&mut os2, 0); // usMaxContext

    // cmap: format 4 mapping 0x0020..=0x007E to glyph 1
    let mut cmap = Vec::new();
    put_u16(&mut cmap, 0); // version
    put_u16(&mut cmap, 1); // numTables
    put_u16(&mut cmap, 3); // platformID (Windows)
    put_u16(&mut cmap, 1); // encodingID (Unicode BMP)
    put_u32(&mut cmap, 12); // offset
    let glyph_count: u16 = 0x007E - 0x0020 + 1;
    let subtable_len: u16 = 14 + 16 + 2 + glyph_count * 2;
    put_u16(&mut cmap, 4); // format
    put_u16(&mut cmap, subtable_len);
    put_u16(&mut cmap, 0); // language
    put_u16(&mut cmap, 4); // segCountX2 (2 segments)
    put_u16(&mut cmap, 4); // searchRange
    put_u16(&mut cmap, 1); // entrySelector
    put_u16(&mut cmap, 0); // rangeShift
    put_u16(&mut cmap, 0x007E); // endCode[0]
    put_u16(&mut cmap, 0xFFFF); // endCode[1]
    put_u16(&mut cmap, 0); // reservedPad
    put_u16(&mut cmap, 0x0020); // startCode[0]
    put_u16(&mut cmap, 0xFFFF); // startCode[1]
    put_i16(&mut cmap, 0); // idDelta[0]
    put_i16(&mut cmap, 1); // idDelta[1]
    put_u16(&mut cmap, 4); // idRangeOffset[0] -> glyphIdArray[0]
    put_u16(&mut cmap, 0); // idRangeOffset[1]
    for _ in 0..glyph_count {
        put_u16(&mut cmap, 1);
    }

    // glyf: one 32-byte simple triangle glyph for glyph 0 (.notdef), repeated for glyph 1
    let mut one_glyph = Vec::with_capacity(32);
    put_i16(&mut one_glyph, 1); // numberOfContours
    put_i16(&mut one_glyph, 0); // xMin
    put_i16(&mut one_glyph, 0); // yMin
    put_i16(&mut one_glyph, 500); // xMax
    put_i16(&mut one_glyph, 700); // yMax
    put_u16(&mut one_glyph, 2); // endPtsOfContours[0]
    put_u16(&mut one_glyph, 0); // instructionLength
    one_glyph.extend_from_slice(&[0x01, 0x01, 0x01]); // flags: on-curve, 16-bit deltas
    put_i16(&mut one_glyph, 0);
    put_i16(&mut one_glyph, 500);
    put_i16(&mut one_glyph, -500);
    put_i16(&mut one_glyph, 0);
    put_i16(&mut one_glyph, 0);
    put_i16(&mut one_glyph, 700);
    while one_glyph.len() % 4 != 0 {
        one_glyph.push(0);
    }
    let mut glyf = Vec::with_capacity(one_glyph.len() * 2);
    glyf.extend_from_slice(&one_glyph);
    glyf.extend_from_slice(&one_glyph);

    // head (54 bytes; checkSumAdjustment patched at offset 8 after assembly)
    let mut head = Vec::with_capacity(54);
    put_u32(&mut head, 0x0001_0000); // version
    put_u32(&mut head, 0x0001_0000); // fontRevision
    put_u32(&mut head, 0); // checkSumAdjustment
    put_u32(&mut head, 0x5F0F_3CF5); // magicNumber
    put_u16(&mut head, 0x0003); // flags
    put_u16(&mut head, 1000); // unitsPerEm
    head.extend_from_slice(&[0u8; 16]); // created, modified
    put_i16(&mut head, 0); // xMin
    put_i16(&mut head, 0); // yMin
    put_i16(&mut head, 500); // xMax
    put_i16(&mut head, 700); // yMax
    put_u16(&mut head, 0); // macStyle
    put_u16(&mut head, 8); // lowestRecPPEM
    put_i16(&mut head, 2); // fontDirectionHint
    put_i16(&mut head, 0); // indexToLocFormat (short)
    put_i16(&mut head, 0); // glyphDataFormat

    // hhea (36 bytes)
    let mut hhea = Vec::with_capacity(36);
    put_u32(&mut hhea, 0x0001_0000); // version
    put_i16(&mut hhea, 2200); // ascent
    put_i16(&mut hhea, -600); // descent
    put_i16(&mut hhea, 200); // lineGap
    put_u16(&mut hhea, 600); // advanceWidthMax
    put_i16(&mut hhea, 0); // minLeftSideBearing
    put_i16(&mut hhea, 100); // minRightSideBearing
    put_i16(&mut hhea, 500); // xMaxExtent
    put_i16(&mut hhea, 1); // caretSlopeRise
    put_i16(&mut hhea, 0); // caretSlopeRun
    put_i16(&mut hhea, 0); // caretOffset
    for _ in 0..4 {
        put_i16(&mut hhea, 0); // reserved
    }
    put_i16(&mut hhea, 0); // metricDataFormat
    put_u16(&mut hhea, 2); // numberOfHMetrics

    // hmtx (2 metrics)
    let mut hmtx = Vec::with_capacity(8);
    put_u16(&mut hmtx, 600);
    put_i16(&mut hmtx, 0);
    put_u16(&mut hmtx, 600);
    put_i16(&mut hmtx, 0);

    // loca (short format: offsets / 2)
    let mut loca = Vec::with_capacity(6);
    let step = (one_glyph.len() / 2) as u16;
    put_u16(&mut loca, 0);
    put_u16(&mut loca, step);
    put_u16(&mut loca, step * 2);

    // maxp (version 1.0, 32 bytes)
    let mut maxp = Vec::with_capacity(32);
    put_u32(&mut maxp, 0x0001_0000); // version
    put_u16(&mut maxp, 2); // numGlyphs
    put_u16(&mut maxp, 3); // maxPoints
    put_u16(&mut maxp, 1); // maxContours
    maxp.extend_from_slice(&[0u8; 22]);

    // name (format 0, 4 standard Windows Unicode BMP records)
    let records: &[(u16, &str)] =
        &[(1, "LateTallWebFont"), (2, "Regular"), (4, "LateTallWebFont"), (6, "LateTallWebFont")];
    let mut name = Vec::new();
    let mut strings = Vec::new();
    put_u16(&mut name, 0); // format
    put_u16(&mut name, records.len() as u16);
    put_u16(&mut name, 6 + (records.len() as u16) * 12); // stringOffset
    for &(name_id, text) in records {
        let start = strings.len() as u16;
        for ch in text.encode_utf16() {
            put_u16(&mut strings, ch);
        }
        let len = (strings.len() as u16) - start;
        put_u16(&mut name, 3); // platformID (Windows)
        put_u16(&mut name, 1); // encodingID (Unicode BMP)
        put_u16(&mut name, 0x0409); // languageID (en-US)
        put_u16(&mut name, name_id);
        put_u16(&mut name, len);
        put_u16(&mut name, start);
    }
    name.extend_from_slice(&strings);

    // post (version 3.0, 32 bytes)
    let mut post = Vec::with_capacity(32);
    put_u32(&mut post, 0x0003_0000);
    post.extend_from_slice(&[0u8; 28]);

    // Tables sorted alphabetically by 4-byte tag (SFNT requirement).
    let tables: [([u8; 4], Vec<u8>); 10] = [
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ];

    let num_tables = tables.len() as u16;
    let mut out = Vec::new();
    put_u32(&mut out, 0x0001_0000); // sfntVersion
    put_u16(&mut out, num_tables);
    put_u16(&mut out, 128); // searchRange = 8 * 16
    put_u16(&mut out, 3); // entrySelector = log2(8)
    put_u16(&mut out, num_tables * 16 - 128); // rangeShift

    let mut offset = 12usize + (tables.len() * 16);
    let mut head_offset = 0usize;
    for (tag, data) in &tables {
        if tag == b"head" {
            head_offset = offset;
        }
        out.extend_from_slice(tag);
        put_u32(&mut out, checksum(data));
        put_u32(&mut out, offset as u32);
        put_u32(&mut out, data.len() as u32);
        offset += (data.len() + 3) & !3;
    }
    for (_, data) in &tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    let adj = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_offset + 8..head_offset + 12].copy_from_slice(&adj.to_be_bytes());
    out
}

fn page_html() -> String {
    let font_bytes = minimal_tall_ttf().iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",");
    let template = r##"<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>box size</title>
<style>
  *, *::before, *::after { box-sizing: border-box; }
  html, body { margin: 0; padding: 0; font-family: sans-serif; font-size: 16px; line-height: 20px; }
  .bs-controls { display: flex; flex-wrap: wrap; gap: 4px; padding: 4px; }
  .bs-subpixel {
    width: 240.5px;
    min-height: 16px;
    border: 3px solid #222;
    padding: 11.25px 14.5px;
  }
  .bs-sub-inner { height: 30.25px; }
  .bs-bar {
    width: 100%;
    min-height: 20px;
    border: 4px solid #333;
    padding: 8px 12px;
    background: #f4f4f4;
  }
  .bs-bar p { margin: 0; }
  .bs-hidden { display: none; }
  .bs-tint { background: #dceeff; }
  .bs-late-font { font-family: "LateTallWebFont", sans-serif; line-height: normal; }
  @media (max-width: 420px) {
    .bs-bar { padding: 14px 10px; }
  }
  .bs-siblings { display: flex; gap: 12px; margin-top: 8px; }
  .bs-sib { width: 140px; height: 40px; border: 2px solid #444; padding: 4px; }
  .bs-sib-b { width: 180px; height: 52px; }
  .bs-sib-tall { height: 110px; }
</style>
<div id="app"></div>
<script>
window.lscConsole = [];
const lscErr = console.error;
console.error = (...a) => {
  window.lscConsole.push(a.join(" "));
  lscErr.apply(console, a);
};
const lscSleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lscFrames = async (n) => {
  for (let i = 0; i < n; i++) await new Promise((r) => requestAnimationFrame(r));
};
window.lscReady = (async () => {
  for (let waited = 0; waited < 60000; waited += 10) {
    const f = document.querySelector("[data-bs-fixture]");
    if (f !== null && Number(f.dataset.barCount || "0") >= 1 && Number(f.dataset.subCount || "0") >= 1) {
      await lscFrames(3);
      return "ready";
    }
    await lscSleep(10);
  }
  return "lsc-error: not ready after 60s, console: " + window.lscConsole.join(" / ");
})();
window.lscState = async (frames = 4) => {
  await lscFrames(frames);
  const f = document.querySelector("[data-bs-fixture]");
  const bar = document.getElementById("lsc-app-bar");
  const sub = document.getElementById("lsc-app-subpixel-box");
  const br = bar ? bar.getBoundingClientRect() : { width: 0, height: 0 };
  const sr = sub ? sub.getBoundingClientRect() : { width: 0, height: 0 };
  return [
    "mounted=" + f.dataset.mounted,
    "observing=" + f.dataset.observing,
    "hidden=" + f.dataset.hidden,
    "cycle=" + f.dataset.cycle,
    "noop=" + f.dataset.noop,
    "bar_w=" + f.dataset.barW,
    "bar_h=" + f.dataset.barH,
    "bar_count=" + f.dataset.barCount,
    "dom_bar_w=" + br.width,
    "dom_bar_h=" + br.height,
    "sub_w=" + f.dataset.subW,
    "sub_h=" + f.dataset.subH,
    "sub_count=" + f.dataset.subCount,
    "dom_sub_w=" + sr.width,
    "dom_sub_h=" + sr.height,
    "sib_a_w=" + f.dataset.sibAW,
    "sib_a_h=" + f.dataset.sibAH,
    "sib_a_count=" + f.dataset.sibACount,
    "sib_b_w=" + f.dataset.sibBW,
    "sib_b_h=" + f.dataset.sibBH,
    "sib_b_count=" + f.dataset.sibBCount,
    "stale_unmounted=" + f.dataset.staleUnmounted,
    "stale_unobserved=" + f.dataset.staleUnobserved,
    "invalid=" + f.dataset.invalid,
    "errors=" + window.lscConsole.length,
    "errtext=" + window.lscConsole.join(" / "),
  ].join("|");
};
window.lscClick = (id) => {
  const el = document.getElementById("lsc-app-" + id);
  if (!el) return "missing:" + id;
  el.click();
  return "clicked:" + id;
};
window.lscResizeThenClick = (btnId, extraHeightPx) => {
  // Force a layout resize on #bar and immediately click btnId in the same turn
  // so ResizeObserver has a pending observation while the app unmounts or
  // stops listening to #bar.
  const bar = document.getElementById("lsc-app-bar");
  const btn = document.getElementById("lsc-app-" + btnId);
  if (!bar || !btn) return "missing";
  bar.style.minHeight = extraHeightPx + "px";
  void bar.getBoundingClientRect();
  btn.click();
  return "done";
};
window.lscMutateBarMinHeight = (px) => {
  const bar = document.getElementById("lsc-app-bar");
  if (!bar) return "missing";
  bar.style.minHeight = px + "px";
  void bar.getBoundingClientRect();
  return "ok";
};
window.lscLoadLateFont = async () => {
  const face = new FontFace(
    "LateTallWebFont",
    new Uint8Array([__FONT_BYTES__]),
    { ascentOverride: "240%", descentOverride: "80%", sizeAdjust: "180%" }
  );
  document.fonts.add(face);
  await face.load();
  await document.fonts.ready;
  await lscFrames(4);
  return face.status;
};
</script>
<script type="module" src="boxsize.dom.mjs" data-lsc-root="app"></script>
"##;
    template.replace("__FONT_BYTES__", &font_bytes)
}

const LIMIT: Duration = Duration::from_secs(180);

fn build() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dom_box_size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("boxsize.dom.lsc"), include_str!("dom_box_size/boxsize.dom.lsc")).unwrap();
        let built = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .args(["build", "--target", "dom", "-o", "boxsize.dom.mjs", "boxsize.dom.lsc"])
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "boxsize.dom.lsc did not build:\n{}{}",
            String::from_utf8_lossy(&built.stdout),
            String::from_utf8_lossy(&built.stderr)
        );
        std::fs::write(dir.join("page.html"), page_html()).unwrap();
        dir
    })
    .as_path()
}

fn field_val<'a>(state: &'a str, key: &str) -> &'a str {
    key_value::key_value(state.split('|'), key).unwrap_or_else(|| panic!("missing {key:?} in {state:?}"))
}

fn field_i32(state: &str, key: &str) -> i32 {
    let v = field_val(state, key);
    v.parse::<i32>().unwrap_or_else(|e| panic!("non-int {key}={v:?} in {state:?}: {e}"))
}

fn field_f64(state: &str, key: &str) -> f64 {
    let v = field_val(state, key);
    v.parse::<f64>().unwrap_or_else(|e| panic!("non-f64 {key}={v:?} in {state:?}: {e}"))
}

fn assert_near(got: f64, want: f64, tol: f64, label: &str) {
    assert!((got - want).abs() <= tol, "{label}: got {got}, want {want} (tolerance {tol})");
}

fn run_with_cdp<F, T>(chrome: &Path, dir: &Path, deadline: Instant, f: F) -> Result<T, String>
where
    F: Fn(&mut Cdp, &str) -> Result<T, String>,
{
    let url = format!("file://{}", dir.join("page.html").display());
    Cdp::run(chrome, dir, deadline, |cdp| {
        let session = cdp.open(&url)?;
        cdp.call(
            Some(&session),
            "Emulation.setDeviceMetricsOverride",
            "{\"width\":640,\"height\":800,\"deviceScaleFactor\":2,\"mobile\":false}",
        )?;
        let ready = cdp.evaluate(&session, "window.lscReady")?;
        if ready != "ready" {
            return Err(format!("page did not become ready: {ready}"));
        }
        f(cdp, &session)
    })
}

#[test]
fn box_size_observes_layout_hides_dedups_and_cancels_cleanly_in_chrome() {
    let Some(chrome) = chrome::chrome() else {
        eprintln!("skipping dom_box_size: LSC_SKIP_CHROME=1");
        return;
    };
    let dir = build();
    let deadline = Instant::now() + LIMIT;
    run_with_cdp(&chrome, dir, deadline, |cdp, session| {
        // 1. Initial rendered border-box size: border + padding + subpixel float64.
        let s0 = cdp.evaluate(session, "window.lscState(4)")?;
        assert_eq!(field_i32(&s0, "errors"), 0, "console errors: {s0}");
        assert_eq!(field_i32(&s0, "invalid"), 0, "invalid records: {s0}");
        assert_eq!(field_i32(&s0, "stale_unmounted"), 0, "stale unmounted: {s0}");
        assert_eq!(field_i32(&s0, "stale_unobserved"), 0, "stale unobserved: {s0}");

        // #subpixel-box: 240.5px wide; height = 3+11.25+30.25+11.25+3 = 58.75px
        // (authored min-height is 16px, proving actual rendered border-box is reported
        // and fractional subpixel values are preserved without downward rounding).
        let sub_w = field_f64(&s0, "sub_w");
        let sub_h = field_f64(&s0, "sub_h");
        let dom_sub_w = field_f64(&s0, "dom_sub_w");
        let dom_sub_h = field_f64(&s0, "dom_sub_h");
        assert_near(sub_w, 240.5, 0.05, "initial subpixel width");
        assert_near(sub_h, 58.75, 0.05, "initial subpixel height");
        assert_near(sub_w, dom_sub_w, 0.1, "subpixel width matches DOM");
        assert_near(sub_h, dom_sub_h, 0.1, "subpixel height matches DOM");
        assert!(sub_w > 240.0 && sub_h > 58.0, "subpixel fractions not floored: {s0}");

        // #bar initial size: width=640, height=4+8+20+8+4=44 (authored min-height=20).
        let bar_w0 = field_f64(&s0, "bar_w");
        let bar_h0 = field_f64(&s0, "bar_h");
        let dom_bar_w0 = field_f64(&s0, "dom_bar_w");
        let dom_bar_h0 = field_f64(&s0, "dom_bar_h");
        assert_near(bar_w0, 640.0, 0.5, "initial bar width");
        assert_near(bar_h0, 44.0, 0.5, "initial bar height (border+padding+content)");
        assert_near(bar_w0, dom_bar_w0, 0.25, "bar width matches DOM");
        assert_near(bar_h0, dom_bar_h0, 0.25, "bar height matches DOM");

        // 7. Deduplication of unchanged sizes: unrelated re-renders, non-sizing class
        // toggle, and idle frames must NOT emit duplicate callbacks.
        let count_before_noop = field_i32(&s0, "bar_count");
        cdp.evaluate(session, "window.lscClick('btn-noop')")?;
        cdp.evaluate(session, "window.lscClick('btn-tint')")?;
        cdp.evaluate(session, "window.lscClick('btn-noop')")?;
        let s_dedup = cdp.evaluate(session, "window.lscState(8)")?;
        assert_eq!(field_i32(&s_dedup, "noop"), 2, "noop clicks ran: {s_dedup}");
        assert_eq!(
            field_i32(&s_dedup, "bar_count"),
            count_before_noop,
            "unchanged box size must not emit duplicate callbacks: {s_dedup}"
        );

        // 2a. Multiline text wrapping / content change.
        cdp.evaluate(session, "window.lscClick('btn-long')")?;
        let s_long = cdp.evaluate(session, "window.lscState(4)")?;
        let bar_h_long = field_f64(&s_long, "bar_h");
        assert!(
            bar_h_long > bar_h0 + 15.0,
            "wrapping text should increase height ({bar_h0} -> {bar_h_long}): {s_long}"
        );
        assert_near(bar_h_long, field_f64(&s_long, "dom_bar_h"), 0.5, "wrapped bar height matches DOM");

        // 2b. Dynamic style change (padding 8px -> 24px adds 32px to height).
        cdp.evaluate(session, "window.lscClick('btn-pad')")?;
        let s_pad = cdp.evaluate(session, "window.lscState(4)")?;
        let bar_h_pad = field_f64(&s_pad, "bar_h");
        assert_near(bar_h_pad, bar_h_long + 32.0, 1.0, "dynamic padding increases border-box height");
        assert_near(bar_h_pad, field_f64(&s_pad, "dom_bar_h"), 0.5, "padded bar height matches DOM");
        // Revert padding + long text back to short for crisp font & viewport assertions.
        cdp.evaluate(session, "window.lscClick('btn-pad')")?;
        cdp.evaluate(session, "window.lscClick('btn-long')")?;
        let s_short = cdp.evaluate(session, "window.lscState(4)")?;
        assert_near(field_f64(&s_short, "bar_h"), bar_h0, 0.5, "reverted bar height");

        // 2c. Late web-font load metric change.
        cdp.evaluate(session, "window.lscClick('btn-font')")?;
        let s_pre_font = cdp.evaluate(session, "window.lscState(4)")?;
        let h_pre_font = field_f64(&s_pre_font, "bar_h");
        let font_status = cdp.evaluate(session, "window.lscLoadLateFont()")?;
        assert_eq!(font_status, "loaded", "late web font failed to load: {font_status}");
        let s_post_font = cdp.evaluate(session, "window.lscState(4)")?;
        let h_post_font = field_f64(&s_post_font, "bar_h");
        assert!(
            h_post_font > h_pre_font + 15.0,
            "late web-font load should grow bar height ({h_pre_font} -> {h_post_font}): {s_post_font}"
        );
        assert_near(h_post_font, field_f64(&s_post_font, "dom_bar_h"), 0.5, "post-font height matches DOM");
        // Disable late font class and turn on long text for viewport breakpoint resize test.
        cdp.evaluate(session, "window.lscClick('btn-font')")?;
        cdp.evaluate(session, "window.lscClick('btn-long')")?;
        let s_wide = cdp.evaluate(session, "window.lscState(4)")?;
        let w_wide = field_f64(&s_wide, "bar_w");
        let h_wide = field_f64(&s_wide, "bar_h");

        // 2d. Viewport / breakpoint resize (640 -> 300 -> 640).
        cdp.call(
            Some(session),
            "Emulation.setDeviceMetricsOverride",
            "{\"width\":300,\"height\":800,\"deviceScaleFactor\":2,\"mobile\":false}",
        )?;
        let s_narrow = cdp.evaluate(session, "window.lscState(5)")?;
        let w_narrow = field_f64(&s_narrow, "bar_w");
        let h_narrow = field_f64(&s_narrow, "bar_h");
        assert_near(w_narrow, 300.0, 1.0, "narrow viewport bar width");
        assert!(
            h_narrow > h_wide + 20.0,
            "narrow viewport wraps text + triggers media query ({h_wide} -> {h_narrow}): {s_narrow}"
        );
        assert_near(h_narrow, field_f64(&s_narrow, "dom_bar_h"), 0.5, "narrow height matches DOM");

        cdp.call(
            Some(session),
            "Emulation.setDeviceMetricsOverride",
            "{\"width\":640,\"height\":800,\"deviceScaleFactor\":2,\"mobile\":false}",
        )?;
        let s_back_wide = cdp.evaluate(session, "window.lscState(5)")?;
        assert_near(field_f64(&s_back_wide, "bar_w"), w_wide, 1.0, "restored wide bar width");
        assert_near(field_f64(&s_back_wide, "bar_h"), h_wide, 1.0, "restored wide bar height");

        // 3. Hide (`display: none`) -> reports 0, 0; show again -> reports restored size.
        cdp.evaluate(session, "window.lscClick('btn-hide')")?;
        let s_hidden = cdp.evaluate(session, "window.lscState(4)")?;
        assert_eq!(field_val(&s_hidden, "hidden"), "1", "bar marked hidden: {s_hidden}");
        assert_near(field_f64(&s_hidden, "bar_w"), 0.0, 0.001, "hidden bar width is 0");
        assert_near(field_f64(&s_hidden, "bar_h"), 0.0, 0.001, "hidden bar height is 0");

        cdp.evaluate(session, "window.lscClick('btn-hide')")?;
        let s_shown = cdp.evaluate(session, "window.lscState(4)")?;
        assert_eq!(field_val(&s_shown, "hidden"), "0", "bar shown again: {s_shown}");
        assert_near(field_f64(&s_shown, "bar_w"), w_wide, 1.0, "shown bar width restored");
        assert_near(field_f64(&s_shown, "bar_h"), h_wide, 1.0, "shown bar height restored");

        // 5. Independent sibling observers: resizing A must not fire B, and vice versa.
        let s_sib0 = cdp.evaluate(session, "window.lscState(3)")?;
        assert_near(field_f64(&s_sib0, "sib_a_w"), 140.0, 0.5, "sib A initial width");
        assert_near(field_f64(&s_sib0, "sib_a_h"), 40.0, 0.5, "sib A initial height");
        assert_near(field_f64(&s_sib0, "sib_b_w"), 180.0, 0.5, "sib B initial width");
        assert_near(field_f64(&s_sib0, "sib_b_h"), 52.0, 0.5, "sib B initial height");
        let a_c0 = field_i32(&s_sib0, "sib_a_count");
        let b_c0 = field_i32(&s_sib0, "sib_b_count");

        cdp.evaluate(session, "window.lscClick('btn-sib-a')")?;
        let s_sib1 = cdp.evaluate(session, "window.lscState(4)")?;
        assert_near(field_f64(&s_sib1, "sib_a_h"), 110.0, 0.5, "sib A grew to 110");
        assert_eq!(field_i32(&s_sib1, "sib_a_count"), a_c0 + 1, "sib A count incremented once");
        assert_eq!(field_i32(&s_sib1, "sib_b_count"), b_c0, "sib B must not fire when only A resized");

        cdp.evaluate(session, "window.lscClick('btn-sib-b')")?;
        let s_sib2 = cdp.evaluate(session, "window.lscState(4)")?;
        assert_near(field_f64(&s_sib2, "sib_b_h"), 110.0, 0.5, "sib B grew to 110");
        assert_eq!(field_i32(&s_sib2, "sib_b_count"), b_c0 + 1, "sib B count incremented once");
        assert_eq!(field_i32(&s_sib2, "sib_a_count"), a_c0 + 1, "sib A must not fire when only B resized");

        // 4a. Attribute removal (`unlisten`) with a queued resize observation:
        // must cancel queued observation and emit zero stale callbacks.
        let count_before_unlisten = field_i32(&s_sib2, "bar_count");
        let r1 = cdp.evaluate(session, "window.lscResizeThenClick('btn-observe', 180)")?;
        assert_eq!(r1, "done", "resize-then-unlisten failed: {r1}");
        let s_unobs1 = cdp.evaluate(session, "window.lscState(6)")?;
        assert_eq!(field_val(&s_unobs1, "observing"), "0", "observing turned off: {s_unobs1}");
        assert_eq!(
            field_i32(&s_unobs1, "bar_count"),
            count_before_unlisten,
            "queued resize before unlisten must not dispatch: {s_unobs1}"
        );
        assert_eq!(field_i32(&s_unobs1, "stale_unobserved"), 0, "stale unobserved: {s_unobs1}");
        // Further resize while unobserved must also emit nothing.
        cdp.evaluate(session, "window.lscMutateBarMinHeight(240)")?;
        let s_unobs2 = cdp.evaluate(session, "window.lscState(6)")?;
        assert_eq!(
            field_i32(&s_unobs2, "bar_count"),
            count_before_unlisten,
            "resize while unobserved must not dispatch: {s_unobs2}"
        );
        assert_eq!(field_i32(&s_unobs2, "stale_unobserved"), 0, "stale unobserved 2: {s_unobs2}");
        // Re-enable observation: must immediately deliver current size (240px).
        cdp.evaluate(session, "window.lscClick('btn-observe')")?;
        let s_reobs = cdp.evaluate(session, "window.lscState(4)")?;
        assert_eq!(field_val(&s_reobs, "observing"), "1", "re-observing: {s_reobs}");
        assert_near(field_f64(&s_reobs, "bar_h"), 240.0, 1.0, "re-observed bar reports current 240px height");

        // 4b. Element removal with a queued resize observation + owner-driven reset:
        // must disconnect/unobserve cleanly and emit zero stale callbacks.
        let count_before_unmount = field_i32(&s_reobs, "bar_count");
        let r2 = cdp.evaluate(session, "window.lscResizeThenClick('btn-mount', 320)")?;
        assert_eq!(r2, "done", "resize-then-unmount failed: {r2}");
        let s_unmounted = cdp.evaluate(session, "window.lscState(6)")?;
        assert_eq!(field_val(&s_unmounted, "mounted"), "0", "bar unmounted: {s_unmounted}");
        assert_near(field_f64(&s_unmounted, "bar_w"), 0.0, 0.001, "owner reset bar_w to 0");
        assert_near(field_f64(&s_unmounted, "bar_h"), 0.0, 0.001, "owner reset bar_h to 0");
        assert_eq!(
            field_i32(&s_unmounted, "bar_count"),
            count_before_unmount,
            "unmount must not dispatch stale callback: {s_unmounted}"
        );
        assert_eq!(field_i32(&s_unmounted, "stale_unmounted"), 0, "stale unmounted: {s_unmounted}");

        // 6. Repeated mount/unmount cycles (3 full cycles): fresh initial measurement
        // on each mount, zero stale callbacks on each unmount.
        for cycle in 2..=4 {
            cdp.evaluate(session, "window.lscClick('btn-mount')")?;
            let s_m = cdp.evaluate(session, "window.lscState(4)")?;
            assert_eq!(field_i32(&s_m, "cycle"), cycle, "cycle {cycle} mounted: {s_m}");
            assert!(field_f64(&s_m, "bar_h") > 30.0, "cycle {cycle} reported live border-box height: {s_m}");
            assert_near(
                field_f64(&s_m, "bar_h"),
                field_f64(&s_m, "dom_bar_h"),
                0.5,
                &format!("cycle {cycle} height matches DOM"),
            );
            let r = cdp.evaluate(
                session,
                &format!("window.lscResizeThenClick('btn-mount', {})", 200 + cycle * 20),
            )?;
            assert_eq!(r, "done", "cycle {cycle} unmount: {r}");
            let s_u = cdp.evaluate(session, "window.lscState(5)")?;
            assert_eq!(field_val(&s_u, "mounted"), "0", "cycle {cycle} unmounted: {s_u}");
            assert_eq!(field_i32(&s_u, "stale_unmounted"), 0, "cycle {cycle} stale callbacks: {s_u}");
            assert_eq!(field_i32(&s_u, "errors"), 0, "cycle {cycle} console errors: {s_u}");
        }

        // Final check: zero console errors, zero invalid records, zero stale callbacks.
        let s_end = cdp.evaluate(session, "window.lscState(4)")?;
        assert_eq!(field_i32(&s_end, "errors"), 0, "final console errors: {s_end}");
        assert_eq!(field_i32(&s_end, "invalid"), 0, "final invalid records: {s_end}");
        assert_eq!(field_i32(&s_end, "stale_unmounted"), 0, "final stale unmounted: {s_end}");
        assert_eq!(field_i32(&s_end, "stale_unobserved"), 0, "final stale unobserved: {s_end}");
        Ok(())
    })
    .unwrap_or_else(|e| panic!("dom_box_size failed: {e}"));
}
