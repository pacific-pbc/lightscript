
// ---------------------------------------------------------------------
// The test driver of tests/dom_membrane.rs (M6 U2). The test puts it
// into a page's module, after the generated code, which keeps the
// membrane through lsc/page's loop and a read (tests/dom_membrane.rs,
// `PAGE_SOURCE`), so it calls the membrane's
// `$domPatch` and `$domTake` as U4's `ui.render` and `ui.listen` will,
// and plays the user with DOM events. `SCENES` (lib/ui/tests/membrane's
// output) is defined just above it, and `globalThis.lscTestMode` names the
// page: "main", "fallback" (no Popover API), "noobserver" (no IntersectionObserver), "novis" (no
// Element.checkVisibility), "noraf" (no requestAnimationFrame), "badgrant", "badany" and
// "badfrom" (`*` or a link source alone), "badplace", "anyhost" (outbound
// links to any host, for a URL a link source's reply held),
// "badname", "nodrag" (a page whose code makes no `ui.Drag`, so carries
// no drag runtime), "selonly" (a field with `selection:` and only
// `on_change:`, so the page carries the caret runtime but listens for no
// input), "untyped" (the user is in the server's draft and has
// typed nothing), "transit" (the root a block only while a transition runs),
// "canary", "painted" (a first paint with declared image paths, under a
// CSP that allows 'self'), "firstfield" (`ui.focusFirstFieldIn` and
// `ui.focusFirstField` on containers the driver makes), or "parts" and "partsother" (text typed into an instance's
// field before mount, and a first list with the paint's print of its
// instances or another's). It writes one
// line per check, `<name>: ok` or `<name>: FAIL <why>`, as hex between
// `lsc-out:` and `:lsc-end` in `#report`, then one line `record <json>` for
// each event record it took from the membrane, in order.
// ---------------------------------------------------------------------
// lsc builds keep only the runtime a page's code reaches, and no
// page's code reaches the U2-era `$domTake` now: lsc/page's `page.next`
// takes a record with `dom.take(place)` (`$pageTake`) and, once its
// model has it, `dom.known()` (`$pageKnown`). This is `$domTake` through
// those two: the oldest live record, as the frozen record `$domTake`
// gave, or null; none once the root failed, where `page.next` takes none.
const lscDomTake = () => {
  while ($domState !== 3 && $mHead !== $mTail) {
    const r = $pageTake($mHead);
    const e = $pageTaken;
    if (e === null) continue;
    $pageKnown();
    return Object.freeze({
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
      // An input record's selection, in UTF-8 bytes of its value as
      // `$pageTake` gives it to lsc/page (-1 for none), and the edit's
      // inputType (the caret design's Q1 and Q5), and whether it was made
      // while the field composed (Q4).
      selStart: r.length > 11 ? Number(r[11]) : -1,
      selEnd: r.length > 11 ? Number(r[12]) : -1,
      selBack: r.length > 11 && r[13] === "true",
      inputType: r.length > 11 ? r[14] : "",
      composing: r.length > 15 && r[15] === "true",
    });
  }
  return null;
};
const lscTestTaken = [];
(async () => {
  const lines = [];
  const check = (name, ok, why) => {
    lines.push(name + ": " + (ok ? "ok" : "FAIL " + (why === undefined ? "" : String(why))));
  };
  const same = (name, got, want) => check(name, got === want, "got " + JSON.stringify(got) + ", want " + JSON.stringify(want));
  // SVG geometry (a path's d, a polygon's points): the refusals' text, and
  // the values that hold a character it may not.
  const GEO_BAD = "holds a character SVG geometry may not";
  const GEO_BAD_D = ["M0 0 url(#g)", "M0 0 (1)", "M0 0 \"1\"", "M0 0 '1'", "M0 0 \\75", "M0 0 /* x */", "M0 0 /", "M0 0 B1 1", "M0 0 #", "M0 0 ;", "M0 0 \u00e9"];
  const GEO_BAD_POINTS = ["0,0 M1,1", "url(#g)", "0,0 (1)", "0,0 \"1\"", "0,0 /* x */", "0,0 \\75", "0,0 #"];
  const GEO_UNIT = "M0 0l8.5e1-3.25,4Z\t\n";
  const GEO_POINTS = "-1.5e2,3.25 +4,5 ";
  // Path links whose fragment is no id, and the refused set with
  // two whose path and query no grant matches.
  const FRAGMENT_NO_ID = ["/app#", "/app?c=x#rows?view=all&kind=bookings", "/app#rows%23one#two", "/app#a b", "/app#a\\b", "/app#7-q", "/app#" + "a".repeat(65)];
  const FRAGMENT_REFUSED = ["/undeclared#top", "/app?c=a.b#top", ...FRAGMENT_NO_ID];
  // Each refusal's whole text: the patch the membrane
  // refused, its op and the reason, so a list refused for another reason
  // than the case's fails. A check whose name is not listed fails too.
  const REFUSALS = new Map([
    ...GEO_BAD_D.map((v) => ["refused: d " + JSON.stringify(v), "the membrane refused patch 0 (attr): d " + GEO_BAD]),
    ...GEO_BAD_POINTS.map((v) => ["refused: points " + JSON.stringify(v) + " on a polygon", "the membrane refused patch 1 (attr): points " + GEO_BAD]),
    ["refused: d over 262144 bytes", "the membrane refused patch 0 (attr): d is longer than 262144 bytes"],
    ["refused: a long d over 262144 bytes", "the membrane refused patch 0 (attr): d is longer than 262144 bytes"],
    ["refused: a long d with a paren at its end", "the membrane refused patch 0 (attr): d " + GEO_BAD],
    ["refused: an empty d", "the membrane refused patch 0 (attr): d is empty; leave the attribute out instead"],
    ["refused: points over 262144 bytes on a polyline", "the membrane refused patch 1 (attr): points is longer than 262144 bytes"],
    ["refused: a svg fill over 1024 bytes", "the membrane refused patch 0 (attr): fill is longer than 1024 bytes"],
    ["refused: points over 1024 bytes on a path", "the membrane refused patch 0 (attr): points is longer than 1024 bytes"],
    ["refused: d over 1024 bytes on a g", "the membrane refused patch 1 (attr): d is longer than 1024 bytes"],
    ["refused: a style over 1024 bytes", "the membrane refused patch 0 (style): style --x \"" + "0".repeat(1025) + "\" is longer than 1024 bytes"],
    ["refused: form action /undeclared", "the membrane refused patch 0 (attr): action \"/undeclared\" is not a path the page declares in data-lsc-form-posts"],
    ["refused: form action /api/x", "the membrane refused patch 0 (attr): action \"/api/x\" is not a path the page declares in data-lsc-form-posts"],
    ["refused: form action /api/send", "the membrane refused patch 0 (attr): action \"/api/send\" is not a path the page declares in data-lsc-form-posts"],
    ["refused: form action https://evil.test/x", "the membrane refused patch 0 (attr): action \"https://evil.test/x\" is not a same-origin path the page declares in data-lsc-form-posts"],
    ["refused: form action //evil.test/x", "the membrane refused patch 0 (attr): action \"//evil.test/x\" is not a same-origin path the page declares in data-lsc-form-posts"],
    ["refused: form action javascript:alert(1)", "the membrane refused patch 0 (attr): action \"javascript:alert(1)\" is not a same-origin path the page declares in data-lsc-form-posts"],
    ["refused: a GET form", "the membrane refused patch 0 (attr): method is a form's, and only post"],
    ["refused: onclick on a div", "the membrane refused patch 0 (attr): onclick: an event is a listen patch, never an attribute"],
    ["refused: ONCLICK on a div", "the membrane refused patch 0 (attr): ONCLICK: an event is a listen patch, never an attribute"],
    ["refused: onmouseover on a div", "the membrane refused patch 0 (attr): onmouseover: an event is a listen patch, never an attribute"],
    ["refused: style on a div", "the membrane refused patch 0 (attr): style is not an attribute lsc/ui allows"],
    ["refused: srcdoc on a div", "the membrane refused patch 0 (attr): srcdoc is not an attribute lsc/ui allows"],
    ["refused: data-lsc-root on a div", "the membrane refused patch 0 (attr): data-lsc-root is not a data- name lsc/ui allows"],
    ["refused: form on a div", "the membrane refused patch 0 (attr): form is a button's, and names an id"],
    ["refused: list on a div", "the membrane refused patch 0 (attr): list is not an attribute lsc/ui allows"],
    ["refused: label on a div", "the membrane refused patch 0 (attr): label is an optgroup's"],
    ["refused: href javascript:alert(1)", "the membrane refused patch 0 (attr): href \"javascript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href JavaScript:alert(1)", "the membrane refused patch 0 (attr): href \"JavaScript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href  javascript:alert(1)", "the membrane refused patch 0 (attr): href \" javascript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href https://evil.test/x", "the membrane refused patch 0 (attr): href \"https://evil.test/x\" names host evil.test, which the page does not declare for outbound links"],
    ["refused: href http://example.com/x", "the membrane refused patch 0 (attr): href \"http://example.com/x\" is not a declared path, an https: URL or #id"],
    ["refused: href https://example.com.evil.test/", "the membrane refused patch 0 (attr): href \"https://example.com.evil.test/\" names host example.com.evil.test, which the page does not declare for outbound links"],
    ["refused: href https://example.com\\@evil.test/", "the membrane refused patch 0 (attr): href \"https://example.com\\@evil.test/\" has no plain host name"],
    ["refused: href /undeclared", "the membrane refused patch 0 (attr): href \"/undeclared\" is not a path the page declares for links"],
    ["refused: href /undeclared#top", "the membrane refused patch 0 (attr): href \"/undeclared#top\" is not a path the page declares for links"],
    ["refused: href /app?c=a.b#top", "the membrane refused patch 0 (attr): href \"/app?c=a.b#top\" is not a path the page declares for links"],
    ...FRAGMENT_NO_ID.map((h) => ["refused: href " + h, "the membrane refused patch 0 (attr): href \"" + h + "\" names no id"]),
    ["refused: href //evil.test/x", "the membrane refused patch 0 (attr): href \"//evil.test/x\" is not a declared path, an https: URL or #id"],
    ["refused: href #bad id", "the membrane refused patch 0 (attr): href \"#bad id\" names no id"],
    ["refused: target \"_top\" on a link", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: target \"_self\" on a link", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: target \"_BLANK\" on a link", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: target \"\" on a link", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: target \"frame\" on a link", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: download \"x.csv\" on a link", "the membrane refused patch 0 (attr): download is a link's, with no value"],
    ["refused: download \"../x\" on a link", "the membrane refused patch 0 (attr): download is a link's, with no value"],
    ["refused: target on a div", "the membrane refused patch 0 (attr): target is a link's, and only _blank"],
    ["refused: download on a div", "the membrane refused patch 0 (attr): download is a link's, with no value"],
    ["refused: rel on a new-tab link", "the membrane refused patch 1 (attr): rel is not an attribute lsc/ui allows"],
    ["refused: src /secret/x.png", "the membrane refused patch 0 (attr): src \"/secret/x.png\" is not a path the page declares for reads or images"],
    ["refused: src /img/../secret/x.png", "the membrane refused patch 0 (attr): src \"/img/../secret/x.png\" is not a path the page declares for reads or images"],
    ["refused: src https://other.test/a.png", "the membrane refused patch 0 (attr): src \"https://other.test/a.png\" is not a data:image/ URL or a declared path"],
    ["refused: src //other.test/a.png", "the membrane refused patch 0 (attr): src \"//other.test/a.png\" is not a data:image/ URL or a declared path"],
    ["refused: src blob:http://127.0.0.1/x", "the membrane refused patch 0 (attr): src \"blob:http://127.0.0.1/x\" is not a data:image/ URL or a declared path"],
    ["refused: src javascript:alert(1)", "the membrane refused patch 0 (attr): src \"javascript:alert(1)\" is not a data:image/ URL or a declared path"],
    ["refused: src data:text/html,x", "the membrane refused patch 0 (attr): src is a data: URL that is not a plain data:image/ URL"],
    ["refused: src data:image/svg+xml,<svg onload=alert(1)>", "the membrane refused patch 0 (attr): src is a data: URL that is not a plain data:image/ URL"],
    ["refused: srcset", "the membrane refused patch 0 (attr): srcset is not an attribute lsc/ui allows"],
    ["refused: name on an img", "the membrane refused patch 0 (attr): name is only for a control"],
    ["refused: an id with a space", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 0-q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 07-q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7-", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7-9q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7--q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7_q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7.q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7:q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id -q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id _7-q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7-8-q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7-q r", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 12345678901234567890-q", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: id 7-qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq", "the membrane refused patch 0 (attr): id is not a letter then up to 63 letters, digits, _ or -"],
    ["refused: for 07-q", "the membrane refused patch 0 (attr): for is a label's, and names an id"],
    ["refused: aria-describedby hint 7-", "the membrane refused patch 0 (attr): aria-describedby must name ids"],
    ["refused: href #7-8-q", "the membrane refused patch 0 (attr): href \"#7-8-q\" names no id"],
    ["refused: popovertarget 0-menu", "the membrane refused patch 0 (attr): popovertarget is a button's, and names an id"],
    ["refused: anchor 7_q", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b middle 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b middle 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 65\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 65\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b  end 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b  end 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 04\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 04\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 4 x\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 4 x\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b End 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b End 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end -1\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end -1\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 4.5\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 4.5\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \" b end 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \" b end 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 4 \"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 4 \"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 4 top 300\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 4 top 300\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: anchor \"b end 4 top 300 open\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: popupof \"b end 4 top 300 open\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 top 5001\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 top 04\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 top 300 x\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 top 300 open x\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 top x\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: hintfor \"b end 4 up 300\"", "the membrane refused patch 0 (attr): hintfor must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen"],
    ["refused: a drag with a bad spec", "the membrane refused patch 0 (listen): a drag's spec \"x\" is not an axis, a threshold, an at and 2 to 8 snaps, as ui.drag writes it"],
    ["refused: a drag with one snap", "the membrane refused patch 0 (listen): a drag's spec \"y 8 0 0px\" is not an axis, a threshold, an at and 2 to 8 snaps, as ui.drag writes it"],
    ["refused: a drag on an img", "the membrane refused patch 0 (listen): a drag is only on a div, section, aside, article or li"],
    ["refused: lsc-snap-9", "the membrane refused patch 0 (listen): lsc-snap-9 is not a snap of ui.drag"],
    ["refused: a snap with a value", "the membrane refused patch 0 (listen): lsc-snap-0 is not a snap of ui.drag"],
    ["refused: style --lsc-drag", "the membrane refused patch 0 (style): style --lsc-drag is the membrane's, which writes it for a ui.drag"],
    ["refused: style --lsc-drag-progress", "the membrane refused patch 0 (style): style --lsc-drag-progress is the membrane's, which writes it for a ui.drag"],
    ["refused: a switch that is no button", "the membrane refused patch 0 (attr): a switch is a button"],
    ["refused: style url(/img/ok.png)", "the membrane refused patch 0 (style): style --x \"url(/img/ok.png)\" calls `url(`, which is not an allowed function"],
    ["refused: svg fill url(/img/ok.png)", "the membrane refused patch 0 (attr): fill calls `url(`, which is not an allowed function"],
    ["refused: style URL(/img/ok.png)", "the membrane refused patch 0 (style): style --x \"URL(/img/ok.png)\" calls `URL(`, which is not an allowed function"],
    ["refused: svg fill URL(/img/ok.png)", "the membrane refused patch 0 (attr): fill calls `URL(`, which is not an allowed function"],
    ["refused: style \\75 rl(/img/ok.png)", "the membrane refused patch 0 (style): style --x \"\\75 rl(/img/ok.png)\" holds a backslash, a CSS escape"],
    ["refused: svg fill \\75 rl(/img/ok.png)", "the membrane refused patch 0 (attr): fill holds a backslash, a CSS escape"],
    ["refused: style image-set(1x)", "the membrane refused patch 0 (style): style --x \"image-set(1x)\" calls `image-set(`, which is not an allowed function"],
    ["refused: svg fill image-set(1x)", "the membrane refused patch 0 (attr): fill calls `image-set(`, which is not an allowed function"],
    ["refused: style u\\72l(/x)", "the membrane refused patch 0 (style): style --x \"u\\72l(/x)\" holds a backslash, a CSS escape"],
    ["refused: svg fill u\\72l(/x)", "the membrane refused patch 0 (attr): fill holds a backslash, a CSS escape"],
    ["refused: style var(--a) /* x */", "the membrane refused patch 0 (style): style --x \"var(--a) /* x */\" holds a comment"],
    ["refused: svg fill var(--a) /* x */", "the membrane refused patch 0 (attr): fill holds a comment"],
    ["refused: style \"x\"", "the membrane refused patch 0 (style): style --x \"\"x\"\" holds a quote"],
    ["refused: svg fill \"x\"", "the membrane refused patch 0 (attr): fill holds a quote"],
    ["refused: a style property off the list", "the membrane refused patch 0 (style): style position is not a property lsc/ui allows"],
    ["refused: style transition", "the membrane refused patch 0 (style): style transition is not a property lsc/ui allows"],
    ["refused: style transition-property", "the membrane refused patch 0 (style): style transition-property is not a property lsc/ui allows"],
    ["refused: opacity on the svg itself, as a style", "the membrane refused patch 0 (style): style opacity is not a property lsc/ui allows"],
    ["refused: style object-fit \"fill contain\"", "the membrane refused patch 0 (style): style object-fit \"fill contain\" is fill, contain, cover, none, scale-down, a CSS global keyword or var(--...)"],
    ["refused: style object-fit \"10px\"", "the membrane refused patch 0 (style): style object-fit \"10px\" is fill, contain, cover, none, scale-down, a CSS global keyword or var(--...)"],
    ["refused: style object-fit \"FILL\"", "the membrane refused patch 0 (style): style object-fit \"FILL\" is fill, contain, cover, none, scale-down, a CSS global keyword or var(--...)"],
    ["refused: style object-position \"10px 20px 30px\"", "the membrane refused patch 0 (style): style object-position \"10px 20px 30px\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)"],
    ["refused: style object-position \"left 10px center\"", "the membrane refused patch 0 (style): style object-position \"left 10px center\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)"],
    ["refused: style object-position \"center top 10px\"", "the membrane refused patch 0 (style): style object-position \"center top 10px\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)"],
    ["refused: style object-position \"top 20%\"", "the membrane refused patch 0 (style): style object-position \"top 20%\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)"],
    ["refused: style object-position \"20% left\"", "the membrane refused patch 0 (style): style object-position \"20% left\" is not a valid CSS position (keywords left, center, right, top, bottom, lengths or percentages)"],
    ["refused: a style inside an svg", "the membrane refused patch 0 (style): an svg element takes no style"],
    ["refused: an svg href", "the membrane refused patch 0 (attr): href is not an SVG attribute lsc/ui allows"],
    ["refused: an svg xlink:href", "the membrane refused patch 0 (attr): xlink:href is not an SVG attribute lsc/ui allows"],
    ["refused: transform on the svg itself", "the membrane refused patch 0 (attr): transform cannot be on the svg itself"],
    ["refused: opacity on the svg itself", "the membrane refused patch 0 (attr): opacity cannot be on the svg itself"],
    ["refused: fill-opacity on the svg itself", "the membrane refused patch 0 (attr): fill-opacity cannot be on the svg itself"],
    ["refused: stroke-opacity on the svg itself", "the membrane refused patch 0 (attr): stroke-opacity cannot be on the svg itself"],
    ["refused: an svg width of 9e9", "the membrane refused patch 0 (attr): an svg's width is a whole number from 0 to 16384"],
    ["refused: an svg width of 16385", "the membrane refused patch 0 (attr): an svg's width is a whole number from 0 to 16384"],
    ["refused: an svg width of 100%", "the membrane refused patch 0 (attr): an svg's width is a whole number from 0 to 16384"],
    ["refused: an svg width of 2000px", "the membrane refused patch 0 (attr): an svg's width is a whole number from 0 to 16384"],
    ["refused: an svg width of 1.5", "the membrane refused patch 0 (attr): an svg's width is a whole number from 0 to 16384"],
    ["refused: loading that is no keyword", "the membrane refused patch 0 (attr): loading is lazy or eager"],
    ["refused: colspan \"0\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \"1001\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \"1e2\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \"+3\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \" 2\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \"02\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: colspan \"２\"", "the membrane refused patch 1 (attr): colspan is out of range"],
    ["refused: scope on a td", "the membrane refused patch 1 (attr): scope is only for a header cell"],
    ["refused: start on a div", "the membrane refused patch 0 (attr): start is only for an ordered list"],
    ["refused: start on an li", "the membrane refused patch 1 (attr): start is only for an ordered list"],
    ...["", "1.5", "1e2", "+3", " 2", "02", "-0", "-", "1000001", "-1000001", "\uff12"].map((v) => ["refused: start " + JSON.stringify(v), "the membrane refused patch 1 (attr): start is out of range"]),
    ["refused: <script>", "the membrane refused patch 0 (create): makes <script>, which is not an element lsc/ui allows"],
    ["refused: <iframe>", "the membrane refused patch 0 (create): makes <iframe>, which is not an element lsc/ui allows"],
    ["refused: <object>", "the membrane refused patch 0 (create): makes <object>, which is not an element lsc/ui allows"],
    ["refused: <embed>", "the membrane refused patch 0 (create): makes <embed>, which is not an element lsc/ui allows"],
    ["refused: <base>", "the membrane refused patch 0 (create): makes <base>, which is not an element lsc/ui allows"],
    ["refused: <meta>", "the membrane refused patch 0 (create): makes <meta>, which is not an element lsc/ui allows"],
    ["refused: <link>", "the membrane refused patch 0 (create): makes <link>, which is not an element lsc/ui allows"],
    ["refused: <style>", "the membrane refused patch 0 (create): makes <style>, which is not an element lsc/ui allows"],
    ["refused: <template>", "the membrane refused patch 0 (create): makes <template>, which is not an element lsc/ui allows"],
    ["refused: <picture>", "the membrane refused patch 0 (create): makes <picture>, which is not an element lsc/ui allows"],
    ["refused: <source>", "the membrane refused patch 0 (create): makes <source>, which is not an element lsc/ui allows"],
    ["refused: <video>", "the membrane refused patch 0 (create): makes <video>, which is not an element lsc/ui allows"],
    ["refused: <audio>", "the membrane refused patch 0 (create): makes <audio>, which is not an element lsc/ui allows"],
    ["refused: <canvas>", "the membrane refused patch 0 (create): makes <canvas>, which is not an element lsc/ui allows"],
    ["refused: <use>", "the membrane refused patch 0 (create): makes <use>, which is not an element lsc/ui allows"],
    ["refused: <image>", "the membrane refused patch 0 (create): makes <image>, which is not an element lsc/ui allows"],
    ["refused: <foreignObject>", "the membrane refused patch 0 (create): makes <foreignObject>, which is not an element lsc/ui allows"],
    ["refused: <animate>", "the membrane refused patch 0 (create): makes <animate>, which is not an element lsc/ui allows"],
    ["refused: <set>", "the membrane refused patch 0 (create): makes <set>, which is not an element lsc/ui allows"],
    ["refused: <math>", "the membrane refused patch 0 (create): makes <math>, which is not an element lsc/ui allows"],
    ["refused: an event lsc/ui does not deliver", "the membrane refused patch 0 (listen): mouseover is not an event lsc/ui delivers"],
    ["refused: a click listener with a value", "the membrane refused patch 0 (listen): only a keydown, paste, animationend, copy, drag or visible listener takes a value"],
    ["refused: a paste listener on a div", "the membrane refused patch 0 (listen): on paste is only for an input or a textarea"],
    ["refused: a paste listener with a value that is no consume", "the membrane refused patch 1 (listen): a paste listener's value is empty, consume or accept:url, accept:files, accept:url,files"],
    ["refused: a paste listener accepting nothing it knows", "the membrane refused patch 1 (listen): a paste listener's value is empty, consume or accept:url, accept:files, accept:url,files"],
    ["refused: readonly on a div", "the membrane refused patch 0 (attr): readonly is only for an input or a textarea"],
    ["refused: readonly with a value", "the membrane refused patch 0 (attr): readonly takes no value"],
    ["refused: indeterminate on a div", "the membrane refused patch 0 (indeterminate): indeterminate is only for a checkbox"],
    ["refused: indeterminate with a value of yes", "the membrane refused patch 0 (indeterminate): indeterminate is true or false"],
    ["refused: a page binding that consumes", "the membrane refused patch 0 (listen): key \"Page+Consume+Escape\" is not a key binding"],
    ["refused: a page binding written twice", "the membrane refused patch 0 (listen): key \"Page+Page+j\" is not a key binding"],
    ["refused: a page binding with Shift and a punctuation key", "the membrane refused patch 0 (listen): key \"Page+Shift+[\" is not a key binding"],
    ["refused: a key binding that is no key", "the membrane refused patch 0 (listen): key \"Mod+Mod+k\" is not a key binding"],
    ["refused: the key binding \"Shift+[\"", "the membrane refused patch 0 (listen): key \"Shift+[\" is not a key binding"],
    ["refused: the key binding \"Mod+Shift+/\"", "the membrane refused patch 0 (listen): key \"Mod+Shift+/\" is not a key binding"],
    ["refused: the key binding \"Shift++\"", "the membrane refused patch 0 (listen): key \"Shift++\" is not a key binding"],
    ["refused: the key binding \"++\"", "the membrane refused patch 0 (listen): key \"++\" is not a key binding"],
    ["refused: the key binding \"a+\"", "the membrane refused patch 0 (listen): key \"a+\" is not a key binding"],
    ["refused: the key binding \"Ctrl+\"", "the membrane refused patch 0 (listen): key \"Ctrl+\" is not a key binding"],
    ["refused: the key binding \"[[\"", "the membrane refused patch 0 (listen): key \"[[\" is not a key binding"],
    ["refused: showPopover on no popover", "the membrane refused patch 0 (showPopover): showPopover is a popover's: set popover first"],
    ["refused: showModal on no dialog", "the membrane refused patch 0 (showModal): showModal is a dialog's"],
    ["refused: a patch on the root", "the membrane refused patch 0 (attr): applies to the root"],
    ["refused: removing the root", "the membrane refused patch 0 (remove): removes the root"],
    ["refused: a text node in an svg", "the membrane refused patch 1 (insert): an svg holds only path, g, circle, ellipse, rect, line, polyline and polygon"],
    ["refused: an id out of range", "the membrane refused patch 0 (attr): has an id that is not a whole number from 0 to 2147483647"],
    ["refused: an id that is not a number", "the membrane refused patch 0 (attr): has an id that is not a whole number from 0 to 2147483647"],
    ["refused: a node that is gone", "the membrane refused patch 0 (attr): names no mounted node"],
    ["refused: an op the membrane does not know", "the membrane refused patch 0 (eval): is no patch the membrane knows"],
    ["refused: clearing REL, which the browser reads as rel", "the membrane refused patch 0 (clear): clears REL: an HTML attribute's name is lowercase"],
    ["refused: clearing ID", "the membrane refused patch 0 (clear): clears ID: an HTML attribute's name is lowercase"],
    ["refused: a node into itself", "the membrane refused patch 0 (insert): puts a node into itself"],
    ["refused: a node into one inside it", "the membrane refused patch 0 (move): puts a node into itself"],
    ["refused: a node before one in another parent", "the membrane refused patch 0 (move): puts a node before one that is not in the same parent"],
    ["refused: a node into one the list removed", "the membrane refused patch 2 (insert): puts a node into no element"],
    ["refused: an id below a node the list moved, as if it were free", "the membrane refused patch 1 (create): takes an id that is in use"],
    ["refused: a whole list, when its last patch is refused", "the membrane refused patch 2 (attr): onclick: an event is a listen patch, never an attribute"],
    ["refused: a dialog that is not in the view, opened", "the membrane refused patch 1 (showModal): opens a layer that is not in the view"],
    ["refused: a popover that is not in the view, opened", "the membrane refused patch 2 (showPopover): opens a layer that is not in the view"],
    ["refused: showPopover on a dialog", "the membrane refused patch 0 (showPopover): showPopover is not a dialog's: a dialog opens with showModal"],
    ["invalid keyboard hint refused \"\"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["invalid keyboard hint refused \"EMAIL\"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["invalid keyboard hint refused \" email\"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["invalid keyboard hint refused \"email \"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["invalid keyboard hint refused \"email tel\"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["invalid keyboard hint refused \"javascript:alert(1)\"", "the membrane refused patch 0 (attr): inputmode is none, text, decimal, numeric, tel, search, email or url"],
    ["unsupported type still refused password", "the membrane refused patch 0 (attr): an input's type is text, email, search, url, tel, time, number, date, month, datetime-local, color, checkbox or radio"],
    ["unsupported type still refused file", "the membrane refused patch 0 (attr): an input's type is text, email, search, url, tel, time, number, date, month, datetime-local, color, checkbox or radio"],
    ["email keeps credential autofill refused", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused cc-number", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused billing cc-csc", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused current-password", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused new-password", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused username webauthn", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused section-a shipping cc-exp", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused card-number", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused email email", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused shipping", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused home name", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["autofill refused Email", "the membrane refused patch 0 (attr): autocomplete is not an autofill value of the HTML standard, or asks for a card, a password, a one-time code or a passkey"],
    ["a bound written as no value is refused", "the membrane refused patch 0 (attr): min is an input's bound, written as its value is"],
    ["an empty pattern is refused", "the membrane refused patch 0 (attr): pattern is an input's, 1 to 1024 long"],
    ["form on a non-button is refused", "the membrane refused patch 0 (attr): form is a button's, and names an id"],
    ["a button's form must name an id", "the membrane refused patch 0 (attr): form is a button's, and names an id"],
    ["a button's name must be a field name", "the membrane refused patch 0 (attr): name is not 1 to 128 of letters, digits, _ . : -"],
    ["required on a button is still refused", "the membrane refused patch 0 (attr): required is only for a control"],
    ["autocomplete on a button is still refused", "the membrane refused patch 0 (attr): autocomplete is only for a control"],
    ["a form's autocomplete is on or off", "the membrane refused patch 0 (attr): a form's autocomplete is on or off"],
    ["a form's autocomplete takes no token list", "the membrane refused patch 0 (attr): a form's autocomplete is on or off"],
    ["required on a form is still refused", "the membrane refused patch 0 (attr): required is only for a control"],
    ["novalidate takes no value", "the membrane refused patch 0 (attr): novalidate takes no value"],
    ["novalidate on a button is refused", "the membrane refused patch 0 (attr): novalidate is only for a form"],
    ["a form's name must be a field name", "the membrane refused patch 0 (attr): name is not 1 to 128 of letters, digits, _ . : -"],
    ["the value op on a button is still refused", "the membrane refused patch 0 (value): value is a control's"],
    ["a long pattern is refused", "the membrane refused patch 0 (attr): pattern is an input's, 1 to 1024 long"],
    ["an enter key hint outside the list is refused", "the membrane refused patch 0 (attr): enterkeyhint is enter, done, go, next, previous, search or send"],
  ]);
  // Every row must be used by a check, or the table goes stale unseen:
  // checked once, at the end.
  const usedRefusals = new Set();
  const refusedAs = (name, got) => {
    usedRefusals.add(name);
    const want = REFUSALS.get(name);
    if (want === undefined) check(name, false, "no refusal is listed for this check; got " + JSON.stringify(got));
    else same(name, got, want);
  };
  const hostObjects = [];
  const asPatches = (list) =>
    list.map(([op, id, parent, before, name, value]) => Object.freeze({ __proto__: null, op, id, parent, before, name, value }));
  const patch = (list) => {
    const r = $domPatch(Array.isArray(list) ? asPatches(list) : list);
    if (r !== null && typeof r !== "string") hostObjects.push("$domPatch gave a " + typeof r);
    return r;
  };
  const take = () => {
    const r = lscDomTake();
    if (r === null) return null;
    if (typeof r !== "object" || Object.getPrototypeOf(r) !== null || !Object.isFrozen(r)) {
      hostObjects.push("a record that is not a frozen plain record");
    }
    for (const k of Object.keys(r)) {
      const t = typeof r[k];
      if (t !== "string" && t !== "number" && t !== "boolean") hostObjects.push("record field " + k + " is a " + t);
    }
    lscTestTaken.push(JSON.stringify(r));
    return r;
  };
  const takeAll = () => {
    const all = [];
    for (let r = take(); r !== null; r = take()) all.push(r);
    return all;
  };
  const tick = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const until = async (ok) => {
    for (let i = 0; i < 400 && !ok(); i++) await tick(10);
    return ok();
  };
  // The page runs on virtual time, whose clock stands still while a fetch is pending: an image's
  // load, decode and fetch answer on other threads that virtual time does not
  // wait for, so a wait made of `setTimeout` ticks can end before they answer.
  // The image waits below take each step from `/pause`, which the server holds
  // for 20 ms of the real clock and virtual time waits for.
  const pause = () => fetch("/pause").then((a) => a.text());
  const untilReal = async (ok) => {
    for (let i = 0; i < 500 && !ok(); i++) await pause();
    return ok();
  };
  const quietReal = async (steps) => {
    for (let i = 0; i < steps; i++) await pause();
  };
  const R = SCENES.renders;
  const root = document.getElementById("app");
  const byId = (id) => document.getElementById("lsc-app-" + id);
  // The membrane id of the element whose `attr` patch in `list` sets
  // `name` to `value`, or of the first `create` of tag `value` when `name`
  // is "create".
  const idOf = (list, name, value) => {
    for (const [op, id, , , n, v] of list) {
      if (name === "create" ? op === "create" && n === value : op === "attr" && n === name && v === value) return id;
    }
    throw new Error("no " + name + "=" + value + " in the list");
  };
  const mode = globalThis.lscTestMode;
  // Each default the membrane prevented or not, then stop navigation: a
  // link's click and a submit, but not a checkbox's click, whose change
  // a prevented click would undo.
  const prevented = [];
  for (const t of ["click", "submit", "keydown"]) {
    document.addEventListener(t, (e) => {
      prevented.push(t + ":" + e.defaultPrevented);
      if (t === "submit" || (t === "click" && e.target.closest("a") !== null)) e.preventDefault();
    });
  }
  const lastPrevented = () => prevented[prevented.length - 1];

  if (mode === "canary") {
    // The page's own script broke the policy: the recorder must see it.
    const recorded = () => document.getElementById("violations").textContent;
    check("the recorder sees a violation", await untilReal(() => recorded().includes("img-src")), recorded());
    return lines;
  }
  if (mode === "anyhost") {
    // `data-lsc-outbound="example.com *"` and `data-lsc-outbound-from=
    // "/api/links/*"`: a link to a host the page does not name
    // keeps a URL only if a `net.get` reply from a link source held it
    // whole; else it has no href, and a `broken` record says so, without
    // the URL. (An image's `broken` record may come at any time here.)
    same("mount applies", patch(R.mount), null);
    const linkId = idOf(R.mount, "href", "/app?c=c");
    const a = root.querySelector('a[href="' + location.origin + '/app?c=c"]');
    const hrefRecords = () => takeAll().filter((r) => r.type === "broken" && r.value.startsWith("href to "));
    const held = (name, url) => {
      const got = patch([["attr", linkId, 0, 0, "href", url]]);
      const r = hrefRecords();
      check("held: " + name, got === null && a.getAttribute("href") === url && r.length === 0, got + " " + a.getAttribute("href") + " " + JSON.stringify(r));
    };
    const unheld = (name, url) => {
      const got = patch([["attr", linkId, 0, 0, "href", url]]);
      const r = hrefRecords();
      const why = r.length === 1 ? r[0].value : "";
      check(
        "not held: " + name,
        got === null && !a.hasAttribute("href") && why === "href to " + new URL(url).host + ": no data-lsc-outbound-from reply held its URL",
        got + " " + a.getAttribute("href") + " " + JSON.stringify(r)
      );
    };
    const reply = (body, path, status) => $pageReply(new Response(body, { status: status || 200 }), "net.get", path || "/api/links/a");
    held("a named host takes any URL", "https://example.com/typed?q=anything");
    unheld("a URL no reply held", "https://elsewhere.test/a?x=1&y=2");
    const body = '{"u":"https:\\/\\/elsewhere.test\\/a?x=1\\u0026y=2","t":"see https://two.test/p. or (https://three.test/q))\\nhttps://four.test/r\\u0022s"}';
    same("a link source's reply is read", await reply(body), body);
    held("a URL in JSON, with \\/ and \\u0026", "https://elsewhere.test/a?x=1&y=2");
    held("a URL in prose", "https://two.test/p");
    held("as written, with prose's full stop", "https://two.test/p.");
    held("less one of two closing parentheses", "https://three.test/q)");
    held("less both", "https://three.test/q");
    held("a URL that \\u0022 ends", "https://four.test/r");
    unheld("a URL a reply held, with text added", "https://two.test/p?typed");
    unheld("the start of a URL a reply held", "https://elsewhere.test/a");
    unheld("a URL a reply held, in another case", "https://TWO.test/p");
    await reply("https://five.test/", "/api/other");
    unheld("a URL only another path's reply held", "https://five.test/");
    await $pageReply(new Response("https://six.test/"), "net.post", "/api/links/a");
    unheld("a URL only a post's reply held", "https://six.test/");
    const failed = await reply("https://seven.test/", undefined, 404);
    check("a failed reply gives an error", typeof failed !== "string", failed);
    unheld("a URL only a failed reply held", "https://seven.test/");
    await reply("https://cap.test/x....");
    held("less three of prose's ends", "https://cap.test/x.");
    unheld("but not four", "https://cap.test/x");
    const edge = "https://edge.test/" + "a".repeat(2030);
    const over = "https://over.test/" + "c".repeat(2031);
    await reply(edge + " " + edge + "b " + over);
    held("a URL 2048 long", edge);
    unheld("a URL 2049 long", edge + "b");
    unheld("nor the start of one", over.slice(0, 2048));
    // One URL many times in one reply takes one place.
    await reply("https://keep.test/");
    await reply("https://rep.test/ ".repeat(3000));
    held("a URL a reply repeated did not push out", "https://keep.test/");
    let many = "";
    for (let i = 0; i < 2048; i++) many += "https://n" + i + ".test/ ";
    await reply(many);
    held("the oldest of 2048 newer URLs", "https://n0.test/");
    held("the newest of them", "https://n2047.test/");
    unheld("a URL 2048 newer ones pushed out", "https://elsewhere.test/a?x=1&y=2");
    // The ring holds exactly 2048: of two URLs one reply held, 2047 newer
    // sightings push out the first and keep the second.
    const newer = (name) => {
      let text = "";
      for (let i = 0; i < 2047; i++) text += "https://" + name + i + ".test/ ";
      return reply(text);
    };
    await reply("https://g1.test/ https://g2.test/");
    await newer("m");
    unheld("the first of two, 2048 sightings on", "https://g1.test/");
    held("the second", "https://g2.test/");
    // A link written sees its URL again: f, the oldest of 2048 when it is
    // written, stays held through 2047 more.
    await reply("https://f.test/");
    await newer("j");
    held("a link source's URL, the oldest", "https://f.test/");
    await newer("k");
    held("a link written stays held", "https://f.test/");
    check("no op returns a host object", hostObjects.length === 0, hostObjects.join("; "));
    return lines;
  }
  if (mode === "badgrant" || mode === "badany" || mode === "badfrom" || mode === "badplace" || mode === "badname") {
    // A grant that is not canonical, `*` without a link source or one
    // without `*`, a root inside a form, or a page name with the
    // root's prefix.
    same("a page that grants badly runs nothing", patch(R.mount), "the page granted no root");
    same("its script is marked failed", document.querySelector('script[type="module"]').getAttribute("data-lsc-host"), "failed");
    same("and the root keeps the server's first paint", root.querySelector("textarea") !== null, true);
    return lines;
  }
  if (mode === "transit") {
    // The page turns the root to `display: contents` with a minute's
    // transition, a block for its first half: `main` takes the root, and
    // the first list, once the root's transitions stop, sees `contents`.
    same("main took the root while its transition shows a block", getComputedStyle(root).display, "block");
    const got = patch(R.mount);
    check("the first list is refused once the root's transitions stop", typeof got === "string" && got.includes("display is contents"), got);
    same("and the root keeps the server's first paint", root.querySelector("textarea") !== null, true);
    return lines;
  }
  if (mode === "parts" || mode === "partsother") {
    // Text typed into an instance's field in the first paint moves into
    // the new field of the same id only when the first list gives the
    // paint's print of its instances: in `partsother` another component
    // holds mount 1, and its field gets none.
    const note = byId("1-note");
    same("the paint holds the instance's field, typed into", note !== null && note.value, "typed in a part");
    const comment = root.firstChild;
    check(
      "and starts with the print of its instances",
      comment !== null && comment.nodeType === 8 && comment.data.startsWith("lsc-parts ") && comment.data.length === 26,
      comment && comment.nodeName
    );
    const bad = patch([["parts", 0, 0, 0, "", "not hex"]]);
    check("a print that is not 16 hex digits is refused", typeof bad === "string" && bad.includes("16 hex digits"), bad);
    // A print is the first list's first patch, on the root, with only a
    // value (lib/ui/diff.lsc); the membrane refuses one anywhere else.
    const print = "0123456789abcdef";
    for (const [how, p] of [
      ["on a node", ["parts", 1, 0, 0, "", print]],
      ["with a parent", ["parts", 0, 1, 0, "", print]],
      ["with a before", ["parts", 0, 0, 1, "", print]],
      ["with a name", ["parts", 0, 0, 0, "x", print]],
    ]) {
      const got = patch([p]);
      check("a print " + how + " is refused", typeof got === "string" && got.includes("patch 0 (parts): gives a print with an id, parent, before or name"), got);
    }
    const late = patch([["createText", 900, 0, 0, "", "x"], ["parts", 0, 0, 0, "", print]]);
    check("a print after another patch is refused", typeof late === "string" && late.includes("patch 1 (parts): gives a print where only the page's first list may, as its first patch"), late);
    same("and changes nothing", byId("1-note") === note && note.isConnected, true);
    const first = R[mode === "parts" ? "parts-mount" : "parts-other"];
    same("the first list applies", patch(first), null);
    const after = byId("1-note");
    check("in a new field", after !== null && after !== note, after && after.outerHTML);
    if (mode === "parts") same("the same instance's field keeps the text", after.value, "typed in a part");
    else same("another component's field of the same id gets none of it", after.value, "");
    same("the app's own draft keeps its text either way", byId("draft").value, "typed before mount");
    const carried = takeAll().filter((r) => r.type === "input" && r.value === "typed in a part").length;
    same(mode === "parts" ? "the moved text waits as an input record" : "and no record carries it", carried, mode === "parts" ? 1 : 0);
    const again = patch([["parts", 0, 0, 0, "", print]]);
    check("a print once mounted is refused", typeof again === "string" && again.includes("only the page's first list"), again);
    // `dom.reset()` forgets what the membrane mounted, not that a list did:
    // the next list mounts afresh with no print, as `ui.remount`'s does.
    $pageReset();
    const reprint = patch(first);
    check("a print after a reset is refused", typeof reprint === "string" && reprint.includes("patch 0 (parts): gives a print where only the page's first list may"), reprint);
    same("a list with no print mounts again after it", patch(first.slice(1)), null);
    check("no op returns a host object", hostObjects.length === 0, hostObjects.join("; "));
    return lines;
  }
  if (mode === "painted") {
    // The server's first paint wrote each declared image path as its `src`
    // (`ui.html`), and the page's CSP allows 'self': the paint shows the
    // first image before any script, and mounts while the second, which the
    // server answers late, still loads. The mounted page shows both at the
    // same paths, not from `blob:` URLs, with no broken record. A third,
    // which the server answers 404, failed in the paint: the mounted page
    // loads it through `fetch`, not natively again, and it is one broken
    // record. tests/dom_membrane.rs checks that the server was asked for
    // the first two once each, and for the third two or three times (the
    // paint's one or two, then one `fetch`).
    // Waits on the image's own events, not timers: Chrome's virtual time
    // stands still while a request is pending.
    const settled = (img) =>
      new Promise((done) => {
        if (img.complete) done();
        img.addEventListener("load", done);
        img.addEventListener("error", done);
      });
    const at = (alt) => root.querySelector('img[alt="' + alt + '"]');
    const paint = { painted: at("painted"), slow: at("slow"), missing: at("missing") };
    same("the paint writes the declared path", paint.painted && paint.painted.getAttribute("src"), "/img/painted.png");
    same("and the late one's", paint.slow && paint.slow.getAttribute("src"), "/img/slow.png");
    same("and the missing one's", paint.missing && paint.missing.getAttribute("src"), "/img/missing.png");
    await settled(paint.painted);
    await settled(paint.missing);
    check("the paint shows the image before mount", paint.painted.naturalWidth > 0, paint.painted.naturalWidth);
    check("the paint's missing image failed before mount", paint.missing.complete && paint.missing.naturalWidth === 0);
    check("the late image still loads as the page mounts", !paint.slow.complete);
    same("mount applies", patch(R["painted-mount"]), null);
    // The path the paint could not show goes through `fetch`: mount gives
    // its new image no native `src` (a noted path would have it at once),
    // and its 404 is one broken record.
    const missing = at("missing");
    check("missing: mount makes a new image", missing !== null && missing !== paint.missing);
    check("missing: with no native src, as its fetch runs", !missing.hasAttribute("src"), missing.getAttribute("src"));
    const broken = [];
    await untilReal(() => {
      for (const r of takeAll()) if (r.type === "broken") broken.push(r);
      return broken.length > 0;
    });
    check(
      "missing: one broken record, and no src",
      broken.length === 1 && broken[0].value.includes("/img/missing.png") && broken[0].value.includes("404") && !missing.hasAttribute("src"),
      JSON.stringify(broken) + " " + missing.getAttribute("src")
    );
    for (const alt of ["painted", "slow"]) {
      const img = at(alt);
      check(alt + ": mount makes a new image", img !== null && img !== paint[alt]);
      same(alt + ": at the paint's path, not a blob: URL", img.getAttribute("src"), new URL("/img/" + alt + ".png", document.URL).href);
      await settled(img);
      check(alt + ": it shows", img.naturalWidth > 0, img.naturalWidth);
    }
    await tick(100);
    await quietReal(5);
    same("no other image is a broken record", takeAll().filter((r) => r.type === "broken").length, 0);
    // The app moves the painted image to another path, and an `error` for
    // its old native load comes late: the image loads the new path through
    // `fetch`, never the old one again (tests/dom_membrane.rs counts
    // `/img/painted.png` once).
    const shown = at("painted");
    same("a painted image moves to another path", patch([["attr", idOf(R["painted-mount"], "alt", "painted"), 0, 0, "src", "/img/ok.png"]]), null);
    shown.dispatchEvent(new Event("error"));
    await untilReal(() => (shown.getAttribute("src") || "").startsWith("blob:") && shown.complete);
    check("it shows the new path from a blob: URL", (shown.getAttribute("src") || "").startsWith("blob:") && shown.naturalWidth > 0, shown.getAttribute("src"));
    same("and no broken record", takeAll().filter((r) => r.type === "broken").length, 0);
    // The app removes the other painted image's `src`, and an `error` for
    // its old native load comes late: the image stays empty, and the
    // membrane fetches nothing for it (tests/dom_membrane.rs counts
    // `/img/slow.png` once).
    const emptied = at("slow");
    same("a painted image's src cleared", patch([["clear", idOf(R["painted-mount"], "alt", "slow"), 0, 0, "src", ""]]), null);
    check("it has no src", !emptied.hasAttribute("src"), emptied.getAttribute("src"));
    emptied.dispatchEvent(new Event("error"));
    await tick(100);
    await quietReal(5);
    check("a late error leaves it with no src", !emptied.hasAttribute("src"), emptied.getAttribute("src"));
    same("and no broken record after it", takeAll().filter((r) => r.type === "broken").length, 0);
    return lines;
  }
  if (mode === "carry") {
    // Values typed into a first paint's typed fields before mount move into
    // the app's fields of the same id, each as the record its field's
    // listener hears: `input` for the number and the time, `change` for the
    // date and the month. The time keeps focus.
    const want = [
      ["count", "12", "input"],
      ["at", "09:30", "input"],
      ["day", "2026-11-30", "change"],
      ["month", "2026-12", "change"],
    ];
    const before = want.map(([id]) => byId(id));
    same("the paint's fields hold what was typed", before.map((el) => el !== null && el.value).join(" "), want.map((w) => w[1]).join(" "));
    same("mount applies", patch(R["carry-mount"]), null);
    for (const [id, value] of want) {
      const after = byId(id);
      check(id + ": mount makes a new field", after !== null && !before.some((b) => b === after), after && after.outerHTML);
      same(id + ": it keeps the typed value", after.value, value);
    }
    same("the focused field keeps the focus", document.activeElement === byId("at"), true);
    const records = takeAll().filter((r) => r.type === "input" || r.type === "change");
    for (const [id, value, type] of want) {
      same(id + ": its value waits as one " + type + " record", records.filter((r) => r.type === type && r.value === value).length, 1);
    }
    same("the draft's text moves too", byId("draft").value, "typed before mount");
    // The kind match alone: the paint's `slot` was a text field holding a
    // value the app's date-and-time field would take, but it is another
    // kind of field, so nothing moves and no record is made.
    same("a text field's value stays out of a date-and-time field", byId("slot").value, "");
    same("and no record carries it", records.filter((r) => r.value === "2026-11-30T09:30").length, 0);
    // The read-back alone: the paint's `mail` was a text field, the app's
    // an email field (both text kinds), which trims the spaces typed, so
    // the field shows what the app drew and the app is told nothing.
    same("a value the new field cleans is put back to the app's", byId("mail").value, "");
    same("and no record carries it, cleaned or not", records.filter((r) => r.value === " a@b.c " || r.value === "a@b.c").length, 0);
    // The spare number's default, `+1`, shows as nothing: no one typed, so
    // nothing moves and no record is made.
    same("a default the browser cleans is not a typed value", byId("spare").value + "|" + records.filter((r) => r.id === idOf(R["carry-mount"], "id", "spare")).length, "|0");
    return lines;
  }
  if (mode === "secretfill") {
    // Text typed into a first-paint field whose autocomplete asks for a
    // card, a password or a one-time code (a server's page may draw one)
    // stays out of the app: mount neither moves it into the new field nor
    // queues it as a record (jsgen-runtime-dom.js's `$mMount`).
    const before = byId("draft");
    same("the server's code field holds what was typed", before !== null && before.getAttribute("autocomplete") + " " + before.value, "one-time-code typed before mount");
    same("mount applies", patch(R.mount), null);
    const after = byId("draft");
    check("mount replaces the server's field", after !== before && !before.isConnected, after && after.outerHTML);
    same("and nothing it held is written or queued", after.value === "" && take() === null, true);
    return lines;
  }
  if (mode === "untyped") {
    // The user is in the server's draft, and has typed nothing yet.
    const before = byId("draft");
    same("the user is in the server's untouched draft", document.activeElement === before && before.value === "", true);
    same("mount applies", patch(R.mount), null);
    const after = byId("draft");
    check("the new draft keeps the focus", after !== before && document.activeElement === after, document.activeElement && document.activeElement.outerHTML);
    same("and nothing is written or queued", after.value === "" && take() === null, true);
    return lines;
  }

  if (mode === "noraf") {
    // With no requestAnimationFrame the paint runtime sends once the patch list
    // that listened is applied (jsgen-runtime-painted.js, `$pBegin`).
    same("mount applies", patch(R.mount), null);
    check("the page carries the paint runtime", typeof $pBegin === "function" && typeof $pSend === "function", typeof $pBegin);
    check("there is no requestAnimationFrame", typeof globalThis.requestAnimationFrame === "undefined" && typeof globalThis.cancelAnimationFrame === "undefined");
    same("and the membrane holds none", $mFrame, null);
    same("and the runtime holds none", $pFrame, null);
    const seen = [];
    const pump = () => {
      for (const r of takeAll()) if (r.type === "lsc-painted") seen.push(r.type + "#" + r.id);
    };
    const only = (name, want) => {
      pump();
      same(name, seen.join(","), want);
      seen.length = 0;
    };
    const draw = (id, tag) => patch([["create", id, 0, 0, tag, ""], ["insert", id, 0, 0, "", ""]]);
    const listen = (id, token) => patch([["listen", id, 0, 0, "lsc-painted", token]]);
    const unlisten = (id) => patch([["unlisten", id, 0, 0, "lsc-painted", ""]]);
    takeAll();
    same("a div draws", draw(9201, "div"), null);
    same("it listens", listen(9201, "scene-a"), null);
    only("one message as soon as the list is applied", "lsc-painted#9201");
    same("nothing pends", $mGet($mById, 9201).pt, undefined);
    await tick(50);
    only("and no second one", "");
    same("a later list that does not touch it", patch([["attr", 9201, 0, 0, "title", "x"]]), null);
    await tick(50);
    only("sends nothing", "");
    same("a new token", listen(9201, "scene-b"), null);
    only("sends once more", "lsc-painted#9201");
    same("an unlisten applies", unlisten(9201), null);
    await tick(50);
    only("an unlisten sends nothing", "");
    same("a listen and an unlisten in one list", patch([["listen", 9201, 0, 0, "lsc-painted", "c"], ["unlisten", 9201, 0, 0, "lsc-painted", ""]]), null);
    await tick(50);
    only("send nothing", "");
    same("a listen and a removal in one list", patch([["listen", 9201, 0, 0, "lsc-painted", "d"], ["remove", 9201, 0, 0, "", ""]]), null);
    await tick(50);
    only("send nothing", "");
    return lines;
  }

  if (mode === "paintobs") {
    // `ui.onPainted` (jsgen-runtime-painted.js): one `lsc-painted` for each time an
    // element listens, sent from the second animation frame after the patch list
    // that listened is applied; a drop, a new token or a removal cancels it.
    same("mount applies", patch(R.mount), null);
    check("the page carries the paint runtime", typeof $pBegin === "function" && typeof $pSend === "function", typeof $pBegin);
    const seen = [];
    const pump = () => {
      for (const r of takeAll()) if (r.type === "lsc-painted") seen.push(r.type + "#" + r.id);
    };
    // Chrome runs this page under a virtual time budget and draws frames only while a
    // fetch is pending (see `pause`), so each wait keeps one pending, as the other waits do.
    const waitFor = async (ok) => {
      // As the visibility waits do: ask for a frame, then keep a fetch pending while it comes.
      for (let i = 0; i < 300 && !ok(); i++) {
        const drawn = new Promise((resolve) => requestAnimationFrame(() => resolve()));
        await pause();
        await drawn;
      }
      return ok();
    };
    // `steps` runs one function in each of the next animation frames, the first in the
    // next frame, each from a frame callback registered after every callback the one
    // before it registered, so it runs after the membrane's own callbacks of its frame.
    const steps = async (name, list) => {
      let done = 0;
      const run = () => {
        try {
          list[done]();
        } catch (e) {
          check(name + ": step " + done + " threw", false, String(e));
        }
        done++;
        if (done < list.length) requestAnimationFrame(run);
      };
      requestAnimationFrame(run);
      check(name + ": every frame came", await waitFor(() => done === list.length), "frames seen " + done + " of " + list.length);
    };
    const quiet = () => steps("six frames", [() => {}, () => {}, () => {}, () => {}, () => {}, () => pump()]);
    const only = (name, want) => {
      pump();
      same(name, seen.join(","), want);
      seen.length = 0;
    };
    const pending = (id) => {
      const t = $mGet($mById, id).pt;
      return t === undefined ? "none" : (t.f1 !== 0 ? "f1" : "") + (t.f2 !== 0 ? "f2" : "") + (t.done ? "done" : "");
    };
    const draw = (id, tag) => patch([["create", id, 0, 0, tag, ""], ["insert", id, 0, 0, "", ""]]);
    const listen = (id, token) => patch([["listen", id, 0, 0, "lsc-painted", token]]);
    const unlisten = (id) => patch([["unlisten", id, 0, 0, "lsc-painted", ""]]);
    // Mount: nothing inside the task that listened, nothing after the first frame, one
    // message after the second.
    same("a div draws", draw(9101, "div"), null);
    same("it listens", listen(9101, "scene-a"), null);
    only("nothing is sent inside the patch list's own task", "");
    same("the first frame is pending", pending(9101), "f1");
    await steps("mount", [
      () => {
        same("after the first frame the second is pending", pending(9101), "f2");
        only("nothing is sent after the first frame", "");
      },
      () => {
        same("after the second frame it is settled", pending(9101), "none");
        only("one message after the second frame", "lsc-painted#9101");
      },
    ]);
    await quiet();
    only("and no second one", "");
    // The same token listened again after a drop observes once more.
    same("the drop applies", unlisten(9101), null);
    same("listening again applies", listen(9101, "scene-a"), null);
    await quiet();
    only("listening again sends one more", "lsc-painted#9101");
    // Token update between the frames: the new token starts over, the old never sends.
    same("a token listens", listen(9101, "scene-b"), null);
    await steps("token update", [
      () => {
        same("its second frame is pending", pending(9101), "f2");
        same("a new token replaces it", listen(9101, "scene-c"), null);
        same("the new token starts at its first frame", pending(9101), "f1");
      },
      () => only("the old token's second frame sent nothing", ""),
      () => only("the new token sends once, a frame later", "lsc-painted#9101"),
    ]);
    await quiet();
    only("nothing more", "");
    // Rapid swaps in one task, and in one patch list: only the last token sends.
    same("swap a", listen(9101, "t1"), null);
    same("swap b", listen(9101, "t2"), null);
    same("swap c", listen(9101, "t3"), null);
    same("swaps within one list", patch([["listen", 9101, 0, 0, "lsc-painted", "t4"], ["listen", 9101, 0, 0, "lsc-painted", "t5"]]), null);
    await quiet();
    only("a rapid swap sends once, for the last token", "lsc-painted#9101");
    // A dropped listener cancels the pending frames.
    same("it listens", listen(9101, "d"), null);
    const dropped = $mGet($mById, 9101).pt;
    same("and drops before a frame", unlisten(9101), null);
    same("nothing pends", pending(9101), "none");
    check("the dropped observation is stopped", dropped.done && dropped.f1 === 0 && dropped.f2 === 0, JSON.stringify(dropped.done));
    await quiet();
    only("a dropped listener sends nothing", "");
    same("it listens", listen(9101, "d"), null);
    await steps("drop between the frames", [
      () => same("and drops between its frames", unlisten(9101), null),
    ]);
    await quiet();
    only("a drop between the frames sends nothing", "");
    // Removal cancels, too.
    same("a second div draws", draw(9102, "div"), null);
    same("it listens", listen(9102, "gone"), null);
    const removed = $mGet($mById, 9102).pt;
    same("and is removed before a frame", patch([["remove", 9102, 0, 0, "", ""]]), null);
    check("the removed element's observation is stopped", removed.done && removed.f1 === 0 && removed.f2 === 0, JSON.stringify(removed.done));
    await quiet();
    only("a removed element sends nothing", "");
    same("a third div draws", draw(9103, "div"), null);
    same("it listens", listen(9103, "gone"), null);
    const between = $mGet($mById, 9103).pt;
    await steps("removal between the frames", [
      () => same("and is removed between its frames", patch([["remove", 9103, 0, 0, "", ""]]), null),
    ]);
    check("its observation is stopped", between.done && between.f1 === 0 && between.f2 === 0, JSON.stringify(between.done));
    await quiet();
    only("a removal between the frames sends nothing", "");
    same("a fourth div draws", draw(9104, "div"), null);
    same("it listens and is removed in one list", patch([["listen", 9104, 0, 0, "lsc-painted", "x"], ["remove", 9104, 0, 0, "", ""]]), null);
    await quiet();
    only("listened and removed in one list sends nothing", "");
    // Refusals and limits: the membrane takes a token of 0 to 128 word characters.
    same("a section draws", draw(9105, "section"), null);
    same("a token with a space", listen(9105, "a b"), "the membrane refused patch 0 (listen): a paint token is 1 to 128 letters, digits, _ or -");
    same("a token of 129", listen(9105, "x".repeat(129)), "the membrane refused patch 0 (listen): a paint token is 1 to 128 letters, digits, _ or -");
    same("a token of 128", listen(9105, "x".repeat(128)), null);
    await quiet();
    only("it sends once", "lsc-painted#9105");
    return lines;
  }

  if (mode === "firstfield") {
    // `ui.focusFirstFieldIn` and `ui.focusFirstField` (jsgen-runtime-firstfield.js;
    // the first-field focus design's Test plan, item 2). An effect's request is `*` and its container's id in the page's
    // focus slot (`$pageFocus`), as lib/page puts a step's focus ids; a
    // directive's is a `listen lsc-firstfield` on the container. lib/page's
    // `applied` is played by hand: a refused list is followed by
    // `$pageFocus("")` (`dropFocus`), a stopped one by `$pageReset()` and the
    // remount's list, and a stopped remount by `$pageReset()` and `$pageFocus("")`.
    same("mount applies", patch(R.mount), null);
    check("the page carries the first-field runtime", typeof $ffMove === "function", typeof $ffMove);
    let next = 70000;
    const nid = () => ++next;
    const C = (id, tag) => ["create", id, 0, 0, tag, ""];
    const I = (id, parent) => ["insert", id, parent, 0, "", ""];
    const A = (id, name, value) => ["attr", id, 0, 0, name, value];
    const L = (id) => ["listen", id, 0, 0, "lsc-firstfield", ""];
    const U = (id) => ["unlisten", id, 0, 0, "lsc-firstfield", ""];
    const X = (id) => ["remove", id, 0, 0, "", ""];
    const el = (id) => $mGet($mById, id).node;
    const active = () => document.activeElement;
    const blur = () => {
      if (document.activeElement !== null && document.activeElement !== document.body) document.activeElement.blur();
    };
    const at = () => {
      const a = document.activeElement;
      if (a === null || a === document.body) return "body";
      const info = $mInfo(a);
      return info !== null ? "#" + info.id : a.localName + (a.id ? "#" + a.id : "");
    };
    const on = (name, id) => same(name, at(), "#" + id);
    const stays = (name, where) => same(name, at(), where);
    // A container `box` in the root, with `kids` made by `make(box)` before
    // it is inserted: the patches, without the listen.
    const boxOf = (make) => {
      const box = nid();
      return { box, list: [C(box, "div"), ...make(box), I(box, 0)] };
    };
    const field = (parent, tag) => {
      const id = nid();
      return { id, list: [C(id, tag || "input"), I(id, parent)] };
    };
    const ok = (name, list) => same(name, patch(list), null);
    // Lifecycle: not mounted -> true.
    blur();
    let f1;
    let b1 = boxOf((box) => {
      f1 = field(box);
      return f1.list;
    });
    ok("lifecycle: a container mounted with true", [...b1.list, L(b1.box)]);
    on("lifecycle: not mounted -> true focuses its first field", f1.id);
    // true -> true.
    blur();
    ok("lifecycle: true stays true", [A(b1.box, "title", "again")]);
    stays("lifecycle: true -> true moves nothing", "body");
    // true -> false.
    ok("lifecycle: true -> false", [U(b1.box)]);
    stays("lifecycle: true -> false moves nothing", "body");
    // false -> true.
    ok("lifecycle: false -> true", [L(b1.box)]);
    on("lifecycle: false -> true focuses its first field", f1.id);
    // A listen and an unlisten in one list: the request is dropped.
    blur();
    ok("lifecycle: listen then unlisten in one list", [U(b1.box), L(b1.box), U(b1.box)]);
    stays("lifecycle: an unlistened request moves nothing", "body");
    // true -> unmounted in one list.
    ok("lifecycle: listen then remove in one list", [L(b1.box), X(b1.box)]);
    stays("lifecycle: a removed container moves nothing", "body");
    // not mounted -> false.
    let f2;
    const b2 = boxOf((box) => {
      f2 = field(box);
      return f2.list;
    });
    ok("lifecycle: a container mounted with false", b2.list);
    stays("lifecycle: not mounted -> false moves nothing", "body");
    ok("lifecycle: it goes", [X(b2.box)]);
    // preventScroll: a scroller below the page's fold whose field is below
    // its own fold.
    {
      const box = nid();
      const pad = nid();
      const tall = nid();
      const f = nid();
      ok("scroll: a tall pad and a scroller", [C(pad, "div"), I(pad, 0), C(box, "div"), C(tall, "div"), I(tall, box), C(f, "input"), I(f, box), I(box, 0)]);
      el(pad).style.height = "3000px";
      el(box).style.height = "100px";
      el(box).style.overflow = "auto";
      el(tall).style.height = "2000px";
      window.scrollTo(0, 0);
      const pageY = window.scrollY;
      const html = document.documentElement.scrollTop;
      const rootTop = root.scrollTop;
      ok("scroll: the directive", [L(box)]);
      on("scroll: the field is focused", f);
      same("scroll: the page's scroll is unchanged", window.scrollY + " " + document.documentElement.scrollTop, pageY + " " + html);
      same("scroll: the container's scroll is unchanged", el(box).scrollTop + " " + root.scrollTop, "0 " + rootTop);
      blur();
      ok("scroll: they go", [X(pad), X(box)]);
    }
    // A field inside a child instance's DOM, and document order across a child
    // and a plain field.
    {
      blur();
      let deep;
      const b = boxOf((box) => {
        const child = nid();
        const inner = nid();
        deep = field(inner);
        return [C(child, "div"), I(child, box), C(inner, "section"), I(inner, child), ...deep.list];
      });
      ok("child: a field two levels down", [...b.list, L(b.box)]);
      on("child: it is taken", deep.id);
      blur();
      let inChild;
      let plain;
      const b2x = boxOf((box) => {
        const child = nid();
        inChild = field(child, "select");
        plain = field(box, "textarea");
        return [C(child, "div"), I(child, box), ...inChild.list, ...plain.list];
      });
      ok("order: a child's select, then a plain textarea", [...b2x.list, L(b2x.box)]);
      on("order: the child's comes first in document order", inChild.id);
      blur();
      let first;
      let later;
      const b3 = boxOf((box) => {
        const child = nid();
        first = field(box);
        later = field(child);
        return [...first.list, C(child, "div"), I(child, box), ...later.list];
      });
      ok("order: a plain field, then a child's", [...b3.list, L(b3.box)]);
      on("order: the plain one comes first", first.id);
      blur();
      ok("child: they go", [X(b.box), X(b2x.box), X(b3.box)]);
    }
    // Each ineligible kind is skipped for the field after it.
    const gone = new CSSStyleSheet();
    gone.replaceSync(".lsc-ff-gone { display: none; }");
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, gone];
    const skipped = (name, make, after) => {
      blur();
      let last;
      let made;
      const b = boxOf((box) => {
        made = make(box);
        last = field(box);
        return [...made.list, ...last.list];
      });
      ok("skip " + name + ": mounts", b.list);
      if (after) after(made);
      ok("skip " + name + ": the directive", [L(b.box)]);
      on("skip " + name + ": the next field is taken", last.id);
      blur();
      ok("skip " + name + ": it goes", [X(b.box)]);
    };
    const wrapped = (box, attrs) => {
      const d = nid();
      const f = nid();
      return { id: f, wrap: d, list: [C(d, "div"), ...attrs(d), I(d, box), C(f, "input"), I(f, d)] };
    };
    skipped("a hidden input", (box) => field(box), (m) => {
      el(m.id).type = "hidden";
    });
    skipped("a disabled input", (box) => {
      const f = field(box);
      return { id: f.id, list: [...f.list, A(f.id, "disabled", "")] };
    });
    skipped("a field in a disabled fieldset", (box) => {
      const fs = nid();
      const f = nid();
      return { id: f, list: [C(fs, "fieldset"), A(fs, "disabled", ""), I(fs, box), C(f, "input"), I(f, fs)] };
    });
    skipped("a field under [hidden]", (box) => wrapped(box, (d) => [A(d, "hidden", "")]));
    skipped("a field under inert", (box) => wrapped(box, (d) => [A(d, "inert", "")]));
    skipped("a field under display: none by a class", (box) => wrapped(box, (d) => [A(d, "class", "lsc-ff-gone")]), (m) => {
      same("skip a field under display: none by a class: the rule applies", getComputedStyle(el(m.wrap)).display, "none");
    });
    skipped("a field under visibility: hidden", (box) => wrapped(box, () => []), (m) => {
      el(m.wrap).style.visibility = "hidden";
    });
    // readonly is taken.
    {
      blur();
      let ro;
      const b = boxOf((box) => {
        ro = field(box);
        const other = field(box);
        return [...ro.list, A(ro.id, "readonly", ""), ...other.list];
      });
      ok("readonly: mounts", [...b.list, L(b.box)]);
      on("readonly: a readonly field is taken", ro.id);
      blur();
      ok("readonly: it goes", [X(b.box)]);
    }
    // A container whose only control is a button leaves focus where it is.
    const opener = nid();
    ok("an opener in the root", [C(opener, "button"), I(opener, 0)]);
    {
      el(opener).focus();
      on("buttons: the opener has focus", opener);
      const b = boxOf((box) => field(box, "button").list);
      ok("buttons: a container with only a button", [...b.list, L(b.box)]);
      on("buttons: focus stays on the opener", opener);
      ok("buttons: it goes", [X(b.box)]);
    }
    // An input type=submit before a text field is taken: the input rule as written.
    {
      blur();
      let sub;
      const b = boxOf((box) => {
        sub = field(box);
        return [...sub.list, ...field(box).list];
      });
      ok("submit: mounts", b.list);
      el(sub.id).type = "submit";
      ok("submit: the directive", [L(b.box)]);
      on("submit: an input type=submit is taken", sub.id);
      blur();
      ok("submit: it goes", [X(b.box)]);
    }
    // The boundary: focus outside the root never moves; on the opener inside it moves;
    // already inside the container it does not.
    {
      const pageField = document.createElement("input");
      document.body.append(pageField);
      pageField.focus();
      let f;
      const b = boxOf((box) => {
        f = field(box);
        return f.list;
      });
      ok("boundary: a directive while the page's own field has focus", [...b.list, L(b.box)]);
      same("boundary: focus outside the root does not move", active(), pageField);
      pageField.remove();
      el(opener).focus();
      ok("boundary: the directive again", [U(b.box), L(b.box)]);
      on("boundary: focus on the opener inside the root moves", f.id);
      let second;
      const b2y = boxOf((box) => {
        const one = field(box);
        second = field(box);
        return [...one.list, ...second.list];
      });
      ok("boundary: a container with two fields", b2y.list);
      el(second.id).focus();
      ok("boundary: its directive", [L(b2y.box)]);
      on("boundary: focus already in the container does not move", second.id);
      blur();
      ok("boundary: they go", [X(b.box), X(b2y.box)]);
    }
    // Precedence (Q5): an explicit focus in the same render wins; two nested
    // directives pin the order; the effect is the slot's, last wins.
    {
      blur();
      const q = nid();
      ok("order: an input with an id", [C(q, "input"), A(q, "id", "ffq"), I(q, 0)]);
      let f;
      const b = boxOf((box) => {
        f = field(box);
        return f.list;
      });
      $pageFocus("ffq");
      same("order: ui.focus and a directive in one list", $pagePatch(asPatches([...b.list, L(b.box)])), "");
      on("order: the explicit ui.focus wins", q);
      blur();
      let ef;
      const eb = boxOf((box) => {
        ef = field(box);
        return [A(box, "id", "3-ffbox"), ...ef.list];
      });
      ok("order: an effect's container", eb.list);
      $pageFocus("*3-ffbox");
      same("order: focusFirstFieldIn and a directive in one list", $pagePatch(asPatches([U(b.box), L(b.box)])), "");
      on("order: the effect wins over the directive", ef.id);
      same("order: and its slot is spent", $pageFocusId, null);
      blur();
      $pageFocus("*3-ffbox");
      $pageFocus("ffq");
      same("order: an effect, then ui.focus", $pagePatch(asPatches([])), "");
      on("order: the last explicit request wins", q);
      blur();
      $pageFocus("ffq");
      $pageFocus("*3-ffbox");
      same("order: ui.focus, then an effect", $pagePatch(asPatches([])), "");
      on("order: the last explicit request wins, the effect", ef.id);
      blur();
      const outer = nid();
      const inner = nid();
      const fo = nid();
      const fi = nid();
      ok("nested: an outer container with a field, then an inner one", [C(outer, "div"), C(fo, "input"), I(fo, outer), C(inner, "div"), I(inner, outer), C(fi, "input"), I(fi, inner), I(outer, 0)]);
      ok("nested: outer, then inner", [L(outer), L(inner)]);
      on("nested: the last in patch order, the inner, wins", fi);
      blur();
      ok("nested: inner, then outer", [U(outer), U(inner), L(inner), L(outer)]);
      on("nested: the last in patch order, the outer, wins", fo);
      blur();
      ok("order: they go", [X(q), X(b.box), X(eb.box), X(outer)]);
    }
    // A missing container id moves nothing, and spends the slot.
    blur();
    $pageFocus("*3-nosuch");
    same("missing: an effect whose container is not there", $pagePatch(asPatches([])), "");
    stays("missing: nothing moves", "body");
    same("missing: and the slot is spent", $pageFocusId, null);
    $pageFocus("*");
    same("missing: an effect with no id", $pagePatch(asPatches([])), "");
    stays("missing: nothing moves either", "body");
    // lib/page's `page.focus` (`PAGE_FOCUS`, the page's own built code) takes
    // an id that starts with `*` for no element: it is never a first-field
    // request, though the page carries this runtime. A plain id is focused.
    {
      blur();
      check("page.focus: the page keeps lib/page's page.focus", typeof PAGE_FOCUS === "function", typeof PAGE_FOCUS);
      let f;
      const b = boxOf((box) => {
        f = field(box);
        return [A(box, "id", "ffpage"), ...f.list];
      });
      const q = nid();
      ok("page.focus: a container with a field, and an input", [...b.list, C(q, "input"), A(q, "id", "ffpageq"), I(q, 0)]);
      PAGE_FOCUS(null, "*ffpage");
      same("page.focus: a `*` id, then a list", $pagePatch(asPatches([])), "");
      stays("page.focus: a `*` id focuses no first field", "body");
      PAGE_FOCUS(null, "ffpageq");
      same("page.focus: a plain id, then a list", $pagePatch(asPatches([])), "");
      on("page.focus: a plain id is focused", q);
      blur();
      ok("page.focus: they go", [X(b.box), X(q)]);
    }
    // A field drawn a render after the request is not focused: the request
    // finds no field and is spent (thought experiment 8).
    {
      blur();
      const b = boxOf(() => []);
      ok("late: an empty container with the directive", [...b.list, L(b.box)]);
      stays("late: nothing to focus", "body");
      const f = field(b.box);
      ok("late: its field comes a render later", f.list);
      stays("late: and is not focused", "body");
      blur();
      ok("late: it goes", [X(b.box)]);
    }
    // A dialog and a directive in one list end on the field (thought
    // experiment 4): the layer's first focus takes its first tabbable, a
    // button outside the editor's body, then the directive moves focus.
    {
      blur();
      const dlg = nid();
      const btn = nid();
      const body = nid();
      const f = nid();
      ok("dialog: a modal with a button and an editor, and the directive", [
        C(dlg, "dialog"),
        C(btn, "button"),
        I(btn, dlg),
        C(body, "div"),
        I(body, dlg),
        C(f, "input"),
        I(f, body),
        I(dlg, 0),
        ["showModal", dlg, 0, 0, "", ""],
        L(body),
      ]);
      check("dialog: it is open", el(dlg).open);
      on("dialog: focus ends on the field", f);
      ok("dialog: it shuts", [["close", dlg, 0, 0, "", ""]]);
      ok("dialog: it goes", [X(dlg)]);
    }
    // A field with a selection keeps its range.
    {
      blur();
      let f;
      const b = boxOf((box) => {
        f = field(box);
        return f.list;
      });
      ok("selection: mounts", b.list);
      el(f.id).value = "hello";
      el(f.id).setSelectionRange(1, 3);
      ok("selection: the directive", [L(b.box)]);
      on("selection: the field is focused", f.id);
      same("selection: its range is kept", el(f.id).selectionStart + " " + el(f.id).selectionEnd, "1 3");
      blur();
      ok("selection: it goes", [X(b.box)]);
    }
    // A refused list moves nothing, for either kind.
    {
      blur();
      let f;
      const b = boxOf((box) => {
        f = field(box);
        return [A(box, "id", "3-ffref"), ...f.list];
      });
      ok("refused: a container", b.list);
      const bad = A(b.box, "onclick", "x");
      check("refused: a directive in a refused list", typeof patch([U(b.box), L(b.box), bad]) === "string");
      $pageFocus("");
      same("refused: the next list", $pagePatch(asPatches([])), "");
      stays("refused: a directive in a refused list moves nothing", "body");
      $pageFocus("*3-ffref");
      check("refused: an effect in a refused list", typeof $pagePatch(asPatches([bad])) === "string");
      stays("refused: nothing moves at once", "body");
      $pageFocus("");
      same("refused: the list after it", $pagePatch(asPatches([])), "");
      stays("refused: an effect in a refused list moves nothing", "body");
      ok("refused: it goes", [X(b.box)]);
    }
    // Lists that stop part-way: a stand-in `$mApply` throws at a `title` "stop".
    const realApply = $mApply;
    const stopping = () => {
      $mApply = (o) => {
        if (o.op === "attr" && o.name === "title" && o.value === "stop") throw new Error("the test stopped this patch");
        return realApply(o);
      };
    };
    const going = () => {
      $mApply = realApply;
    };
    const fixture = (listen) => {
      const box = nid();
      const f = nid();
      return { box, f, list: [C(box, "div"), A(box, "id", "4-ffstop"), C(f, "input"), I(f, box), I(box, 0), ...(listen ? [L(box)] : [])] };
    };
    {
      // An effect's request survives the stop and is taken after the redraw.
      blur();
      const first = fixture(false);
      ok("stopped: a container", first.list);
      $pageFocus("*4-ffstop");
      stopping();
      const r = $pagePatch(asPatches([A(first.box, "title", "stop")]));
      going();
      check("stopped: the list stops", typeof r === "string" && r.startsWith("the membrane stopped at patch 0"), r);
      stays("stopped: an effect moves nothing before the redraw", "body");
      same("stopped: its request stays in the slot", $pageFocusId, "*4-ffstop");
      $pageReset();
      const again = fixture(false);
      same("stopped: the redraw", $pagePatch(asPatches(again.list)), "");
      on("stopped: an effect focuses the first field after the redraw", again.f);
      blur();
      // A directive's false -> true in a stopped list moves nothing, before or after.
      stopping();
      const r2 = $pagePatch(asPatches([L(again.box), A(again.box, "title", "stop")]));
      going();
      check("stopped: a directive's list stops", typeof r2 === "string" && r2.startsWith("the membrane stopped at patch 1"), r2);
      stays("stopped: a directive moves nothing before the redraw", "body");
      $pageReset();
      const third = fixture(true);
      same("stopped: the redraw with the directive standing", $pagePatch(asPatches(third.list)), "");
      stays("stopped: a directive moves nothing after the redraw", "body");
      same("stopped: a list after the redraw", $pagePatch(asPatches([A(third.box, "title", "after")])), "");
      stays("stopped: and nothing later", "body");
      // A stopped list whose redraw stops too moves nothing.
      $pageFocus("*4-ffstop");
      stopping();
      const r3 = $pagePatch(asPatches([L(third.box), A(third.box, "title", "stop")]));
      $pageReset();
      const fourth = fixture(true);
      const r4 = $pagePatch(asPatches([...fourth.list, A(fourth.box, "title", "stop")]));
      going();
      check("stopped twice: both lists stop", typeof r3 === "string" && typeof r4 === "string", r3 + " / " + r4);
      $pageReset();
      $pageFocus("");
      stays("stopped twice: nothing moves", "body");
      // lib/page gives up: the root is empty, and the next list is a first
      // mount, whose directive asks as any first mount's does.
      const fifth = fixture(true);
      same("stopped twice: the next list mounts afresh", $pagePatch(asPatches(fifth.list)), "");
      on("stopped twice: its directive focuses the first field, as on a first mount", fifth.f);
      blur();
      same("stopped twice: a list after it", $pagePatch(asPatches([A(fifth.box, "title", "after")])), "");
      stays("stopped twice: and nothing later", "body");
      // After that first mount, a list that stops is followed by a remount again.
      stopping();
      const r5 = $pagePatch(asPatches([A(fifth.box, "title", "stop")]));
      going();
      check("stopped after the give-up: the list stops", typeof r5 === "string", r5);
      $pageReset();
      const sixth = fixture(true);
      same("stopped after the give-up: the remount", $pagePatch(asPatches(sixth.list)), "");
      stays("stopped after the give-up: the remount's directive moves nothing", "body");
    }
    check("no op returns a host object", hostObjects.length === 0, hostObjects.join("; "));
    return lines;
  }

  if (mode === "imgload") {
    // `ui.onImageLoad` (jsgen-runtime-imgload.js): exactly one of `lsc-imgready`
    // and `lsc-imgfailed` for each `src` an image has while it listens.
    const PIXEL = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    same("mount applies", patch(R.mount), null);
    check("the page carries the image runtime", typeof $iSettle === "function" && typeof $iEvent === "function", typeof $iSettle);
    const seen = [];
    const pump = () => {
      for (const r of takeAll()) if (r.type === "lsc-imgready" || r.type === "lsc-imgfailed") seen.push(r.type + "#" + r.id);
    };
    const until = untilReal;
    const quiet = async () => {
      for (let i = 0; i < 10; i++) {
        await pause();
        pump();
      }
    };
    const draw = (id, src) => {
      const list = [["create", id, 0, 0, "img", ""], ["attr", id, 0, 0, "alt", ""]];
      if (src !== null) list.push(["attr", id, 0, 0, "src", src]);
      list.push(["insert", id, 0, 0, "", ""]);
      return patch(list);
    };
    const listen = (id) => patch([["listen", id, 0, 0, "lsc-imgready", ""], ["listen", id, 0, 0, "lsc-imgfailed", ""]]);
    const unlisten = (id) => patch([["unlisten", id, 0, 0, "lsc-imgready", ""], ["unlisten", id, 0, 0, "lsc-imgfailed", ""]]);
    const src = (id, v) => patch([["attr", id, 0, 0, "src", v]]);
    const settledSeen = async (n) => {
      await until(() => (pump(), seen.length >= n));
      await quiet();
    };
    const only = (name, want) => {
      same(name, seen.join(","), want);
      seen.length = 0;
    };
    // A cached image: complete before anything listens.
    same("a data image draws", draw(9001, PIXEL), null);
    const cached = $mGet($mById, 9001).node;
    await until(() => cached.complete);
    check("it is complete", cached.complete && cached.naturalWidth > 0, cached.naturalWidth);
    same("listening to a complete image applies", listen(9001), null);
    await settledSeen(1);
    only("a complete image sends ready once", "lsc-imgready#9001");
    // Listening again after dropping it settles the same src once more.
    same("dropping applies", unlisten(9001), null);
    same("listening again applies", listen(9001), null);
    await settledSeen(1);
    only("listening again sends one more", "lsc-imgready#9001");
    // Listening first, then the src: its load decides.
    same("a bare image draws", draw(9002, null), null);
    same("an empty image listens", listen(9002), null);
    await quiet();
    only("an image with no src sends nothing", "");
    same("its src is set", src(9002, PIXEL), null);
    await settledSeen(1);
    only("a new src sends ready once", "lsc-imgready#9002");
    same("its src is cleared", patch([["clear", 9002, 0, 0, "src", ""]]), null);
    await quiet();
    only("a cleared src sends nothing", "");
    // The membrane's own fetch of a granted path.
    same("a path image draws", draw(9003, null), null);
    same("it listens", listen(9003), null);
    same("its path is set", src(9003, "/img/ok.png"), null);
    await settledSeen(1);
    only("a fetched path sends ready once", "lsc-imgready#9003");
    // A path that is no image: the fetch's answer is the failure.
    same("a bad path image draws", draw(9004, null), null);
    same("the bad one listens", listen(9004), null);
    same("its bad path is set", src(9004, "/img/text.png"), null);
    await settledSeen(1);
    only("an answer that is no image sends failed once", "lsc-imgfailed#9004");
    takeAll();
    // A src swapped while its fetch is out: only the last src answers.
    same("a swapped image draws", draw(9005, null), null);
    same("the swapped listens", listen(9005), null);
    same("its first path is set", src(9005, "/img/text.png"), null);
    same("and swapped for a data image", src(9005, PIXEL), null);
    await settledSeen(1);
    only("the stale failure never sends; the new src sends ready", "lsc-imgready#9005");
    same("the same, to a fetch and back to a failure", src(9005, "/img/ok.png"), null);
    same("swapped to a failing path at once", src(9005, "/img/text.png"), null);
    await settledSeen(1);
    only("the stale ready never sends; the new src sends failed", "lsc-imgfailed#9005");
    takeAll();
    // The old src's decode comes late: a src changed after the load. A second,
    // different, valid image supersedes the first at once.
    const GIF = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    const NOT_AN_IMAGE = "data:image/png;base64,AAAA";
    same("a first data image", src(9005, PIXEL), null);
    same("and at once a different one", src(9005, GIF), null);
    await settledSeen(1);
    only("the superseded decode never sends; the last src sends ready once", "lsc-imgready#9005");
    same("a valid image, then at once one that is no image", src(9005, PIXEL), null);
    same("the last src is no image", src(9005, NOT_AN_IMAGE), null);
    await settledSeen(1);
    only("the superseded ready never sends; the last src sends failed once", "lsc-imgfailed#9005");
    // A complete image with no width: drawn first, listened to after.
    same("a broken image draws", draw(9009, NOT_AN_IMAGE), null);
    const broken = $mGet($mById, 9009).node;
    await until(() => broken.complete);
    same("it listens when complete", listen(9009), null);
    await settledSeen(1);
    only("a complete image with no width sends failed once", "lsc-imgfailed#9009");
    // A fetched path, then another fetched path: the old blob is no answer.
    same("a fetched image draws", draw(9010, null), null);
    same("it listens", listen(9010), null);
    same("its first path is set", src(9010, "/img/ok.png"), null);
    await settledSeen(1);
    only("a fetched path sends ready", "lsc-imgready#9010");
    same("switched to a path that is no image", src(9010, "/img/text.png"), null);
    await settledSeen(1);
    only("the old blob does not answer for the new path: failed once", "lsc-imgfailed#9010");
    same("its listeners drop and return while the failed path stays", unlisten(9010), null);
    same("listening again", listen(9010), null);
    await settledSeen(1);
    only("listening again re-settles the failed path: failed once", "lsc-imgfailed#9010");
    same("switched back to the good path", src(9010, "/img/ok.png"), null);
    await settledSeen(1);
    only("back to a good path after the fetch: ready once", "lsc-imgready#9010");
    // Removed before it settles: nothing.
    same("a removed image draws", draw(9006, null), null);
    same("it listens before its src", listen(9006), null);
    same("its path is set, and it is removed at once", patch([["attr", 9006, 0, 0, "src", "/img/ok.png"], ["remove", 9006, 0, 0, "", ""]]), null);
    await quiet();
    only("a removed image sends nothing", "");
    // A dropped listener: nothing.
    same("a dropped image draws", draw(9007, null), null);
    same("it listens and its src is set", patch([["listen", 9007, 0, 0, "lsc-imgready", ""], ["listen", 9007, 0, 0, "lsc-imgfailed", ""], ["attr", 9007, 0, 0, "src", "/img/ok.png"]]), null);
    same("and it is dropped before the answer", unlisten(9007), null);
    await quiet();
    only("a dropped listener sends nothing", "");
    // Only an image takes it.
    same("a div draws", patch([["create", 9008, 0, 0, "div", ""]]), null);
    same("a div refuses it", patch([["listen", 9008, 0, 0, "lsc-imgready", ""]]), "the membrane refused patch 0 (listen): lsc-imgready is only for an image");
    same("and a value", patch([["listen", 9001, 0, 0, "lsc-imgfailed", "x"]]), "the membrane refused patch 0 (listen): lsc-imgfailed takes no value");
    return lines;
  }

  if (mode === "selonly") {
    // A page that gives a field `selection:` and listens for no input (its
    // field has only `on_change:`) carries the caret runtime too, by the
    // caret part's `selectionAs` entry (compiler/lsc/js.lsc), so its range
    // patch is put, not refused.
    same("mount applies", patch(R.mount), null);
    same("the membrane's caret hook is set", $cRun !== null, true);
    const fieldId = idOf(R.mount, "id", "draft");
    const field = byId("draft");
    // The text typed before mount waits as a record, and a waiting record's
    // edit wins over a range (Q2 item 2): the app takes it first.
    const first = take();
    same("text typed before mount waits", first !== null && first.value, "typed before mount");
    same("the app taking it writes nothing", patch(R["value:typed before mount"]), null);
    field.focus();
    same("a range and its value apply", patch([["range", fieldId, 0, 0, "", "3 1"], ["value", fieldId, 0, 0, "", "p\u00e9q"]]), null);
    same(
      "and the range is put, in the field's units",
      [field.value, field.selectionStart, field.selectionEnd, field.selectionDirection].join(" "),
      "p\u00e9q 1 2 backward",
    );
    return lines;
  }

  if (mode === "nodrag") {
    // A page whose code makes no `ui.Drag` carries no drag runtime
    // (jsgen-runtime-drag.js; node_build.lsc): its membrane refuses a
    // patch that listens for a drag, or takes one off, and holds none of
    // the drag's code.
    same("mount applies", patch(R.mount), null);
    const boxId = idOf(R.mount, "class", "box");
    const missing = "a drag needs lsc's drag runtime, which a page carries only when its code makes a ui.Drag";
    same("a drag is refused", patch([["listen", boxId, 0, 0, "lsc-drag", "y 8 0 0px 100%"]]), "the membrane refused patch 0 (listen): " + missing);
    same("a snap is refused", patch([["listen", boxId, 0, 0, "lsc-snap-0", ""]]), "the membrane refused patch 0 (listen): " + missing);
    same("a paint listen is refused", patch([["listen", boxId, 0, 0, "lsc-painted", "t"]]), "the membrane refused patch 0 (listen): only a keydown, paste, animationend, copy, drag or visible listener takes a value");
    same("taking a drag off is refused", patch([["unlisten", boxId, 0, 0, "lsc-drag", ""]]), "the membrane refused patch 0 (unlisten): " + missing);
    same("the membrane's hook is null", $gRun, null);
    const noVisible = "ui.onVisible needs lsc's visibility runtime, which a page carries only when its code calls ui.onVisible";
    same("a visibility listen is refused", patch([["listen", boxId, 0, 0, "lsc-visible", "0|0px"]]), "the membrane refused patch 0 (listen): " + noVisible);
    same("taking visibility off is harmless", patch([["unlisten", boxId, 0, 0, "lsc-visible", ""]]), null);
    same("the root marker is harmless", patch([["listen", boxId, 0, 0, "lsc-root", ""]]), null);
    same("the membrane's visibility hook is null", $vRun, null);
    same("and the page holds none of its code", typeof $vListen + " " + typeof $vOnEntries + " " + typeof $vAttach, "undefined undefined undefined");
    same("and the page holds none of the drag's code", typeof $gListen + " " + typeof $gTick + " " + typeof $gOn, "undefined undefined undefined");
    const noHint = "a hint needs lsc's hint runtime, which a page carries only when its code calls ui.hintFor";
    same("a hint is refused", patch([["attr", boxId, 0, 0, "hintfor", "b"]]), "the membrane refused patch 0 (attr): " + noHint);
    same("the membrane's hint hook is null", $hRun, null);
    // A page whose code never names `ui.svgAttr` carries no geometry runtime
    // (jsgen-runtime-geometry.js): a path's d is held to 1024 bytes there, as
    // any SVG attribute's value is.
    same("the membrane's SVG value check is the plain one", $kRun === $mValueProblem, true);
    same("a d over 1024 bytes is refused", patch([["create", 902, 0, 0, "path", ""], ["attr", 902, 0, 0, "d", "0 ".repeat(600)]]), "the membrane refused patch 1 (attr): d is longer than 1024 bytes");
    same("and the page holds none of the geometry code", typeof $kProblem + " " + typeof $kAttrProblem, "undefined undefined");
    same("and the page holds none of the hint's code", typeof $mHintAdd + " " + typeof $mHintOnOver + " " + typeof $mHints, "undefined undefined undefined");
    const noPaste = "an accepting paste needs lsc's paste runtime (ui.onPasteOnly)";
    same("an accepting paste is refused", patch([["create", 900, 0, 0, "textarea", ""], ["listen", 900, 0, 0, "paste", "accept:url"]]), "the membrane refused patch 1 (listen): " + noPaste);
    same("a consuming paste still goes", patch([["create", 901, 0, 0, "textarea", ""], ["listen", 901, 0, 0, "paste", "consume"]]), null);
    same("the membrane's paste hook is null", $pRun, null);
    same("and the page holds none of the paste's code", typeof $pIsUrl + " " + typeof $pTake, "undefined undefined");
    // A page whose code never calls `ui.onPointer` carries no pointer runtime
    // (jsgen-runtime-pointer.js): a pointer listener is an event it does not deliver.
    same("a pointer listen is refused", patch([["listen", boxId, 0, 0, "pointerdown", "capture"]]), "the membrane refused patch 0 (listen): only a keydown, paste, animationend, copy, drag or visible listener takes a value");
    same("a plain pointer listen is refused", patch([["listen", boxId, 0, 0, "pointermove", ""]]), "the membrane refused patch 0 (listen): pointermove is not an event lsc/ui delivers");
    same("the membrane's pointer hook is null", $uRun, null);
    // Nor the caret runtime (no `on_input:`, no `selection:`): a hand-built
    // range patch is refused, as lib/ui/node.lsc's `Attr` says.
    same("a range is refused", patch([["range", idOf(R.mount, "id", "draft"), 0, 0, "", "0 0"]]), "the membrane refused patch 0 (range): is no patch the membrane knows");
    same("the membrane's caret hook is null", $cRun, null);
    same("and the page holds none of the pointer's code", typeof $uListen + " " + typeof $uOn + " " + typeof $uFree, "undefined undefined undefined");
    same("a list after them still applies", patch([["attr", boxId, 0, 0, "title", "t"]]), null);
    return lines;
  }

  // The server's first paint, and text typed into it before mount; the
  // root keeps its display through mount, though `#app:empty` would make
  // it `display: contents` once the paint goes.
  const serverDraft = byId("draft");
  same("the server's first paint is there", serverDraft !== null && serverDraft.value, "typed before mount");
  // The paint's declared image paths, which this page's `img-src blob:
  // data:` refuses: the mounted page loads them through `fetch` and tries
  // none of them natively again (tests/dom_membrane.rs allows only the
  // paint's refusals).
  const imgRefusals = () =>
    document
      .getElementById("violations")
      .textContent.split("\n")
      .filter((l) => l.startsWith("violation img-src ") && l.includes("/img/")).length;
  await untilReal(() => imgRefusals() > 0);
  await tick(50);
  await quietReal(3);
  const paintRefusals = imgRefusals();
  same("mount applies lsc/ui's first patch list", patch(R.mount), null);
  check("mount replaces the server's first paint", !serverDraft.isConnected && root.children.length === 1);
  same("the root keeps the display it had, set before the paint went", root.style.getPropertyValue("display") + " " + root.style.getPropertyPriority("display"), "block important");
  const rootNow = getComputedStyle(root);
  same("and its filter and clip margin take no transition, which would outrank the pin", rootNow.filter + " " + rootNow.overflowClipMargin, "none 0px");
  same("and anything the root paints outside its box is clipped to it", rootNow.clipPath, "inset(0px)");
  const draftId = idOf(R.mount, "id", "draft");
  const ta = byId("draft");
  same("text typed before mount stays in the new field", ta.value, "typed before mount");
  const first = take();
  check(
    "text typed before mount waits as an input record",
    first !== null && first.type === "input" && first.id === draftId && first.value === "typed before mount",
    JSON.stringify(first)
  );
  same("the app taking it writes nothing", patch(R["value:typed before mount"]), null);
  same("so the field keeps it", ta.value, "typed before mount");

  if (mode === "noobserver") {
    const said = [];
    const realLine = $domConsoleLine;
    $domConsoleLine = (l) => { said.push(l); };
    takeAll();
    check("no IntersectionObserver in this page", typeof globalThis.IntersectionObserver === "undefined");
    same("a view with ui.onVisible applies", patch([
      ["create", 960, 0, 0, "div", ""], ["insert", 960, 0, 0, "", ""],
      ["create", 961, 0, 0, "p", ""], ["insert", 961, 960, 0, "", ""],
      ["create", 962, 0, 0, "p", ""], ["insert", 962, 960, 0, "", ""],
      ["listen", 961, 0, 0, "lsc-visible", "0|0px"], ["listen", 961, 0, 0, "lsc-hidden", ""],
      ["create", 963, 0, 0, "p", ""], ["insert", 963, 960, 0, "", ""],
      ["listen", 963, 0, 0, "lsc-visible", "0,0.5|0px"],
    ]), null);
    check("and the rest of the view is there", [960, 961, 962, 963].every((n) => $mById.has(n) && root.contains($mGet($mById, n).node)));
    same("a bad spec is still refused", typeof patch([["listen", 962, 0, 0, "lsc-visible", "0"]]), "string");
    same("nothing is observed", $vNodes.size === 0 && $vGroups.size === 0, true);
    await tick(300);
    same("no enter, leave or ratio is queued", takeAll().filter((r) => r.type === "lsc-visible" || r.type === "lsc-hidden" || r.type === "lsc-ratio").length, 0);
    same("one console line, however many listens", said.length, 1);
    check("that says why", said[0] === "lsc: ui.onVisible: this browser has no IntersectionObserver, nothing is observed", String(said[0]));
    same("an unlisten and a removal are harmless", patch([["unlisten", 961, 0, 0, "lsc-visible", ""], ["remove", 960, 0, 0, "", ""]]), null);
    $domConsoleLine = realLine;
    return lines;
  }

  // Without `checkVisibility` (Safari before 17.4), `ui.onPageKey` still
  // skips a node with no boxes and one whose visibility hides it.
  if (mode === "novis") {
    check("no checkVisibility in this page", typeof Element.prototype.checkVisibility === "undefined");
    $pageReset();
    takeAll();
    const pk = (key) => document.body.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key }));
    const fired = () => takeAll().filter((x) => x.type === "keydown").map((x) => x.key + "@" + x.id).join(",");
    const nodeOf = (id) => $mGet($mById, id).node;
    // Under a top element with no binding: the view's top element takes
    // its keys whether or not it is drawn (the page hides the whole view).
    same("novis: page key nodes mount", patch([
      ["create", 3099, 0, 0, "div", ""],
      ["create", 3100, 0, 0, "div", ""],
      ["listen", 3100, 0, 0, "keydown", "Page+j"],
      ["insert", 3100, 3099, 0, "", ""],
      ["create", 3101, 0, 0, "div", ""],
      ["listen", 3101, 0, 0, "keydown", "Page+j"],
      ["insert", 3101, 3099, 0, "", ""],
      ["create", 3102, 0, 0, "div", ""],
      ["listen", 3102, 0, 0, "keydown", "Page+g"],
      ["create", 3103, 0, 0, "div", ""],
      ["listen", 3103, 0, 0, "keydown", "Page+h"],
      ["insert", 3103, 3102, 0, "", ""],
      ["insert", 3102, 3099, 0, "", ""],
      ["insert", 3099, 0, 0, "", ""],
    ]), null);
    check("novis: the nodes are under the view's top element", $apply($mFirstEl, $domRoot, []) === nodeOf(3099));
    const first = nodeOf(3100);
    pk("j");
    same("novis: a drawn node takes the key", fired(), "Page+j@3100");
    // `display: none` in its style, not the `hidden` attribute, which the
    // walk skips before it asks whether the node is drawn.
    first.style.display = "none";
    pk("j");
    same("novis: a node with no boxes is skipped", fired(), "Page+j@3101");
    first.style.display = "";
    first.style.visibility = "hidden";
    pk("j");
    same("novis: a node visibility hides is skipped", fired(), "Page+j@3101");
    first.style.visibility = "";
    pk("j");
    same("novis: drawn again, it takes the key again", fired(), "Page+j@3100");
    nodeOf(3102).style.visibility = "hidden";
    nodeOf(3103).style.visibility = "visible";
    pk("g");
    same("novis: an undrawn ancestor's binding does not fire through its drawn child", fired(), "");
    pk("h");
    same("novis: the drawn child's own binding fires", fired(), "Page+h@3103");
    nodeOf(3102).style.visibility = "";
    nodeOf(3102).style.display = "none";
    pk("h");
    same("novis: a node under a parent with no boxes is skipped", fired(), "");
    same("novis: they go", patch([["remove", 3099, 0, 0, "", ""]]), null);
    same("novis: and the registry is empty", $mPages.size, 0);
    // An open modal the page stops drawing (its parent gets `display:
    // none`) closes on the next list, which names it, as `$mSettle` does
    // where `checkVisibility` exists.
    same("novis: a modal in a div opens", patch([
      ["create", 3110, 0, 0, "div", ""],
      ["create", 3111, 0, 0, "dialog", ""],
      ["insert", 3111, 3110, 0, "", ""],
      ["insert", 3110, 0, 0, "", ""],
      ["showModal", 3111, 0, 0, "", ""],
    ]), null);
    check("novis: it is open and modal", nodeOf(3111).open && nodeOf(3111).matches(":modal"));
    nodeOf(3110).style.display = "none";
    same("novis: the next list closes it and says why", patch([["attr", 3110, 0, 0, "title", "x"]]), "an open modal is not drawn (an ancestor's display or visibility hides it), so it closed");
    check("novis: it is shut", !nodeOf(3111).open);
    same("novis: the modal goes", patch([["remove", 3110, 0, 0, "", ""]]), null);
    return lines;
  }

  if (mode === "fallback") {
    const menuId = idOf(R.mount, "id", "menu");
    const menu = byId("menu");
    check("without the Popover API a closed popover is hidden", menu.hasAttribute("hidden"));
    same("showPopover", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
    check("opens it in place", !menu.hasAttribute("hidden"));
    same("hidePopover", patch([["hidePopover", menuId, 0, 0, "", ""]]), null);
    check("hides it again", menu.hasAttribute("hidden"));
    check("no op returns a host object", hostObjects.length === 0, hostObjects.join("; "));
    return lines;
  }

  // Ids, URLs and styles as the page holds them.
  check("no id is written bare", document.getElementById("draft") === null && document.getElementById("menu") === null);
  same("label for is prefixed", root.querySelector("label").getAttribute("for"), "lsc-app-draft");
  same("aria-describedby is prefixed", ta.getAttribute("aria-describedby"), "lsc-app-hint");
  check("a #id link is prefixed, and written whole", root.querySelector('a[href="' + new URL("#lsc-app-draft", document.URL).href + '"]') !== null);
  check("a path link is written against the page's own URL", root.querySelector('a[href="' + location.origin + '/app?c=a"]') !== null);
  check("a non-radio control's name stays unprefixed", root.querySelector('input[name="who"]') !== null && root.querySelector('input[name="lsc-app-who"]') === null);
  same("popovertarget is prefixed", byId("opener").getAttribute("popovertarget"), "lsc-app-menu");

  // Ids scoped to a component instance: lsc/ui's
  // `ui.liveView` writes instance 7's and 8's `ui.id("q")` as `7-q` and
  // `8-q`, and each reference in their views with them; the page holds
  // `lsc-app-<mount>-<id>`, and the root's ids stay as they were.
  same("two instances of one view, each with id q, apply", patch(R.scoped), null);
  for (const m of [7, 8]) {
    const q = byId(m + "-q");
    const label = root.querySelector('label[for="lsc-app-' + m + '-q"]');
    check("instance " + m + "'s q is lsc-app-" + m + "-q", q !== null && q.localName === "input");
    check("its label labels its own field", label !== null && label.control === q, label && label.control && label.control.id);
    same("its aria-describedby names its own hint", q.getAttribute("aria-describedby"), "lsc-app-" + m + "-q-hint");
    check("its #id link names its own field", root.querySelector('a[href="' + new URL("#lsc-app-" + m + "-q", document.URL).href + '"]') !== null);
    same("its popovertarget names its own tip", byId(m + "-tip").previousElementSibling.getAttribute("popovertarget"), "lsc-app-" + m + "-tip");
  }
  check("no instance writes a bare or a root's id", document.getElementById("q") === null && byId("q") === null && byId("tip") === null);
  same("the root's ids are as they were", byId("draft") !== null && byId("draft").id, "lsc-app-draft");
  const tip8 = idOf(R.scoped, "id", "8-tip");
  same("a tip opens at its own instance's field", patch([["showPopover", tip8, 0, 0, "", ""]]), null);
  if ($mAnchorCss && $mPopoverApi) same("whose scoped id is a CSS anchor name", byId("8-q").style.getPropertyValue("anchor-name"), "--lsc-app-8-q");
  same("and closes", patch([["hidePopover", tip8, 0, 0, "", ""]]), null);
  takeAll();
  document.activeElement.blur();
  $pageFocus("7-q");
  same("page focus takes a scoped id", $pagePatch(asPatches([])), "");
  same("and focuses that instance's field", document.activeElement, byId("7-q"));
  document.activeElement.blur();
  $pageFocus("07-q");
  same("page focus takes no other spelling", $pagePatch(asPatches([])), "");
  same("and focuses nothing", document.activeElement, document.body);
  // lsc/page drops a failed list's pending focus with an empty id
  // (`dropFocus`).
  $pageFocus("7-q");
  $pageFocus("");
  same("an empty id replaces a pending focus", $pagePatch(asPatches([])), "");
  same("so the next list focuses nothing", document.activeElement, document.body);
  same("an id scoped to a mount of 19 digits", patch([["attr", tip8, 0, 0, "id", "1234567890123456789-tip"]]), null);
  same("is written whole", byId("1234567890123456789-tip") !== null, true);
  same("both instances go", patch(R["scoped-gone"]), null);
  check("and leave no scoped id", root.querySelector('[id^="lsc-app-7-"], [id^="lsc-app-8-"], [id^="lsc-app-1"]') === null);
  takeAll();
  const out = root.querySelector('a[href="https://example.com/x"]');
  check(
    "an outbound link opens no window and sends no referrer",
    out !== null && out.getAttribute("rel") === "noopener noreferrer" && out.getAttribute("referrerpolicy") === "no-referrer"
  );
  const box = root.querySelector("div.box");
  check(
    "styles go through the CSSOM",
    box.style.getPropertyValue("--gap") === "4px" && box.style.getPropertyValue("width") === "calc(100% - 2px)"
  );
  const path = root.querySelector("path");
  check("svg is made in its namespace", path.namespaceURI === "http://www.w3.org/2000/svg" && path.getAttribute("fill") === "currentColor");
  check("a data:image/ URL is shown as it is", root.querySelector('img[alt="dot"]').getAttribute("src").startsWith("data:image/png;base64,"));
  const okImg = root.querySelector('img[alt="ok"]');
  const moved = root.querySelector('img[alt="moved"]');
  const broken = [];
  const takeBroken = () => {
    for (const r of takeAll()) if (r.type === "broken") broken.push(r);
  };
  await untilReal(() => {
    takeBroken();
    return okImg.complete && okImg.naturalWidth > 0 && broken.length > 0;
  });
  check("a declared image path loads through fetch, shown from a blob: URL", (okImg.getAttribute("src") || "").startsWith("blob:") && okImg.naturalWidth > 0, okImg.getAttribute("src"));
  same("mount tries no path the paint could not show", imgRefusals(), paintRefusals);
  check("a declared image path that redirects shows nothing", !moved.hasAttribute("src"), moved.getAttribute("src"));
  const movedId = idOf(R.mount, "alt", "moved");
  check(
    "and is a broken record, not a silent drop",
    broken.length === 1 && broken[0].id === movedId && broken[0].value.includes("/img/moved.png"),
    JSON.stringify(broken)
  );
  same("an image answer that is no image", patch([["attr", movedId, 0, 0, "src", "/img/text.png"]]), null);
  broken.length = 0;
  await untilReal(() => {
    takeBroken();
    return broken.length > 0;
  });
  check("is a broken record too", broken.length === 1 && broken[0].value.includes("not an image") && !moved.hasAttribute("src"), JSON.stringify(broken));

  // Keyed rows: lsc/ui's moves keep each row's node.
  const rows = () => [...root.querySelectorAll("ul.rows li")];
  const [la, lb, lc] = rows();
  same("rows move", patch(R["rows-move"]), null);
  check("keyed rows move and keep their nodes", rows().length === 3 && rows()[0] === lc && rows()[1] === la && rows()[2] === lb);
  same("a row goes", patch(R["rows-remove"]), null);
  check("the removed row leaves", rows().length === 2 && rows()[0] === lc && rows()[1] === lb && !la.isConnected);
  same("a row comes", patch(R["rows-add"]), null);
  check("the new row is last", rows().length === 3 && rows()[2].textContent === "Row d" && rows()[1] === lb);
  takeAll();

  // Events as data.
  const linkC = lc.querySelector("a");
  const linkCId = idOf(R.mount, "href", "/app?c=c");
  linkC.click();
  let r = take();
  check("a plain click on a link is a click record", r !== null && r.type === "click" && r.id === linkCId && take() === null, JSON.stringify(r));
  same("and stays in the page", lastPrevented(), "click:true");
  linkC.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true }));
  same("a modified click on a link is no record", take(), null);
  same("and keeps the browser's own", lastPrevented(), "click:false");
  linkC.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 1 }));
  same("a middle click on a link is no record", take(), null);

  // A link that saves a file data-lsc-saves names, and
  // one that opens in a new tab. A link's `href`, `download` and `target`
  // come in separate patches, in either order.
  const link = (id, attrs) => patch([["create", id, 0, 0, "a", ""], ...attrs.map(([n, v]) => ["attr", id, 0, 0, n, v]), ["insert", id, 0, 0, "", ""]]);
  const brokenSaves = () => takeAll().filter((r) => r.type === "broken" && r.value === "download link: data-lsc-saves names no such path");
  const href = (a) => (a.hasAttribute("href") ? a.getAttribute("href").replace(location.origin, "") : null);
  const saves = (name, id, attrs) => {
    const got = link(id, attrs);
    const a = root.lastElementChild;
    const r = brokenSaves();
    check(name, got === null && href(a) === "/files/a1" && a.getAttribute("download") === "" && !a.hasAttribute("rel") && r.length === 0, got + " " + a.outerHTML + " " + JSON.stringify(r));
    return a;
  };
  const save1 = saves("a save link, href first", 980, [["href", "/files/a1"], ["download", ""]]);
  saves("a save link, download first", 981, [["download", ""], ["href", "/files/a1"]]);
  const unsaved = (name, id, attrs) => {
    const got = link(id, attrs);
    const a = root.lastElementChild;
    const r = brokenSaves();
    check(name, got === null && !a.hasAttribute("href") && r.length === 1 && r[0].id === id, got + " " + a.outerHTML + " " + JSON.stringify(r));
  };
  unsaved("a link path data-lsc-saves does not name: no href, a broken record", 982, [["href", "/app?c=s"], ["download", ""]]);
  unsaved("the same, download first", 983, [["download", ""], ["href", "/app?c=s"]]);
  unsaved("a save link to a named host: no href, a broken record", 984, [["href", "https://example.com/a.csv"], ["download", ""]]);
  unsaved("a save link to a #id", 985, [["download", ""], ["href", "#top"]]);
  same("a save link's href moved to a path saves does not name", patch([["attr", 980, 0, 0, "href", "/app"]]), null);
  check("loses it, with a broken record", !save1.hasAttribute("href") && brokenSaves().length === 1, save1.outerHTML);
  same("and moved back", patch([["attr", 980, 0, 0, "href", "/files/b2"]]), null);
  check("keeps it", href(save1) === "/files/b2" && brokenSaves().length === 0, save1.outerHTML);
  same("a plain link, then download added", link(986, [["href", "/app?c=d"]]), null);
  const plain = root.lastElementChild;
  same("download added", patch([["attr", 986, 0, 0, "download", ""]]), null);
  check("takes its href, with a broken record", !plain.hasAttribute("href") && brokenSaves().length === 1, plain.outerHTML);
  same("download dropped and the href written again", patch([["clear", 986, 0, 0, "download", ""], ["attr", 986, 0, 0, "href", "/app?c=d"]]), null);
  check("a plain link again", href(plain) === "/app?c=d" && !plain.hasAttribute("download") && brokenSaves().length === 0, plain.outerHTML);
  // A path link's id fragment is kept, written whole against the
  // page's URL, neither rooted nor scoped; a save link with one loses its
  // href, since data-lsc-saves matches its whole path.
  same("a path link with an id fragment", link(9971, [["href", "/app?c=f#rows"]]), null);
  const fragmentLink = root.lastElementChild;
  check("keeps its fragment as it is", href(fragmentLink) === "/app?c=f#rows" && !fragmentLink.hasAttribute("rel") && brokenSaves().length === 0, fragmentLink.outerHTML);
  unsaved("a save link with a fragment: no href, a broken record", 9972, [["href", "/files/a1#p2"], ["download", ""]]);
  // A new tab: a same-origin link gets rel="noopener", an outbound one
  // keeps its own rel.
  same("a new-tab link, href first", link(987, [["href", "/app?c=t"], ["target", "_blank"]]), null);
  const tab = root.lastElementChild;
  same("has rel=noopener", tab.getAttribute("rel"), "noopener");
  same("a new-tab link, target first", link(988, [["target", "_blank"], ["href", "/app?c=t"]]), null);
  same("has rel=noopener too", root.lastElementChild.getAttribute("rel"), "noopener");
  same("its target cleared", patch([["clear", 987, 0, 0, "target", ""]]), null);
  check("loses the rel", !tab.hasAttribute("rel") && !tab.hasAttribute("target"), tab.outerHTML);
  same("its target set again", patch([["attr", 987, 0, 0, "target", "_blank"]]), null);
  same("has it again", tab.getAttribute("rel"), "noopener");
  same("its href moved to a named host", patch([["attr", 987, 0, 0, "href", "https://example.com/x"]]), null);
  check("has the outbound rel", tab.getAttribute("rel") === "noopener noreferrer" && tab.getAttribute("referrerpolicy") === "no-referrer", tab.outerHTML);
  same("its target cleared there", patch([["clear", 987, 0, 0, "target", ""]]), null);
  check("keeps the outbound rel", tab.getAttribute("rel") === "noopener noreferrer" && tab.getAttribute("referrerpolicy") === "no-referrer", tab.outerHTML);
  same("its target set and its href moved back", patch([["attr", 987, 0, 0, "target", "_blank"], ["attr", 987, 0, 0, "href", "/app?c=t"]]), null);
  check("has rel=noopener and no referrer policy", tab.getAttribute("rel") === "noopener" && !tab.hasAttribute("referrerpolicy"), tab.outerHTML);
  // lsc/ui refuses a new-tab #id link; the membrane lets it through, with
  // rel="noopener", since that tab reaches nothing a link could not.
  same("a new-tab link to an id", patch([["attr", 987, 0, 0, "href", "#top"]]), null);
  check("keeps its href, with rel=noopener", tab.getAttribute("href") === location.href.split("#")[0] + "#lsc-app-top" && tab.getAttribute("rel") === "noopener" && brokenSaves().length === 0, tab.outerHTML);
  same("and back to a path", patch([["attr", 987, 0, 0, "href", "/app?c=t"]]), null);
  // A save or new-tab link's click is the browser's: the membrane neither
  // cancels it nor records it, for a listener around the link or on it.
  same("a clickable div around a save link and a new-tab link", patch([
    ["create", 989, 0, 0, "div", ""],
    ["listen", 989, 0, 0, "click", ""],
    ["insert", 989, 0, 0, "", ""],
    ["move", 981, 989, 0, "", ""],
    ["move", 988, 989, 0, "", ""],
    ["create", 990, 0, 0, "a", ""],
    ["attr", 990, 0, 0, "href", "/app?c=p"],
    ["insert", 990, 989, 0, "", ""],
  ]), null);
  const around = root.lastElementChild;
  const [inSave, inTab, inPlain] = around.children.length === 3 ? around.children : [around, around, around];
  check("the div holds the three links", around.children.length === 3, around.outerHTML);
  inSave.click();
  same("a click on a save link in it is no record", take(), null);
  same("and is not cancelled", lastPrevented(), "click:false");
  inTab.click();
  same("a click on a new-tab link in it is no record", take(), null);
  same("and is not cancelled either", lastPrevented(), "click:false");
  inPlain.click();
  r = take();
  check("a click on a plain link in it is the div's record", r !== null && r.type === "click" && r.id === 989 && take() === null, JSON.stringify(r));
  same("and is cancelled", lastPrevented(), "click:true");
  same("a save link's own listener", patch([["listen", 980, 0, 0, "click", ""]]), null);
  save1.click();
  same("gives no record", take(), null);
  same("and no cancel", lastPrevented(), "click:false");
  same("the save and tab links go", patch([980, 982, 983, 984, 985, 986, 987, 989].map((id) => ["remove", id, 0, 0, "", ""])), null);
  takeAll();
  const formId = idOf(R.mount, "create", "form");
  root.querySelector("form").requestSubmit();
  r = take();
  check("a submit is a submit record", r !== null && r.type === "submit" && r.id === formId, JSON.stringify(r));
  same("and never navigates", lastPrevented(), "submit:true");
  // A form's native POST target, held to data-lsc-form-posts
  // (apart from data-lsc-posts): without ui.onSubmit, a granted POST form
  // navigates natively with literal unprefixed control names; with ui.onSubmit
  // or any ungranted/non-POST/override/base escape, the membrane cancels it.
  {
    const posting = patch([
      ["create", 991, 0, 0, "form", ""],
      ["attr", 991, 0, 0, "action", "/memory"],
      ["attr", 991, 0, 0, "method", "post"],
      ["insert", 991, 0, 0, "", ""],
    ]);
    const form = root.lastElementChild;
    check("a form posting to a declared form path mounts", posting === null && form.localName === "form" && form.getAttribute("action") === "/memory", posting + " " + (form && form.outerHTML));
    const refusedHere = (name, list) => {
      const got = patch(list);
      refusedAs("refused: " + name, got);
    };
    // "/api/send" is a data-lsc-posts path: a net post path is no form action.
    for (const action of ["/undeclared", "/api/x", "/api/send", "https://evil.test/x", "//evil.test/x", "javascript:alert(1)"]) {
      refusedHere("form action " + action, [["attr", 991, 0, 0, "action", action]]);
    }
    same("an action changed after mount is refused and the old one stays", form.getAttribute("action"), "/memory");
    refusedHere("a GET form", [["attr", 991, 0, 0, "method", "get"]]);
    same("its method stays post", form.getAttribute("method"), "post");
    same("dom.grants(\"form-posts\") reads data-lsc-form-posts", JSON.stringify($pageGrants("form-posts")), JSON.stringify(["/memory"]));
    takeAll();
    form.requestSubmit();
    same("a mounted granted posting form without onSubmit allows native submit", lastPrevented(), "submit:false");
    same("and, with no listener, gives no record", take(), null);
    // A named submit button and non-radio controls keep their literal unprefixed names.
    const named = patch([
      ["create", 992, 0, 0, "button", ""],
      ["attr", 992, 0, 0, "type", "submit"],
      ["attr", 992, 0, 0, "name", "action"],
      ["attr", 992, 0, 0, "value", "approve"],
      ["create", 993, 0, 0, "textarea", ""],
      ["attr", 993, 0, 0, "aria-label", "Note"],
      ["attr", 993, 0, 0, "name", "note"],
      ["value", 993, 0, 0, "", "hi"],
      ["create", 994, 0, 0, "select", ""],
      ["attr", 994, 0, 0, "aria-label", "Kind"],
      ["attr", 994, 0, 0, "name", "kind"],
      ["create", 1994, 0, 0, "option", ""],
      ["attr", 1994, 0, 0, "value", "a"],
      ["insert", 1994, 994, 0, "", ""],
      ["create", 1995, 0, 0, "input", ""],
      ["attr", 1995, 0, 0, "type", "radio"],
      ["attr", 1995, 0, 0, "aria-label", "Choice B"],
      ["attr", 1995, 0, 0, "name", "choice"],
      ["value", 1995, 0, 0, "", "b"],
      ["checked", 1995, 0, 0, "", "true"],
      ["create", 1996, 0, 0, "input", ""],
      ["attr", 1996, 0, 0, "type", "radio"],
      ["attr", 1996, 0, 0, "aria-label", "Disabled Choice"],
      ["attr", 1996, 0, 0, "name", "off"],
      ["value", 1996, 0, 0, "", "x"],
      ["attr", 1996, 0, 0, "disabled", ""],
      ["checked", 1996, 0, 0, "", "true"],
      ["create", 1997, 0, 0, "input", ""],
      ["attr", 1997, 0, 0, "type", "radio"],
      ["attr", 1997, 0, 0, "aria-label", "Default On"],
      ["attr", 1997, 0, 0, "name", "def"],
      ["checked", 1997, 0, 0, "", "true"],
      ["create", 1998, 0, 0, "input", ""],
      ["attr", 1998, 0, 0, "aria-label", "Choice After"],
      ["attr", 1998, 0, 0, "name", "choice"],
      ["value", 1998, 0, 0, "", "after"],
      ["insert", 992, 991, 0, "", ""],
      ["insert", 993, 991, 0, "", ""],
      ["insert", 1995, 991, 0, "", ""],
      ["insert", 1998, 991, 0, "", ""],
      ["insert", 994, 991, 0, "", ""],
      ["insert", 1996, 991, 0, "", ""],
      ["insert", 1997, 991, 0, "", ""],
    ]);
    const hostChoice = document.getElementById("host-choice");
    const go = form.querySelector("button");
    const taNote = form.querySelector("textarea");
    const selKind = form.querySelector("select");
    const radChoice = form.querySelector('input[type="radio"][aria-label="Choice B"]');
    check("a named submit button and controls mount in the posting form", named === null && go !== null && go.form === form && radChoice !== null, named + " " + form.outerHTML);
    same("submit button name stays unprefixed when mounted", go.getAttribute("name"), "action");
    same("textarea name stays unprefixed when mounted", taNote.getAttribute("name"), "note");
    same("select name stays unprefixed when mounted", selKind.getAttribute("name"), "kind");
    same("radio DOM name stays rooted for radio-group isolation", radChoice.getAttribute("name"), "lsc-app-choice");
    same("mounted checked radio does not deselect outside page radio of same name", hostChoice.checked, true);
    same("FormData carries literal unprefixed names in DOM tree order including repeated names (omitting disabled)", JSON.stringify([...new FormData(form, go)]), JSON.stringify([["action", "approve"], ["note", "hi"], ["choice", "b"], ["choice", "after"], ["kind", "a"], ["def", "on"]]));
    const count = prevented.length;
    form.requestSubmit(go);
    check("and its granted native submit is allowed", prevented.length === count + 1 && lastPrevented() === "submit:false", JSON.stringify(prevented.slice(count)));
    same("and gives no record", take(), null);
    // Negative cases: fail closed whenever onSubmit is attached, method is not POST,
    // action is missing/ungranted/cross-origin/fragment, target/enctype is present,
    // submitter overrides formaction/formmethod/formtarget/formenctype, or <base> redirects.
    same("adding onSubmit to the granted form", patch([["listen", 991, 0, 0, "submit", ""]]), null);
    form.requestSubmit(go);
    same("form with onSubmit prevents native navigation even when action is granted", lastPrevented(), "submit:true");
    r = take();
    check("and delivers the submit record", r !== null && r.type === "submit" && r.id === 991, JSON.stringify(r));
    same("removing onSubmit from the granted form", patch([["unlisten", 991, 0, 0, "submit", ""]]), null);
    // Case-insensitive method="POST" is allowed; omitted or GET method is blocked.
    form.setAttribute("method", "POST");
    form.requestSubmit(go);
    same("case-insensitive POST method is allowed", lastPrevented(), "submit:false");
    form.setAttribute("method", "get");
    form.requestSubmit(go);
    same("non-POST method=get is blocked", lastPrevented(), "submit:true");
    form.removeAttribute("method");
    form.requestSubmit(go);
    same("omitted method is blocked", lastPrevented(), "submit:true");
    form.setAttribute("method", "post");
    // Missing, empty, ungranted, cross-origin, or fragment action is blocked.
    form.removeAttribute("action");
    form.requestSubmit(go);
    same("missing action is blocked", lastPrevented(), "submit:true");
    for (const badAct of ["", "/ungranted", "/api/send", "https://evil.test/memory", "//evil.test/memory", "/memory#frag", "/memory?", "/memory/../admin"]) {
      form.setAttribute("action", badAct);
      form.requestSubmit(go);
      same("bad action blocked: " + badAct, lastPrevented(), "submit:true");
    }
    form.setAttribute("action", "/memory");
    // Form target / enctype tampering is blocked.
    form.setAttribute("target", "_blank");
    form.requestSubmit(go);
    same("form target=_blank is blocked", lastPrevented(), "submit:true");
    form.removeAttribute("target");
    form.setAttribute("enctype", "multipart/form-data");
    form.requestSubmit(go);
    same("form enctype tampering is blocked", lastPrevented(), "submit:true");
    form.removeAttribute("enctype");
    // Submitter overrides: ungranted formaction, formmethod=get, formtarget, formenctype are blocked.
    for (const badFa of ["", "/ungranted", "https://evil.test/memory", "/memory#frag"]) {
      go.setAttribute("formaction", badFa);
      form.requestSubmit(go);
      same("submitter bad formaction blocked: " + badFa, lastPrevented(), "submit:true");
    }
    go.removeAttribute("formaction");
    go.setAttribute("formmethod", "");
    form.requestSubmit(go);
    same("submitter empty formmethod is blocked", lastPrevented(), "submit:true");
    go.setAttribute("formmethod", "get");
    form.requestSubmit(go);
    same("submitter formmethod=get is blocked", lastPrevented(), "submit:true");
    go.setAttribute("formmethod", "dialog");
    form.requestSubmit(go);
    same("submitter formmethod=dialog is blocked", lastPrevented(), "submit:true");
    go.removeAttribute("formmethod");
    go.setAttribute("formtarget", "_blank");
    form.requestSubmit(go);
    same("submitter formtarget=_blank is blocked", lastPrevented(), "submit:true");
    go.removeAttribute("formtarget");
    go.setAttribute("formenctype", "multipart/form-data");
    form.requestSubmit(go);
    same("submitter formenctype tampering is blocked", lastPrevented(), "submit:true");
    go.removeAttribute("formenctype");
    // Cross-origin <base> redirecting a relative action is blocked.
    const formBase = document.createElement("base");
    formBase.href = "https://evil.test/";
    document.head.append(formBase);
    form.requestSubmit(go);
    same("cross-origin <base> redirect is blocked", lastPrevented(), "submit:true");
    formBase.remove();
    // Synthetic non-SubmitEvent fails closed (check lastPrevented, since
    // document's submit listener always prevents after the membrane runs).
    const syn = new Event("submit", { bubbles: true, cancelable: true });
    form.dispatchEvent(syn);
    same("synthetic non-SubmitEvent is blocked", lastPrevented(), "submit:true");
    // Untrusted synthetic SubmitEvent fails closed (only trusted submits pass).
    const synSubmit = new SubmitEvent("submit", { bubbles: true, cancelable: true, submitter: go });
    form.dispatchEvent(synSubmit);
    same("synthetic SubmitEvent is untrusted", synSubmit.isTrusted, false);
    same("synthetic untrusted SubmitEvent is blocked", lastPrevented(), "submit:true");
    same("the posting form goes", patch([["remove", 991, 0, 0, "", ""]]), null);
  }
  // A button outside its form names it with `form`, rooted as an id is:
  // its click submits that form, and a form attribute is a button's alone.
  {
    takeAll();
    const made = patch([
      ["create", 995, 0, 0, "form", ""],
      ["attr", 995, 0, 0, "id", "edit"],
      ["listen", 995, 0, 0, "submit", ""],
      ["create", 996, 0, 0, "button", ""],
      ["attr", 996, 0, 0, "name", "action"],
      ["attr", 996, 0, 0, "type", "submit"],
      ["attr", 996, 0, 0, "form", "edit"],
      ["attr", 996, 0, 0, "value", "approve"],
      ["insert", 995, 0, 0, "", ""],
      ["insert", 996, 0, 0, "", ""],
    ]);
    const foot = root.lastElementChild;
    check("a form and a button outside it mount", made === null && foot.localName === "button", made + " " + (foot && foot.outerHTML));
    same("the button's form is rooted as the form's id is", foot.getAttribute("form"), "lsc-app-edit");
    same("the button's name stays unprefixed", foot.getAttribute("name"), "action");
    same("the button's value is set", foot.getAttribute("value"), "approve");
    same("a button's value updates", patch([["attr", 996, 0, 0, "value", "reject"]]), null);
    same("the button's updated value is set", foot.getAttribute("value"), "reject");
    check("and names the form", foot.form !== null && foot.form.id === "lsc-app-edit", String(foot.form));
    foot.click();
    r = take();
    check("a click on it is the form's submit record", r !== null && r.type === "submit" && r.id === 995 && take() === null, JSON.stringify(r));
    same("and never navigates", lastPrevented(), "submit:true");
    refusedAs("form on a non-button is refused", patch([["attr", 995, 0, 0, "form", "edit"]]));
    refusedAs("a button's form must name an id", patch([["attr", 996, 0, 0, "form", "1 bad"]]));
    refusedAs("a button's name must be a field name", patch([["attr", 996, 0, 0, "name", "bad name"]]));
    refusedAs("required on a button is still refused", patch([["attr", 996, 0, 0, "required", ""]]));
    refusedAs("autocomplete on a button is still refused", patch([["attr", 996, 0, 0, "autocomplete", "off"]]));
    refusedAs("the value op on a button is still refused", patch([["value", 996, 0, 0, "", "x"]]));
    // A form takes a name, rooted as an id is, an autocomplete of on
    // or off alone, and a bare novalidate; each updates and clears in place.
    const editForm = foot.form;
    same("a form's name is set", patch([["attr", 995, 0, 0, "name", "edit"]]), null);
    same("a form's name is rooted", editForm.getAttribute("name"), "lsc-app-edit");
    same("a form's autocomplete is set", patch([["attr", 995, 0, 0, "autocomplete", "off"]]), null);
    same("the form reads autocomplete off", editForm.getAttribute("autocomplete"), "off");
    same("a form's autocomplete updates", patch([["attr", 995, 0, 0, "autocomplete", "on"]]), null);
    same("the form reads autocomplete on", editForm.getAttribute("autocomplete"), "on");
    same("a form's novalidate is set", patch([["attr", 995, 0, 0, "novalidate", ""]]), null);
    same("the form does not validate", editForm.noValidate, true);
    refusedAs("a form's autocomplete is on or off", patch([["attr", 995, 0, 0, "autocomplete", "email"]]));
    refusedAs("a form's autocomplete takes no token list", patch([["attr", 995, 0, 0, "autocomplete", "shipping postal-code"]]));
    refusedAs("required on a form is still refused", patch([["attr", 995, 0, 0, "required", ""]]));
    refusedAs("novalidate takes no value", patch([["attr", 995, 0, 0, "novalidate", "x"]]));
    refusedAs("novalidate on a button is refused", patch([["attr", 996, 0, 0, "novalidate", ""]]));
    refusedAs("a form's name must be a field name", patch([["attr", 995, 0, 0, "name", "bad name"]]));
    same("a refused patch leaves the form's autocomplete", editForm.getAttribute("autocomplete"), "on");
    same("a form's attributes clear", patch([["clear", 995, 0, 0, "autocomplete", ""], ["clear", 995, 0, 0, "novalidate", ""], ["clear", 995, 0, 0, "name", ""]]), null);
    check("and are gone", !editForm.hasAttribute("autocomplete") && !editForm.hasAttribute("name") && editForm.noValidate === false, editForm.outerHTML);
    check("the button stays the form's", foot.form === editForm, String(foot.form));
    same("the button's form stays", foot.getAttribute("form"), "lsc-app-edit");
    same("the button's name stays", foot.getAttribute("name"), "action");
    same("the form and its button go", patch([["remove", 996, 0, 0, "", ""], ["remove", 995, 0, 0, "", ""]]), null);
  }
  // A select whose option sits in a titled optgroup, and a color input.
  {
    const made = patch([
      ["create", 1101, 0, 0, "select", ""],
      ["attr", 1101, 0, 0, "aria-label", "Size"],
      ["create", 1102, 0, 0, "optgroup", ""],
      ["attr", 1102, 0, 0, "label", "Small"],
      ["attr", 1102, 0, 0, "disabled", ""],
      ["create", 1103, 0, 0, "option", ""],
      ["attr", 1103, 0, 0, "value", "s"],
      ["insert", 1101, 0, 0, "", ""],
      ["insert", 1102, 1101, 0, "", ""],
      ["insert", 1103, 1102, 0, "", ""],
      ["create", 1104, 0, 0, "input", ""],
      ["attr", 1104, 0, 0, "type", "color"],
      ["attr", 1104, 0, 0, "aria-label", "Accent"],
      ["insert", 1104, 0, 0, "", ""],
    ]);
    same("a select with an optgroup and a color input mount", made, null);
    const group = root.querySelector("optgroup");
    check("the optgroup holds its label and its option", group !== null && group.label === "Small" && group.disabled && group.querySelector("option") !== null, group && group.outerHTML);
    same("the color input's type is color", root.lastElementChild.type, "color");
    same("a value naming an option in a group", patch([["value", 1101, 0, 0, "", "s"]]), null);
    same("the browser finds it inside the group", group.parentElement.value, "s");
    same("they go", patch([["remove", 1104, 0, 0, "", ""], ["remove", 1101, 0, 0, "", ""]]), null);
  }
  // Two forms side by side. A submit button nested inside the first (as a
  // slot's kid sits where its parent places it) whose `form` names the
  // second submits the second, not the one around it. A submit button
  // inside the second whose `form` names no form has no form owner, so it
  // submits nothing, and not the form around it either.
  {
    takeAll();
    const made = patch([
      ["create", 997, 0, 0, "form", ""],
      ["attr", 997, 0, 0, "id", "first"],
      ["listen", 997, 0, 0, "submit", ""],
      ["create", 998, 0, 0, "div", ""],
      ["create", 999, 0, 0, "button", ""],
      ["attr", 999, 0, 0, "type", "submit"],
      ["attr", 999, 0, 0, "form", "second"],
      ["insert", 999, 998, 0, "", ""],
      ["insert", 998, 997, 0, "", ""],
      ["create", 1000, 0, 0, "form", ""],
      ["attr", 1000, 0, 0, "id", "second"],
      ["listen", 1000, 0, 0, "submit", ""],
      ["create", 1001, 0, 0, "button", ""],
      ["attr", 1001, 0, 0, "type", "submit"],
      ["attr", 1001, 0, 0, "form", "nowhere"],
      ["insert", 1001, 1000, 0, "", ""],
      ["insert", 997, 0, 0, "", ""],
      ["insert", 1000, 0, 0, "", ""],
    ]);
    check("two forms and their buttons mount", made === null, String(made));
    const nested = root.querySelector("#lsc-app-first button");
    const stray = root.querySelector("#lsc-app-second button");
    check("the buttons are found", nested !== null && stray !== null);
    check("a nested button's form names the other form", nested.form !== null && nested.form.id === "lsc-app-second", String(nested.form));
    nested.click();
    r = take();
    check("its click is the named form's submit record", r !== null && r.type === "submit" && r.id === 1000 && take() === null, JSON.stringify(r));
    same("and never navigates", lastPrevented(), "submit:true");
    check("a form id with no form leaves no form owner, not the form around it", stray.form === null, String(stray.form));
    stray.click();
    same("its click gives no record, for the form around it or any other", take(), null);
    same("the forms and buttons go", patch([1001, 1000, 999, 998, 997].map((id) => ["remove", id, 0, 0, "", ""])), null);
  }
  const key = (target, init) => target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  key(ta, { key: "Enter" });
  r = take();
  check("Enter on the draft is its key binding", r !== null && r.type === "keydown" && r.key === "Enter" && r.id === draftId, JSON.stringify(r));
  same("whose default is prevented at once", lastPrevented(), "keydown:true");
  key(ta, { key: "Enter", shiftKey: true });
  same("Shift+Enter is not Enter", take(), null);
  same("and keeps its newline", lastPrevented(), "keydown:false");
  key(ta, { key: "Enter", isComposing: true });
  same("Enter in an IME composition is no binding", take(), null);
  key(ta, { key: "Enter", repeat: true });
  same("a repeated Enter is no binding", take(), null);
  const mac = /Mac/.test(navigator.platform);
  const mod = mac ? { metaKey: true } : { ctrlKey: true };
  key(ta, { key: "k", code: "KeyK", ...mod });
  r = take();
  check("Mod+k bubbles to the page's binding", r !== null && r.key === "Mod+k" && r.id === 1 && r.ctrl === !mac && r.meta === mac, JSON.stringify(r));
  key(ta, { key: "л", code: "KeyK", ...mod });
  r = take();
  check("on a non-Latin layout Mod+k is the physical K", r !== null && r.key === "Mod+k", JSON.stringify(r));
  key(ta, { key: "k", code: "KeyK" });
  same("k alone is no binding", take(), null);
  const boxEl = root.querySelector('input[type="checkbox"]');
  boxEl.click();
  r = take();
  check("a checkbox's change carries its state", r !== null && r.type === "change" && r.checked === true, JSON.stringify(r));
  const select = root.querySelector("select");
  select.value = "a";
  select.dispatchEvent(new Event("change", { bubbles: true }));
  r = take();
  check("a select's change carries its value", r !== null && r.type === "change" && r.value === "a", JSON.stringify(r));
  takeAll();

  // Controlled values.
  const render = (text) => {
    const got = patch(R["value:" + text]);
    if (got !== null) throw new Error("render " + text + ": " + got);
  };
  const type = (text) => {
    ta.focus();
    if (!document.execCommand("insertText", false, text)) {
      ta.setRangeText(text, ta.selectionStart, ta.selectionEnd, "end");
      ta.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }));
    }
  };
  const enter = () => key(ta, { key: "Enter" });
  const reset = () => {
    takeAll();
    render("zz");
    render("");
    takeAll();
    if (ta.value !== "") throw new Error("the draft did not reset: " + ta.value);
  };
  const inputs = (rs) => rs.filter((x) => x.type === "input").map((x) => x.value);
  // The app's loop: take one record, then render the model's text.
  let model = "";
  const sent = [];
  const step = () => {
    const e = take();
    if (e === null) return null;
    if (e.type === "input") model = e.value;
    if (e.type === "keydown" && e.key === "Enter") {
      sent.push(model);
      model = "";
    }
    render(model);
    return e;
  };

  reset();
  type("a");
  step();
  type("b");
  r = take();
  type("c");
  render("a");
  same("a rejected edit snaps back while typing in flight is kept", ta.value, "ac");
  r = take();
  same("and the waiting record says what the field holds", r && r.value, "ac");

  reset();
  model = "";
  sent.length = 0;
  type("h");
  type("i");
  step();
  step();
  enter();
  type("x");
  same("typed after Enter, before the render", ta.value, "hix");
  step();
  same("text typed right after Enter, with the render after the next key, never brings the sent text back", ta.value, "x");
  same("the caret ends after the replayed key", ta.selectionStart, 1);
  r = step();
  same("the record taken next carries what the field holds", r && r.value, "x");
  same("the sent text", sent.join("|"), "hi");

  for (const [name, before, after] of [
    ["non-ASCII text", "こんにちは", "日本"],
    ["an astral character", "héllo😀", "😀"],
  ]) {
    reset();
    model = "";
    sent.length = 0;
    type(before);
    step();
    enter();
    type(after);
    step();
    same("the same with " + name, ta.value, after);
    step();
    same("the same with " + name + ", sent", sent.join("|"), before);
  }

  reset();
  model = "";
  sent.length = 0;
  type("h");
  type("i");
  step();
  step();
  enter();
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  key(ta, { key: "Enter", isComposing: true });
  type("日本");
  step();
  same("during an IME composition nothing is written", ta.value, "hi日本");
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日本" }));
  same("the same with an IME composition, once it ends", ta.value, "日本");
  r = step();
  check("and Enter inside the composition was no binding", r !== null && r.type === "input" && r.value === "日本" && r.composing === true, JSON.stringify(r));
  r = step();
  check(
    "the composition's end gives one closing record: its text, not composing",
    r !== null && r.type === "input" && r.value === "日本" && r.composing === false && r.inputType === "insertCompositionText" && r.selStart === 6,
    JSON.stringify(r),
  );
  same("and nothing more waits after the closing record", take(), null);

  // The same, with the app taking the composition's records before it
  // ends, as U4 does: the record it takes carries the replayed text, and
  // the composition's next edit is made to that text.
  reset();
  model = "";
  sent.length = 0;
  type("h");
  type("i");
  step();
  step();
  enter();
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("日本");
  step();
  same("an IME composition the app takes from: nothing is written", ta.value, "hi日本");
  r = step();
  same("the record taken during it carries the replayed text", r && r.value, "日本");
  type("語");
  r = step();
  same("and the composition's next edit is made to that text", r && r.value, "日本語");
  same("still nothing is written", ta.value, "hi日本語");
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日本語" }));
  same("the same with an IME composition the app takes from, once it ends", ta.value, "日本語");
  same("the caret ends after the composition", ta.selectionStart, 3);
  same("the same, sent once", sent.join("|"), "hi");
  r = step();
  check(
    "the closing record carries the composition's text, not composing",
    r !== null && r.type === "input" && r.value === "日本語" && r.composing === false && r.selStart === 9 && r.selEnd === 9,
    JSON.stringify(r),
  );
  same("and nothing more waits", take(), null);

  // The same, where the composition's last edit has no input event before
  // its end, as some browsers order them: the end makes that edit to the
  // held text too, and the closing record carries it; the late input
  // event, with the same text, gives no record of its own.
  reset();
  model = "";
  sent.length = 0;
  type("h");
  type("i");
  step();
  step();
  enter();
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("日本");
  step();
  ta.value = "hi日本語";
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日本語" }));
  same("a composition's last edit, with no input event before its end, is made to the held text", ta.value + " " + ta.selectionStart, "日本語 3");
  ta.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: "日本語" }));
  r = step();
  same("the composition's own record comes first", r && r.value, "日本");
  r = step();
  same("and its closing record carries it", r && r.value + " " + r.composing + " " + r.selStart, "日本語 false 9");
  same("which the renders keep", ta.value, "日本語");
  same("the same, sent once", sent.join("|"), "hi");
  same("and nothing more waits", take(), null);

  reset();
  model = "";
  sent.length = 0;
  type("hello");
  step();
  enter();
  ta.setSelectionRange(1, 4);
  type("a");
  same("a selection typed over", ta.value, "hao");
  step();
  same("the same with a selection typed over", ta.value, "a");
  step();
  same("the same with a selection typed over, sent", sent.join("|"), "hello");

  reset();
  model = "";
  sent.length = 0;
  type("a");
  enter();
  type("b");
  enter();
  type("c");
  same("several sends typed ahead of the renders", ta.value, "abc");
  const seen = [];
  while (step() !== null) seen.push(ta.value);
  same("the same with several resets queued", ta.value, "c");
  same("the same with several resets queued, sent", sent.join("|"), "a|b");
  same("no sent text comes back", seen.join("|"), "abc|bc|bc|c|c");
  reset();

  // Caret and selection reads (the caret design's read half): an input
  // record of a text field carries its selection after the edit, which
  // the caret runtime reads in the browser's UTF-16 units and hands out in
  // UTF-8 bytes of the record's value (Q1), whether it is backward, and the
  // edit's inputType; a waiting record's selection moves through the
  // replay with its value (Q2 item 2, Q5).
  const sel = (x) => (x === null ? "null" : [x.value, x.selStart, x.selEnd, x.selBack, x.inputType].join(" "));
  model = "";
  sent.length = 0;
  type("hi");
  same("typing: the caret after the text, and insertText", sel(take()), "hi 2 2 false insertText");
  render("hi");
  ta.setSelectionRange(1, 1);
  type("a");
  same("typing mid-text: the caret after the typed character", sel(take()), "hai 2 2 false insertText");
  ta.setSelectionRange(2, 2);
  document.execCommand("delete");
  same("Backspace: the caret where the character was, and deleteContentBackward", sel(take()), "hi 1 1 false deleteContentBackward");
  ta.setSelectionRange(0, 0);
  document.execCommand("forwardDelete");
  same("Delete: the caret stays, and deleteContentForward", sel(take()), "i 0 0 false deleteContentForward");
  reset();
  type("😀a");
  same("an astral character counts four bytes", sel(take()), "😀a 5 5 false insertText");
  ta.setSelectionRange(0, 3, "backward");
  ta.dispatchEvent(new InputEvent("input", { bubbles: true }));
  same("a backward selection reads backward; an event with no inputType gives none", sel(take()), "😀a 0 5 true ");
  ta.setSelectionRange(2, 3, "forward");
  ta.dispatchEvent(new Event("input", { bubbles: true }));
  same("a plain Event from a script: the selection, and no inputType", sel(take()), "😀a 4 5 false ");
  reset();
  type("hé");
  same("é is one UTF-16 unit and two bytes", sel(take()), "hé 3 3 false insertText");
  ta.setSelectionRange(1, 2);
  ta.dispatchEvent(new InputEvent("input", { bubbles: true }));
  same("a range over é", sel(take()), "hé 1 3 false ");
  reset();
  type("＋4");
  same("a full-width plus is one UTF-16 unit and three bytes", sel(take()), "＋4 4 4 false insertText");
  ta.setSelectionRange(1, 1);
  type("5");
  same("typing after a full-width plus", sel(take()), "＋54 4 4 false insertText");
  reset();
  // The conversion and Q1's snap, on what a browser rarely gives: the
  // caret runtime's `bytes` itself, which `$pageTake` calls, on UTF-16
  // offsets into a text (each row: the text, the offsets, backward, and the
  // bytes it gives, or null).
  const bytesOf = (s, a, z, back) => {
    const q = $cRun.bytes(s, [a, z, back, ""]);
    return q === null ? "null" : q.join(" ");
  };
  for (const [s, a, z, back, want] of [
    ["hello", 2, 4, false, "2 4 false"],
    ["hello", 5, 5, false, "5 5 false"],
    ["héllo", 2, 2, false, "3 3 false"],
    ["héllo", 1, 2, false, "1 3 false"],
    ["＋44", 1, 1, false, "3 3 false"],
    ["＋44", 3, 3, false, "5 5 false"],
    ["a😀b", 3, 3, false, "5 5 false"],
    ["a😀b", 4, 4, false, "6 6 false"],
    ["a😀b", 1, 3, true, "1 5 true"],
    // Inside a surrogate pair: a start goes to the character's start, a
    // non-empty range's end to its end, an empty range stays at its start.
    ["a😀b", 2, 2, false, "1 1 false"],
    ["a😀b", 0, 2, false, "0 5 false"],
    ["a😀b", 2, 4, false, "1 6 false"],
    // A lone surrogate is the three bytes of the U+FFFD it becomes.
    ["a\ud83d", 2, 2, false, "4 4 false"],
    // Past the end: the end. An end before the start: the start.
    ["ab", 5, 7, false, "2 2 false"],
    ["ab", 1, 9, false, "1 2 false"],
    ["abcd", 3, 1, false, "3 3 false"],
    // An empty range is forward.
    ["abcd", 2, 2, true, "2 2 false"],
    ["", 0, 0, false, "0 0 false"],
    // A negative offset: none.
    ["ab", 1, -1, false, "null"],
    ["ab", -1, 1, false, "null"],
    ["ab", -1, -1, true, "null"],
  ]) {
    same("the bytes of " + JSON.stringify(s) + " " + a + ".." + z + (back ? " backward" : ""), bytesOf(s, a, z, back), want);
  }
  // A render while records wait: each record's selection moves with its
  // value through the replay, after its own edit.
  type("a");
  step();
  type("b");
  type("c");
  render("Xa");
  same("the replay keeps the typing", ta.value + " " + ta.selectionStart, "Xabc 4");
  same("the first waiting record's selection moves with its value", sel(take()), "Xab 3 3 false insertText");
  same("and the second's", sel(take()), "Xabc 4 4 false insertText");
  reset();
  type("a");
  step();
  ta.setSelectionRange(0, 0);
  type("Z");
  ta.setSelectionRange(1, 2, "backward");
  ta.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertReplacementText" }));
  render("a!");
  same("a replay around text the app added", ta.value, "Za!");
  same("a caret before the app's change stays", sel(take()), "Za! 1 1 false insertText");
  same("a backward range keeps its characters and direction", sel(take()), "Za! 1 2 true insertReplacementText");
  reset();
  // During a composition the record's selection is in the text the record
  // carries, made to the held text, as its value is.
  type("hi");
  step();
  enter();
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("日本");
  step();
  same("the field still shows the old text with the composition", ta.value + " " + ta.selectionStart, "hi日本 4");
  r = take();
  same("the composition's record: its selection in the replayed text", sel(r), "日本 6 6 false insertText");
  type("語");
  same("the composition's next edit, made to the held text, with its selection", sel(take()), "日本語 9 9 false insertText");
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日本" }));
  takeAll();
  reset();

  // Selection writes (the caret design's write half): a `range` patch, the
  // app's `selection:` in UTF-8 bytes of the `value` patch after it, the
  // end first when backward, is put after that value (Q2 Option 1) on the
  // focused field: when the value is written, or when the pair differs
  // from the last one given while no edit of the field waited, put or not
  // (Q2 item 3, Thought experiment 1). Waiting records' edits win over it
  // (Q2 item 2); a field that composes holds it for the composition's end,
  // which closes with one input record (Q4).
  const put = (text, range) => {
    const got = patch([["range", draftId, 0, 0, "", range], ["value", draftId, 0, 0, "", text]]);
    if (got !== null) throw new Error("put " + text + " " + range + ": " + got);
  };
  const shown = (f) => [f.value, f.selectionStart, f.selectionEnd, f.selectionDirection === "backward"].join(" ");
  // The caret runtime's own conversions: a byte offset into a text as a
  // UTF-16 offset (Q1's snap: inside a character, its start, or its end
  // when `late`; past the text, its end), and a range patch's value.
  for (const [t, b, late, want] of [
    ["hello", 2, false, 2],
    ["h\u00e9llo", 3, false, 2],
    ["h\u00e9llo", 2, false, 1],
    ["h\u00e9llo", 2, true, 2],
    ["\uff0b44", 3, false, 1],
    ["\uff0b44", 1, false, 0],
    ["\uff0b44", 1, true, 1],
    ["a\ud83d\ude00b", 5, false, 3],
    ["a\ud83d\ude00b", 3, false, 1],
    ["a\ud83d\ude00b", 3, true, 3],
    ["ab", 9, false, 2],
    ["", 0, false, 0],
  ]) {
    same("byte " + b + (late ? " late" : "") + " of " + JSON.stringify(t), $cAt(t, b, late), want);
  }
  for (const [w, want] of [
    ["3 4", "3,4,false"],
    ["4 3", "3,4,true"],
    ["3 3", "3,3,false"],
    ["0 0", "0,0,false"],
    ["3", "null"],
    ["", "null"],
    [" 3", "null"],
    ["3 ", "null"],
    ["3  4", "null"],
    ["-1 2", "null"],
    ["a b", "null"],
    ["all", "null"],
    [null, "null"],
  ]) {
    same("the range " + JSON.stringify(w), String($cRange(w)), want);
  }
  model = "";
  type("4");
  take();
  put("(4", "2 2");
  same("a range is put after the value it goes with", shown(ta), "(4 2 2 false");
  ta.setSelectionRange(0, 0);
  put("(4", "2 2");
  same("a render that repeats the last pair moves nothing", shown(ta), "(4 0 0 false");
  put("(4", "0 2");
  same("a new pair for the same value is put", shown(ta), "(4 0 2 false");
  put("(4", "2 0");
  same("the end first is backward", shown(ta), "(4 0 2 true");
  put("\uff0b4\u00e95", "6 6");
  same("bytes become the field's units", shown(ta), "\uff0b4\u00e95 3 3 false");
  put("\uff0b4\u00e95", "4 5");
  same("a range's end inside a character goes to its end", shown(ta), "\uff0b4\u00e95 2 3 false");
  put("a\ud83d\ude00b", "3 1");
  same("a backward range inside an astral character", shown(ta), "a\ud83d\ude00b 1 3 true");
  put("ab", "9 9");
  same("past the text, its end", shown(ta), "ab 2 2 false");
  same("a hand-built range is not refused", patch([["range", draftId, 0, 0, "", "all"], ["value", draftId, 0, 0, "", "ab"]]), null);
  same("and moves nothing", shown(ta), "ab 2 2 false");
  type("c");
  put("xy", "0 0");
  same("a waiting record's edit wins over the range", shown(ta), "xyc 3 3 false");
  same("which the record carries", sel(take()), "xyc 3 3 false insertText");
  put("xyc", "0 0");
  same("the range is put once the app has answered it", shown(ta), "xyc 0 0 false");
  document.getElementById("outside").focus();
  put("pq", "1 1");
  check("a range on a field without focus moves no focus", document.activeElement !== ta && ta.value === "pq", String(document.activeElement && document.activeElement.id));
  ta.focus();
  ta.setSelectionRange(2, 2);
  put("pq", "1 1");
  same("and is not kept: a later render of the same pair, with focus, moves nothing", shown(ta), "pq 2 2 false");
  put("pq", "0 1");
  same("a new pair, with focus, is put", shown(ta), "pq 0 1 false");
  // A render with no range forgets the last pair: the app gives R,
  // then none while the person moves the caret, then R again with the same
  // value, and R is put again.
  ta.setSelectionRange(2, 2);
  same("a render with no range", patch([["value", draftId, 0, 0, "", "pq"]]), null);
  same("moves nothing", shown(ta), "pq 2 2 false");
  put("pq", "0 1");
  same("the same pair given after a render with no range is put again", shown(ta), "pq 0 1 false");
  // Waiting records win even when their edits give back the text the app
  // knows: Backspace, then the same letter again, neither taken. The value
  // is the app's own, so the membrane replays nothing, yet the records'
  // caret stands.
  ta.setSelectionRange(2, 2);
  document.execCommand("delete");
  type("q");
  put("pq", "0 0");
  same("waiting records that give back the known text win over a new range", shown(ta), "pq 2 2 false");
  same("the first of them", sel(take()), "p 1 1 false deleteContentBackward");
  same("the second of them", sel(take()), "pq 2 2 false insertText");
  put("pq", "0 0");
  same("the range is put once the app has answered them", shown(ta), "pq 0 0 false");
  // Thought experiment 4: a range, then the value, then focus in one
  // render: the range came while the field had no focus, so it is not put.
  document.activeElement.blur();
  same("a range, a value and focus", patch([["range", draftId, 0, 0, "", "0 0"], ["value", draftId, 0, 0, "", "focus me"], ["focus", draftId, 0, 0, "", ""]]), null);
  check("focus goes to the field, the range not put", document.activeElement === ta && ta.selectionStart !== 0, shown(ta));
  takeAll();
  reset();

  // Q4: a range given while the field composes waits for the composition's
  // end; its closing record carries the field's text and selection, not
  // composing, and a late input event with that text gives no record.
  type("hi");
  take();
  put("hi", "2 2");
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("\u65e5");
  r = take();
  check("an edit while composing says so", r !== null && r.composing === true && r.value === "hi\u65e5", JSON.stringify(r));
  put("hi\u65e5", "0 2");
  same("a range while composing is held", shown(ta), "hi\u65e5 3 3 false");
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "\u65e5" }));
  same("and put at its end", shown(ta), "hi\u65e5 0 2 false");
  r = take();
  check(
    "the closing record: the text and the selection, not composing",
    r !== null && r.type === "input" && r.value === "hi\u65e5" && r.composing === false && r.selStart === 0 && r.selEnd === 2 && r.inputType === "insertCompositionText",
    JSON.stringify(r),
  );
  ta.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: "\u65e5" }));
  same("a late input event with the closing record's text gives none", take(), null);
  ta.setSelectionRange(5, 5);
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("\u672c");
  take();
  put("hi\u65e5\u672c", "0 2");
  ta.value = "hi\u65e5\u672c\u8a9e";
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "\u672c\u8a9e" }));
  same("a commit that changes the text after its last input event: the caret after it, not the range", shown(ta), "hi\u65e5\u672c\u8a9e 5 5 false");
  r = take();
  same("its closing record", r && [r.value, r.selStart, r.composing].join(" "), "hi\u65e5\u672c\u8a9e 11 false");
  ta.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  type("x");
  take();
  put("hi\u65e5\u672c\u8a9ex", "0 0");
  type("y");
  take();
  ta.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "xy" }));
  same("an edit after the app's range while composing: the range gives way", shown(ta), "hi\u65e5\u672c\u8a9exy 7 7 false");
  r = take();
  same("its closing record", r && [r.value, r.selStart, r.composing].join(" "), "hi\u65e5\u672c\u8a9exy 13 false");
  ta.value = "hi\u65e5\u672c\u8a9exy!";
  ta.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "!" }));
  r = take();
  same("an input event after it with other text is a record", r && [r.value, r.composing].join(" "), "hi\u65e5\u672c\u8a9exy! false");
  takeAll();
  reset();

  // Q8, Option 0, pinned (Test plan item 2.7): once the app has taken a
  // field's edit, a render whose value differs from that edit's text
  // writes it, with or without a range; a model that does not change
  // leaves typing no record has reached yet.
  type("12");
  take();
  put("12", "2 2");
  type("x");
  take();
  same("a refused character", patch([["value", draftId, 0, 0, "", "12"]]), null);
  same("goes on the next render, the caret where it was among the rest", shown(ta), "12 2 2 false");
  type("x");
  take();
  put("12", "1 1");
  same("with a range, the range as well", shown(ta), "12 1 1 false");
  reset();
  type("1.");
  take();
  same("an app that keeps a parsed number", patch([["value", draftId, 0, 0, "", "1"]]), null);
  same("writes a half-typed 1. back as 1 (Thought experiment 9)", shown(ta), "1 1 1 false");
  reset();
  patch([["value", draftId, 0, 0, "", "keep"]]);
  ta.focus();
  ta.setSelectionRange(4, 4);
  type("s");
  take();
  patch([["value", draftId, 0, 0, "", "keep"]]);
  same("an app that listens and keeps its value still takes each keystroke back (Thought experiment 11)", shown(ta), "keep 4 4 false");
  takeAll();
  reset();
  {
    const field = (id, type, listen, model) => [
      ["create", id, 0, 0, "input", ""],
      ["attr", id, 0, 0, "type", type],
      ["listen", id, 0, 0, listen, ""],
      ["insert", id, 0, 0, "", ""],
      ["value", id, 0, 0, "", model],
    ];
    same("a url, an email and a change-only field", patch([...field(3090, "url", "input", ""), ...field(3091, "email", "input", ""), ...field(3092, "text", "change", "ab")]), null);
    const el = (id) => $mGet($mById, id).node;
    const putOn = (id, text, range) => patch([["range", id, 0, 0, "", range], ["value", id, 0, 0, "", text]]);
    el(3090).focus();
    same("a url with a leading space and a range", putOn(3090, " x.io", "1 3"), null);
    same("its range moves with the trim", shown(el(3090)), "x.io 0 2 false");
    same("a url with a carriage return", putOn(3090, "x\r.io", "3 3"), null);
    same("its range keeps its place in what is left", shown(el(3090)), "x.io 2 2 false");
    el(3091).focus();
    same("an email with a range is not refused", putOn(3091, "a@b.c", "1 1"), null);
    check("and has no selection to put", el(3091).value === "a@b.c" && el(3091).selectionStart === null, String(el(3091).selectionStart));
    const ch = el(3092);
    ch.focus();
    ch.setSelectionRange(2, 2);
    ch.setRangeText("c", 2, 2, "end");
    ch.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "c" }));
    same("a change-only field: a render with its model unchanged", patch([["value", 3092, 0, 0, "", "ab"]]), null);
    same("leaves the typing its change record will carry", ch.value, "abc");
    same("the three go", patch([3090, 3091, 3092].map((id) => ["remove", id, 0, 0, "", ""])), null);
    takeAll();
  }

  // Layers. The browser fires `toggle` and `close` in a task of its
  // own, after the change: each check waits for the event it is about.
  const outside = document.getElementById("outside");
  const opener = byId("opener");
  const menu = byId("menu");
  const menuId = idOf(R.mount, "id", "menu");
  const isOpen = (el) => el.matches(":popover-open");
  const toggles = [];
  menu.addEventListener("toggle", (e) => toggles.push(e.newState));
  const closedSince = (k) => until(() => toggles.slice(k).includes("closed"));
  opener.focus();
  same("showPopover", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
  check("opens the popover, focus inside it", isOpen(menu) && menu.contains(document.activeElement), document.activeElement && document.activeElement.outerHTML);
  same("showPopover on an open popover does nothing", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
  let k = toggles.length;
  outside.focus();
  r = take();
  check("a non-modal layer closes when Tab leaves it", !isOpen(menu) && r !== null && r.type === "toggle" && r.checked === false && r.id === menuId, JSON.stringify(r));
  check("the browser fires its own toggle", await closedSince(k), toggles.join(","));
  same("which is no second record", take(), null);
  // An item the browser focuses as the popover shows.
  same("an autofocus item in it", patch([
    ["create", 970, 0, 0, "button", ""],
    ["attr", 970, 0, 0, "autofocus", ""],
    ["insert", 970, menuId, 0, "", ""],
  ]), null);
  same("a model that ignores the close", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
  check("opens it again", isOpen(menu));
  // U4: focus was on the page's own button, outside the root,
  // and a layer the view opens leaves it there, autofocus or not.
  check("and leaves focus outside the root", document.activeElement === outside, document.activeElement && document.activeElement.outerHTML);
  same("the item goes", patch([["remove", 970, 0, 0, "", ""]]), null);
  // A popover the view opens in it, with an `autofocus` item: focus goes
  // back outside, and that closes neither, nor makes a record.
  same("a popover in it, with an autofocus item, opened", patch([
    ["create", 971, 0, 0, "div", ""],
    ["attr", 971, 0, 0, "popover", "auto"],
    ["create", 972, 0, 0, "button", ""],
    ["attr", 972, 0, 0, "autofocus", ""],
    ["insert", 972, 971, 0, "", ""],
    ["insert", 971, menuId, 0, "", ""],
    ["showPopover", 971, 0, 0, "", ""],
  ]), null);
  check(
    "leaves focus outside and both open, with no record",
    document.activeElement === outside && isOpen(menu) && isOpen(menu.lastElementChild) && take() === null,
    document.activeElement && document.activeElement.outerHTML
  );
  same("it goes", patch([["remove", 971, 0, 0, "", ""]]), null);
  k = toggles.length;
  menu.hidePopover();
  check("the browser closes it", await closedSince(k), toggles.join(","));
  r = take();
  check("a popover the browser closes is a toggle record", r !== null && r.type === "toggle" && r.checked === false && r.id === menuId && take() === null, JSON.stringify(r));
  const show = [["showPopover", menuId, 0, 0, "", ""]];
  same("showPopover", patch(show), null);
  k = toggles.length;
  menu.hidePopover();
  same("an op that comes before the browser's toggle", patch(show), null);
  r = take();
  check("still gives the close, at once", r !== null && r.type === "toggle" && r.checked === false && r.id === menuId && take() === null, JSON.stringify(r));
  check("and opens it as the view says", isOpen(menu));
  await until(() => toggles.length > k);
  same("the toggle that follows is no record", take(), null);
  k = toggles.length;
  same("hidePopover", patch([["hidePopover", menuId, 0, 0, "", ""]]), null);
  check("closes it, and focus goes back", !isOpen(menu) && document.activeElement === outside, document.activeElement && document.activeElement.outerHTML);
  check("the browser fires its toggle", await closedSince(k), toggles.join(","));
  same("the membrane's own close is no record", take(), null);
  k = toggles.length;
  // A real click focuses the button first.
  opener.focus();
  opener.click();
  check("a popover the browser opens", await until(() => toggles.slice(k).includes("open")) && isOpen(menu), toggles.join(","));
  r = take();
  check("is a toggle record", r !== null && r.type === "toggle" && r.checked === true && r.id === menuId && take() === null, JSON.stringify(r));
  check("and takes focus", menu.contains(document.activeElement), document.activeElement && document.activeElement.outerHTML);
  outside.focus();
  r = take();
  check("so it closes when focus leaves it", !isOpen(menu) && r !== null && r.type === "toggle" && r.checked === false, JSON.stringify(r));
  await closedSince(k);
  takeAll();

  // When native light-dismiss flips `:popover-open` to false before
  // `toggle` fires and `focusout` then leaves for an outside focusable target
  // while `document.activeElement` is transiently `document.body`, `$mShutNow`
  // must clear `L.back` before `$mSyncLayer` so `$mGiveBack` never steals focus
  // back to the opener. Cover both general/menu-style and anchored auto-popovers.
  {
    same("a focusable item inside the menu", patch([
      ["create", 973, 0, 0, "button", ""],
      ["insert", 973, menuId, 0, "", ""],
    ]), null);
    const item = menu.lastElementChild;
    opener.focus();
    same("menu opens from opener", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
    item.focus();
    check("focus is on the menu item", isOpen(menu) && document.activeElement === item, document.activeElement && document.activeElement.outerHTML);
    k = toggles.length;
    // Blur to body so Chrome's `hidePopover()` does not itself focus `opener`,
    // matching native light-dismiss (`focusPreviousElement = false`) followed by
    // `mousedown`'s `focusout` while `document.activeElement === document.body`.
    item.blur();
    menu.hidePopover();
    check("native light-dismiss closed popover before toggle with body active", !isOpen(menu) && document.activeElement === document.body, document.activeElement && document.activeElement.outerHTML);
    item.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: outside }));
    check("menu opener does not steal focus during focusout after native close", document.activeElement !== opener, document.activeElement && document.activeElement.outerHTML);
    outside.focus();
    same("outside target keeps focus after menu light-dismiss focusout", document.activeElement, outside);
    r = take();
    check("menu reports one close toggle record", r !== null && r.type === "toggle" && r.checked === false && r.id === menuId && take() === null, JSON.stringify(r));
    check("menu native toggle arrives", await closedSince(k), toggles.join(","));
    same("menu native toggle is no second record", take(), null);

    // Non-focusable outside dismiss (`relatedTarget === null`, no outside focusout)
    // still returns focus to the opener when native `toggle` arrives.
    opener.focus();
    same("menu reopens from opener", patch([["showPopover", menuId, 0, 0, "", ""]]), null);
    item.focus();
    k = toggles.length;
    item.blur();
    menu.hidePopover();
    check("non-focusable light-dismiss toggle arrives", await closedSince(k), toggles.join(","));
    same("non-focusable light-dismiss still returns focus to opener", document.activeElement, opener);
    r = take();
    check("and reports close toggle once", r !== null && r.type === "toggle" && r.checked === false && r.id === menuId && take() === null, JSON.stringify(r));
    same("menu item removed", patch([["remove", 973, 0, 0, "", ""]]), null);
  }
  {
    same("anchored native auto-popover with summary trigger", patch([
      ["create", 974, 0, 0, "details", ""],
      ["attr", 974, 0, 0, "open", ""],
      ["create", 975, 0, 0, "summary", ""],
      ["attr", 975, 0, 0, "id", "dd-sum"],
      ["insert", 975, 974, 0, "", ""],
      ["insert", 974, 0, 0, "", ""],
      ["create", 976, 0, 0, "div", ""],
      ["attr", 976, 0, 0, "id", "dd-pop"],
      ["attr", 976, 0, 0, "popover", "auto"],
      ["attr", 976, 0, 0, "anchor", "dd-sum"],
      ["listen", 976, 0, 0, "toggle", ""],
      ["create", 977, 0, 0, "button", ""],
      ["attr", 977, 0, 0, "id", "dd-item"],
      ["insert", 977, 976, 0, "", ""],
      ["insert", 976, 0, 0, "", ""],
      ["create", 978, 0, 0, "button", ""],
      ["attr", 978, 0, 0, "id", "dd-out"],
      ["insert", 978, 0, 0, "", ""],
    ]), null);
    const ddSum = byId("dd-sum");
    const ddPop = byId("dd-pop");
    const ddItem = byId("dd-item");
    const ddOut = byId("dd-out");
    const ddToggles = [];
    ddPop.addEventListener("toggle", (e) => ddToggles.push(e.newState));
    const ddClosedSince = (n) => until(() => ddToggles.slice(n).includes("closed"));

    ddSum.focus();
    same("anchored popover opens from summary", patch([["showPopover", 976, 0, 0, "", ""]]), null);
    ddItem.focus();
    check("anchored popover open with focus on inside item", isOpen(ddPop) && document.activeElement === ddItem, document.activeElement && document.activeElement.outerHTML);
    let dk = ddToggles.length;
    ddItem.blur();
    ddPop.hidePopover();
    check("anchored popover native close before toggle with body active", !isOpen(ddPop) && document.activeElement === document.body, document.activeElement && document.activeElement.outerHTML);
    ddItem.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: ddOut }));
    check("summary opener does not steal focus during focusout after native close", document.activeElement !== ddSum, document.activeElement && document.activeElement.outerHTML);
    ddOut.focus();
    same("outside focusable target keeps focus after anchored popover focusout", document.activeElement, ddOut);
    r = take();
    check("anchored popover reports one close toggle record", r !== null && r.type === "toggle" && r.checked === false && r.id === 976 && take() === null, JSON.stringify(r));
    check("anchored popover native toggle arrives", await ddClosedSince(dk), ddToggles.join(","));
    same("anchored popover native toggle is no second record", take(), null);

    // View close (`giveBack = true`) on the anchored popover still restores focus to summary.
    ddSum.focus();
    same("anchored popover reopens from summary", patch([["showPopover", 976, 0, 0, "", ""]]), null);
    ddItem.focus();
    dk = ddToggles.length;
    same("anchored popover view hidePopover", patch([["hidePopover", 976, 0, 0, "", ""]]), null);
    same("anchored popover view close returns focus to summary", document.activeElement, ddSum);
    check("anchored popover view close toggle arrives", await ddClosedSince(dk), ddToggles.join(","));
    same("anchored popover view close is no record", take(), null);

    same("anchored popover fixtures removed", patch([
      ["remove", 978, 0, 0, "", ""],
      ["remove", 976, 0, 0, "", ""],
      ["remove", 974, 0, 0, "", ""],
    ]), null);

    // Container-anchored popover and container-owned popupOf: showPopover's
    // invoker source must resolve to the last drawn tabbable descendant of the
    // container outside the popover itself (never the container when it holds
    // focusable children), and view close of a container-owned popupOf without
    // place_at returns focus to the active field inside the container.
    same("container popover fixture mounts", patch([
      ["create", 981, 0, 0, "div", ""],
      ["attr", 981, 0, 0, "id", "cw-wrap"],
      ["create", 982, 0, 0, "input", ""],
      ["attr", 982, 0, 0, "id", "cw-in"],
      ["attr", 982, 0, 0, "type", "search"],
      ["insert", 982, 981, 0, "", ""],
      ["create", 983, 0, 0, "div", ""],
      ["attr", 983, 0, 0, "id", "cw-pop"],
      ["attr", 983, 0, 0, "popover", "auto"],
      ["attr", 983, 0, 0, "popupof", "cw-wrap"],
      ["create", 984, 0, 0, "a", ""],
      ["attr", 984, 0, 0, "id", "cw-hit"],
      ["attr", 984, 0, 0, "href", "#cw"],
      ["createText", 985, 0, 0, "", "Hit"],
      ["insert", 985, 984, 0, "", ""],
      ["insert", 984, 983, 0, "", ""],
      ["insert", 983, 981, 0, "", ""],
      ["insert", 981, 0, 0, "", ""],
    ]), null);
    const cwIn = byId("cw-in");
    const cwPop = byId("cw-pop");
    const cwHit = byId("cw-hit");
    cwIn.focus();
    same("container popupOf opens", patch([["showPopover", 983, 0, 0, "", ""]]), null);
    const cwSrc = typeof $mSource === "function" ? $mSource($mInfo(cwPop)) : null;
    check("container popupOf resolves inner input as showPopover source", cwSrc !== null && cwSrc.length === 1 && cwSrc[0].source === cwIn, cwSrc ? String(cwSrc[0] && cwSrc[0].source && cwSrc[0].source.id) : "no $mSource");
    cwHit.focus();
    same("container popupOf closes via view hidePopover", patch([["hidePopover", 983, 0, 0, "", ""]]), null);
    same("container popupOf view close returns focus to active input inside container", document.activeElement, cwIn);
    // An open sibling layer inside the same container anchor is skipped by
    // $mSource so a new popover does not pick a focusable inside that sibling
    // layer as its invoker source.
    same("sibling open layer mounts inside container anchor", patch([
      ["create", 987, 0, 0, "div", ""],
      ["attr", 987, 0, 0, "id", "cw-sib"],
      ["attr", 987, 0, 0, "popover", "manual"],
      ["create", 988, 0, 0, "button", ""],
      ["attr", 988, 0, 0, "id", "cw-sib-btn"],
      ["createText", 989, 0, 0, "", "Sib"],
      ["insert", 989, 988, 0, "", ""],
      ["insert", 988, 987, 0, "", ""],
      ["insert", 987, 981, 0, "", ""],
      ["showPopover", 987, 0, 0, "", ""],
    ]), null);
    const cwSibSrc = typeof $mSource === "function" ? $mSource($mInfo(cwPop)) : null;
    check("container anchor skips tabbables inside open sibling layer", cwSibSrc !== null && cwSibSrc.length === 1 && cwSibSrc[0].source === cwIn, cwSibSrc ? String(cwSibSrc[0] && cwSibSrc[0].source && cwSibSrc[0].source.id) : "no $mSource");
    same("sibling open layer removed", patch([["hidePopover", 987, 0, 0, "", ""], ["remove", 987, 0, 0, "", ""]]), null);
    // Container anchor with no drawn tabbable descendants resolves to the container itself.
    same("container popupOf switches to empty container anchor", patch([
      ["create", 986, 0, 0, "div", ""],
      ["attr", 986, 0, 0, "id", "cw-empty"],
      ["insert", 986, 0, 0, "", ""],
      ["attr", 983, 0, 0, "anchor", "cw-empty"],
    ]), null);
    const cwEmpty = byId("cw-empty");
    const cwEmptySrc = typeof $mSource === "function" ? $mSource($mInfo(cwPop)) : null;
    check("empty container anchor resolves to itself as showPopover source", cwEmptySrc !== null && cwEmptySrc.length === 1 && cwEmptySrc[0].source === cwEmpty, cwEmptySrc ? String(cwEmptySrc[0] && cwEmptySrc[0].source && cwEmptySrc[0].source.id) : "no $mSource");
    same("container popover fixture removed", patch([
      ["remove", 986, 0, 0, "", ""],
      ["remove", 981, 0, 0, "", ""],
    ]), null);
  }

  // A dialog's `close` waits for the next frame. Chrome runs this page
  // under a virtual time budget, whose clock stands still while a fetch is
  // pending: `pause` waits 20 ms of the real clock for the loopback
  // server's answer to `/pause`, and Chrome draws frames meanwhile.
  const untilDrawn = async (ok) => {
    for (let i = 0; i < 300 && !ok(); i++) await pause();
    return ok();
  };
  const dlg = byId("dlg");
  const dlgId = idOf(R.mount, "id", "dlg");
  const modal = [["showModal", dlgId, 0, 0, "", ""]];
  let closes = 0;
  dlg.addEventListener("close", () => closes++);
  const browserCloses = () => {
    if (typeof dlg.requestClose === "function") dlg.requestClose();
    else dlg.close();
  };
  opener.focus();
  same("showModal", patch(modal), null);
  check("opens the dialog as a modal, focus inside it", dlg.open && dlg.matches(":modal") && dlg.contains(document.activeElement));
  {
    // The root's clip leaves a layer whole: the top layer is outside it.
    // The page makes the root short, so the dialog is outside its box. The
    // hit aims at the dialog's button, not the dialog's own box: a hit on
    // its ::backdrop gives the dialog itself too.
    root.style.setProperty("height", "20px");
    const inner = dlg.querySelector("button");
    const d = inner === null ? dlg.getBoundingClientRect() : inner.getBoundingClientRect();
    const rr = root.getBoundingClientRect();
    const x = d.left + d.width / 2;
    const y = d.top + d.height / 2;
    const outsideRoot = x < rr.left || x > rr.right || y < rr.top || y > rr.bottom;
    check("the root's clip leaves the dialog whole, outside the root too", inner !== null && outsideRoot && inner.contains(document.elementFromPoint(x, y)), JSON.stringify([d, rr]));
    root.style.removeProperty("height");
  }
  same("showModal on an open dialog does nothing", patch(modal), null);
  browserCloses();
  check("the browser closes the dialog", await untilDrawn(() => closes === 1), closes);
  r = take();
  check("a dialog the browser closes is a close record", r !== null && r.type === "close" && r.id === dlgId && take() === null, JSON.stringify(r));
  same("and focus goes back to its opener", document.activeElement, opener);
  same("a model that ignores the close", patch(modal), null);
  check("opens it again", dlg.open);
  browserCloses();
  same("an op that comes before the browser's close", patch(modal), null);
  r = take();
  check("still gives the close, at once", r !== null && r.type === "close" && r.id === dlgId && take() === null, JSON.stringify(r));
  check("and opens it as the view says", dlg.open && dlg.contains(document.activeElement));
  await untilDrawn(() => closes === 2);
  same("the close that follows is no record", take(), null);
  const before = closes;
  same("close", patch([["close", dlgId, 0, 0, "", ""]]), null);
  check("the browser fires its close", await untilDrawn(() => closes > before), closes);
  check("closes it, no record, focus back", !dlg.open && take() === null && document.activeElement === opener);
  // U4: `showModal` moves focus itself, so with focus on the
  // page's own button, outside the root, the dialog does not open, and
  // the view hears it closed, as when the browser closes it.
  outside.focus();
  same("showModal with focus outside the root", patch(modal), null);
  r = take();
  check("leaves it shut and focus outside, and is a close record", !dlg.open && document.activeElement === outside && r !== null && r.type === "close" && r.id === dlgId && take() === null, JSON.stringify(r));
  opener.focus();
  {
    // A list that stops part way still settles its layers: a modal, with a
    // popover in it, moved into a div the list never put in the page leaves
    // the document and cannot open there, so no scroll lock outlives it.
    const lockOf = () => document.documentElement.style.getPropertyValue("overflow");
    const stopped = patch([
      ["create", 905, 0, 0, "dialog", ""],
      ["listen", 905, 0, 0, "close", ""],
      ["insert", 905, 0, 0, "", ""],
      ["create", 907, 0, 0, "div", ""],
      ["attr", 907, 0, 0, "popover", "auto"],
      ["listen", 907, 0, 0, "toggle", ""],
      ["insert", 907, 905, 0, "", ""],
      ["showModal", 905, 0, 0, "", ""],
      ["showPopover", 907, 0, 0, "", ""],
      ["create", 906, 0, 0, "div", ""],
      ["move", 905, 906, 0, "", ""],
    ]);
    check("a modal moved out of the page stops the list", typeof stopped === "string" && stopped.startsWith("the membrane stopped at patch 10"), stopped);
    check("and leaves no scroll lock behind", lockOf() !== "hidden", lockOf());
    same("nor a record: the view's move closed it", take(), null);
    same("the div and the dialog go", patch([["remove", 906, 0, 0, "", ""]]), null);
  }
  {
    // The steps after a list's layers: the drag's, visibility's and files'
    // run however the list ends, and a throw in the drag's or visibility's
    // is a console line, never a throw out of `$domPatch`, so the list still
    // gives its result. A stand-in node in the drag runtime's and the
    // visibility runtime's tables logs each walk of those steps, and throws
    // when asked; this page has no file input, so a stub `$fRun` logs the
    // files step. A list of one patch sets node 908's height. A throw from
    // `$mApply` stands in for a DOM call that stops a list, and one from
    // `$mSettle` for layers that cannot settle.
    const realF = $fRun;
    const realApply = $mApply;
    const realSettle = $mSettle;
    const realLine = $domConsoleLine;
    const ran = [];
    const said = [];
    let throwIn = "";
    const step = (name) => {
      ran.push(name);
      if (throwIn === name) throw new Error("the test's " + name + " step threw");
      return null;
    };
    $gNodes.set(-908, { get drag() { return step("drag"); } });
    $gCount++;
    $vNodes.set(-908, { get vis() { return step("visibility"); } });
    $vNamed++;
    $fRun = { __proto__: null, attrProblem: () => null, eventProblem: () => null, listen: () => false, mount: () => {}, settle: () => step("files") };
    $domConsoleLine = (l) => {
      said.push(l);
    };
    same("settle: a node to patch", patch([["create", 908, 0, 0, "div", ""], ["insert", 908, 0, 0, "", ""]]), null);
    const tried = (list) => {
      ran.length = 0;
      said.length = 0;
      let got;
      try {
        got = String(patch(list));
      } catch (e) {
        got = "threw " + $errorText(e);
      }
      return [got, ran.join(" "), ...said].join(" / ");
    };
    const height = (px) => [["style", 908, 0, 0, "height", px]];
    same("settle: a whole list runs the three steps", tried(height("1px")), "null / drag visibility files");
    $mSettle = () => {
      throw new Error("the test's layers threw");
    };
    same("settle: layers that throw with no stop: their result, and the three steps still run", tried(height("2px")), "the membrane could not settle the layers: the test's layers threw / drag visibility files");
    $mSettle = realSettle;
    $mApply = (o) => {
      if (o.op === "style" && o.value === "3px") throw new Error("the test stopped this patch");
      return realApply(o);
    };
    const stop = "the membrane stopped at patch 0: the test stopped this patch";
    same("settle: a stopped list runs the three steps", tried(height("3px")), stop + " / drag visibility files");
    throwIn = "drag";
    same("settle: a drag step that throws after a stop: the stop, the other steps, and a line", tried(height("3px")), stop + " / drag visibility files / lsc: the membrane dropped the drags' step after a patch list: the test's drag step threw");
    throwIn = "visibility";
    same("settle: a visibility step that throws after a stop: the stop, the files step, and a line", tried(height("3px")), stop + " / drag visibility files / lsc: the membrane dropped a visibility refresh: the test's visibility step threw");
    $mApply = realApply;
    same("settle: a visibility step that throws after a whole list: null, and a line", tried(height("4px")), "null / drag visibility files / lsc: the membrane dropped a visibility refresh: the test's visibility step threw");
    throwIn = "";
    $gNodes.delete(-908);
    $gCount--;
    $vNodes.delete(-908);
    $vNamed--;
    $fRun = realF;
    $domConsoleLine = realLine;
    same("settle: the stand-ins go, and the node", patch([["remove", 908, 0, 0, "", ""]]), null);
    same("settle: and it is gone", $mById.has(908), false);
  }

  // The view stays in its box: a transparent block pulled over the page's
  // button above the root, by a negative margin and then by a page class
  // that fixes it over the whole page, takes none of its clicks.
  const spot = outside.getBoundingClientRect();
  const atOutside = () => document.elementFromPoint(spot.left + spot.width / 2, spot.top + spot.height / 2);
  same("a cover", patch([
    ["create", 960, 0, 0, "div", ""],
    ["style", 960, 0, 0, "margin-top", "-400px"],
    ["style", 960, 0, 0, "height", "2000px"],
    ["style", 960, 0, 0, "opacity", "0"],
    ["insert", 960, 0, 1, "", ""],
  ]), null);
  const cover = root.firstElementChild;
  const c = cover.getBoundingClientRect();
  check("reaches over the page's button", c.top <= spot.top && c.bottom >= spot.bottom, JSON.stringify([c.top, c.bottom, spot.top, spot.bottom]));
  check("but the button still takes its clicks", atOutside() === outside, atOutside() && atOutside().outerHTML);
  same("a page class that fixes it over the page", patch([["attr", 960, 0, 0, "class", "cover"]]), null);
  check("takes none of them either", atOutside() === outside && getComputedStyle(cover).position === "fixed", atOutside() && atOutside().outerHTML);
  same("a page class whose :has() rule would make the root display: contents", patch([["attr", 960, 0, 0, "class", "cover flatten"]]), null);
  check("leaves the root a block, and still takes no click", getComputedStyle(root).display === "block" && atOutside() === outside, getComputedStyle(root).display);
  same("a page class whose :has() rule would give the root a filter", patch([["attr", 960, 0, 0, "class", "cover flatten project"]]), null);
  same("leaves the root without one, so none of the view's pixels paint outside it", getComputedStyle(root).filter, "none");
  check("and its shadow and outline stay clipped to its box", getComputedStyle(root).clipPath === "inset(0px)" && getComputedStyle(root).boxShadow !== "none", getComputedStyle(root).boxShadow);
  same("the cover goes", patch([["remove", 960, 0, 0, "", ""]]), null);

  // A radio of the view's joins no group of the page's, regardless of attribute
  // order or dynamic type updates.
  const hostRadio = document.getElementById("host-choice");
  same("a radio named as the page's", patch([
    ["create", 961, 0, 0, "input", ""],
    ["attr", 961, 0, 0, "type", "radio"],
    ["attr", 961, 0, 0, "aria-label", "Choice"],
    ["attr", 961, 0, 0, "name", "choice"],
    ["insert", 961, 0, 0, "", ""],
    ["checked", 961, 0, 0, "", "true"],
  ]), null);
  same("a static radio's name is rooted", root.lastElementChild.getAttribute("name"), "lsc-app-choice");
  check("is checked, and the page's stays checked", root.lastElementChild.checked && hostRadio.checked, root.lastElementChild.name);
  same("the radio goes", patch([["remove", 961, 0, 0, "", ""]]), null);
  // Attribute ordering: name set BEFORE type="radio", and dynamic type transitions.
  same("input with name before type=radio", patch([
    ["create", 1961, 0, 0, "input", ""],
    ["attr", 1961, 0, 0, "aria-label", "Choice 2"],
    ["attr", 1961, 0, 0, "name", "choice"],
    ["attr", 1961, 0, 0, "type", "radio"],
    ["insert", 1961, 0, 0, "", ""],
    ["checked", 1961, 0, 0, "", "true"],
  ]), null);
  const dynRadio = root.lastElementChild;
  same("name-before-type radio stays rooted", dynRadio.getAttribute("name"), "lsc-app-choice");
  check("name-before-type radio leaves page's radio checked", dynRadio.checked && hostRadio.checked, dynRadio.name);
  same("radio dynamically changing to checkbox unprefixes name", patch([["attr", 1961, 0, 0, "type", "checkbox"]]), null);
  same("checkbox has unprefixed name", dynRadio.getAttribute("name"), "choice");
  same("checked checkbox dynamically changing back to radio roots name before type change", patch([
    ["checked", 1961, 0, 0, "", "true"],
    ["attr", 1961, 0, 0, "type", "radio"],
  ]), null);
  same("re-converted radio has rooted name", dynRadio.getAttribute("name"), "lsc-app-choice");
  check("checked checkbox -> radio never deselects host radio", dynRadio.checked && hostRadio.checked, dynRadio.name);
  same("clearing type on radio unprefixes name", patch([["clear", 1961, 0, 0, "type", ""]]), null);
  same("input with cleared type has unprefixed name", dynRadio.getAttribute("name"), "choice");
  same("clearing name then setting type=radio leaves name absent", patch([
    ["clear", 1961, 0, 0, "name", ""],
    ["attr", 1961, 0, 0, "type", "radio"],
  ]), null);
  same("cleared name stays absent after becoming radio", dynRadio.hasAttribute("name"), false);
  same("the dynamic radio goes", patch([["remove", 1961, 0, 0, "", ""]]), null);
  takeAll();

  // A select whose model is "" shows none of its options.
  same("a select whose model is empty", patch([
    ["create", 962, 0, 0, "select", ""],
    ["attr", 962, 0, 0, "aria-label", "Empty"],
    ["create", 963, 0, 0, "option", ""],
    ["attr", 963, 0, 0, "value", "a"],
    ["insert", 963, 962, 0, "", ""],
    ["insert", 962, 0, 0, "", ""],
    ["value", 962, 0, 0, "", ""],
  ]), null);
  check("shows none of its options", root.lastElementChild.selectedIndex === -1, root.lastElementChild.value);
  same("the select goes", patch([["remove", 962, 0, 0, "", ""]]), null);
  // `role="switch"` on a button, as `ui.switch` makes it, is taken.
  same("a switch on a button", patch([["create", 964, 0, 0, "button", ""], ["attr", 964, 0, 0, "role", "switch"], ["insert", 964, 0, 0, "", ""]]), null);
  same("the switch goes", patch([["remove", 964, 0, 0, "", ""]]), null);
  // An ordered list takes a whole-number `start`, below zero and zero too.
  for (const v of ["3", "0", "-7", "1000000", "-1000000"]) {
    same("an ol starting at " + v, patch([["create", 995, 0, 0, "ol", ""], ["attr", 995, 0, 0, "start", v], ["insert", 995, 0, 0, "", ""]]), null);
    check("and the ol carries it", root.lastElementChild.localName === "ol" && root.lastElementChild.getAttribute("start") === v, v);
    same("the ol goes", patch([["remove", 995, 0, 0, "", ""]]), null);
  }

  // The type and box properties a UI kit sets from a prop go through the
  // CSSOM like the layout ones, as do a transition's timings,
  // and come off again.
  {
    // Each: the property, its value, and a longhand that reads it back.
    const kit = [
      ["font-size", "13px", "font-size", "13px"],
      ["font-weight", "600", "font-weight", "600"],
      ["line-height", "1.25", "line-height", "1.25"],
      ["letter-spacing", "-0.01em", "letter-spacing", "-0.01em"],
      ["border-radius", "4px", "border-bottom-right-radius", "4px"],
      ["border-top-left-radius", "2px", "border-top-left-radius", "2px"],
      ["border-width", "1px", "border-left-width", "1px"],
      ["flex", "2 1 0%", "flex-grow", "2"],
      ["aspect-ratio", "16 / 9", "aspect-ratio", "16 / 9"],
      ["object-fit", "cover", "object-fit", "cover"],
      ["object-position", "20% 85%", "object-position", "20% 85%"],
      // A transition's timings.
      ["transition-duration", "260ms", "transition-duration", "260ms"],
      ["transition-delay", "40ms", "transition-delay", "40ms"],
      // Insets, and a grid's track list.
      ["top", "3px", "top", "3px"],
      ["right", "4px", "right", "4px"],
      ["grid-template-columns", "repeat(7, minmax(0px, 1fr))", "grid-template-columns", "repeat(7, minmax(0px, 1fr))"],
    ];
    const at = idOf(R.mount, "class", "box");
    const kitBox = root.querySelector("div.box");
    same("a UI kit's type and box styles", patch(kit.map(([n, v]) => ["style", at, 0, 0, n, v])), null);
    for (const [n, , read, want] of kit) same("style " + n, kitBox.style.getPropertyValue(read), want);
    same("come off again", patch(kit.map(([n]) => ["unstyle", at, 0, 0, n, ""])), null);
    same("leaving only the box's own", kit.map(([, , read]) => kitBox.style.getPropertyValue(read)).join("") + "|" + kitBox.style.getPropertyValue("width"), "|calc(100% - 2px)");
  }

  // `inset` sets all four, and the svg itself takes a style.
  {
    const at = idOf(R.mount, "class", "box");
    const box = root.querySelector("div.box");
    same("an inset", patch([["style", at, 0, 0, "inset", "1px"]]), null);
    same("sets the bottom too", box.style.getPropertyValue("bottom"), "1px");
    same("and comes off", patch([["unstyle", at, 0, 0, "inset", ""]]), null);
    same("leaving no bottom", box.style.getPropertyValue("bottom"), "");
    const svgAt = idOf(R.mount, "create", "svg");
    const svgEl = root.querySelector("svg");
    same("an svg's own style", patch([["style", svgAt, 0, 0, "width", "20px"]]), null);
    same("is the svg's", svgEl.style.getPropertyValue("width"), "20px");
    same("and comes off it", patch([["unstyle", svgAt, 0, 0, "width", ""]]), null);
    same("leaving the svg unstyled", svgEl.style.getPropertyValue("width"), "");
  }

  // `ui.onVisible`: the browser's own IntersectionObserver, through the
  // membrane. A scroll root 100px tall holds a 300px spacer, then a 20px
  // target, so the target is out of view until the root scrolls.
  {
    const nodeOf = (id) => $mGet($mById, id).node;
    // A spy on the observers' callback keeps the last enter given to node
    // 953, for the stale-entry case below, and logs every entry in `spyLog`
    // for the failure text of a wait that sees none.
    const realOnEntries = $vOnEntries;
    const lastTrue = { entry: null, group: null };
    const spyLog = [];
    $vOnEntries = (entries, group) => {
      for (const e of entries) {
        spyLog.push(($mInfo(e.target) === null ? "?" : $mInfo(e.target).id) + ":" + e.isIntersecting + ":" + ($mInfo(e.target) !== null && $mInfo(e.target).vis !== null && $mInfo(e.target).vis.group === group));
        if ($mById.has(953) && e.target === nodeOf(953) && e.isIntersecting) {
          lastTrue.entry = e;
          lastTrue.group = group;
        }
      }
      realOnEntries(entries, group);
    };
    // An IntersectionObserver reports when Chrome draws a frame, which it
    // does only while a fetch is pending (see `pause`), and only if one is
    // asked for: each wait asks for one before it pauses.
    let framesDrawn = 0;
    const frame = () => new Promise((resolve) => requestAnimationFrame(() => { framesDrawn++; resolve(); }));
    // A wait that has seen no frame report for a while dirties the scroll
    // root's layout (its width, by a pixel and back), which makes Chrome look
    // at every observation again.
    const nudge = (n) => {
      if ($mById.has(950)) nodeOf(950).style.setProperty("width", n % 2 === 1 ? "199px" : "200px");
    };
    const untilFrames = async (ok) => {
      for (let i = 0; i < 300 && !ok(); i++) {
        if (i > 0 && i % 25 === 0) nudge(i / 25);
        const drawn = frame();
        await pause();
        await drawn;
      }
      nudge(0);
      return ok();
    };
    const next = async (type) => {
      const found = await untilFrames(() => $mTail !== $mHead);
      if (!found) {
        check("visible: wanted " + type + " but nothing came", false, "spy " + spyLog.join(",") + "; frames drawn " + framesDrawn);
        return null;
      }
      const r = take();
      if (r !== null && r.type !== type) check("visible: wanted " + type + " but a record came", false, JSON.stringify(r));
      return r !== null && r.type === type ? r : null;
    };
    const quiet = async () => {
      for (let i = 0; i < 8; i++) {
        frame();
        await pause();
      }
      return takeAll().length;
    };
    same("visible: the tree", patch([
      ["create", 950, 0, 0, "div", ""], ["insert", 950, 0, 0, "", ""],
      ["style", 950, 0, 0, "height", "100px"], ["style", 950, 0, 0, "width", "200px"],
      ["create", 951, 0, 0, "div", ""], ["insert", 951, 950, 0, "", ""], ["style", 951, 0, 0, "height", "300px"],
      ["create", 952, 0, 0, "p", ""], ["insert", 952, 950, 0, "", ""],
      ["style", 952, 0, 0, "height", "20px"], ["style", 952, 0, 0, "margin", "0"],
    ]), null);
    nodeOf(950).style.overflow = "auto";
    same("visible: a root and a target listen", patch([
      ["listen", 950, 0, 0, "lsc-root", ""],
      ["listen", 952, 0, 0, "lsc-visible", "0|0px"],
      ["listen", 952, 0, 0, "lsc-hidden", ""],
    ]), null);
    same("visible: observed against the scroll root", $vGroups.has(nodeOf(950)) && !$vGroups.has(null), true);
    same("visible: nothing is told while it is out of view", await quiet(), 0);
    const root950 = nodeOf(950);
    root950.scrollTop = 300;
    const entered = await next("lsc-visible");
    same("visible: enter", entered === null ? "none" : entered.type + " " + entered.id, "lsc-visible 952");
    check("visible: enter carries the ratio and the top", entered !== null && /^1 -?[0-9.]+$/.test(entered.value), entered === null ? "none" : entered.value);
    root950.scrollTop = 0;
    const left = await next("lsc-hidden");
    same("visible: leave", left === null ? "none" : left.type + " " + left.id, "lsc-hidden 952");
    // A threshold list and the ratio message: partly in, then past half.
    same("visible: thresholds and a ratio message", patch([
      ["listen", 952, 0, 0, "lsc-visible", "0,0.5,1|0px"],
      ["listen", 952, 0, 0, "lsc-ratio", ""],
    ]), null);
    await quiet();
    root950.scrollTop = 205;
    const part = await next("lsc-visible");
    check("visible: partly in view enters with a ratio under half", part !== null && Number(part.value.split(" ")[0]) > 0 && Number(part.value.split(" ")[0]) < 0.5, part === null ? "none" : part.value);
    root950.scrollTop = 215;
    const past = await next("lsc-ratio");
    check("visible: crossing half while visible is a ratio record", past !== null && Number(past.value.split(" ")[0]) >= 0.5, past === null ? "none" : past.value);
    root950.scrollTop = 0;
    const settled = await next("lsc-hidden");
    same("visible: scrolled away again is a leave", settled === null ? "none" : settled.type, "lsc-hidden");
    // The marker off: the target observes against the viewport.
    same("visible: the root marker off", patch([["unlisten", 950, 0, 0, "lsc-root", ""]]), null);
    same("visible: now observed against the viewport", $vGroups.has(null) && !$vGroups.has(nodeOf(950)), true);
    same("visible: and back on", patch([["listen", 950, 0, 0, "lsc-root", ""]]), null);
    same("visible: observed against the root again", $vGroups.has(nodeOf(950)) && !$vGroups.has(null), true);
    // Unlisten stops it; an unmounted node tells nothing and leaves no observer.
    await quiet();
    same("visible: unlisten", patch([["unlisten", 952, 0, 0, "lsc-visible", ""]]), null);
    root950.scrollTop = 300;
    same("visible: nothing after an unlisten", await quiet(), 0);
    root950.scrollTop = 0;
    await quiet();
    same("visible: listen again", patch([["listen", 952, 0, 0, "lsc-visible", "0|0px"]]), null);
    same("visible: the unmounted", patch([["remove", 952, 0, 0, "", ""]]), null);
    same("visible: leaves no observer", $vGroups.size === 0 || ![...$vGroups.values()].some((m) => m.size > 0), true);
    root950.scrollTop = 300;
    same("visible: nothing from an unmounted node", await quiet(), 0);
    root950.scrollTop = 0;
    // A re-key: the new node enters once, and only it.
    same("visible: a re-keyed node", patch([
      ["create", 953, 0, 0, "p", ""], ["insert", 953, 950, 0, "", ""],
      ["style", 953, 0, 0, "height", "20px"], ["style", 953, 0, 0, "margin", "0"],
      ["listen", 953, 0, 0, "lsc-visible", "0|0px"], ["listen", 953, 0, 0, "lsc-hidden", ""],
    ]), null);
    await quiet();
    root950.scrollTop = 300;
    const rekeyed = await next("lsc-visible");
    same("visible: the new node enters", rekeyed === null ? "none" : rekeyed.id, 953);
    same("visible: and only once", await quiet(), 0);
    // A spec change while the node is visible keeps one enter per leave.
    same("visible: a new spec, still in view", patch([["listen", 953, 0, 0, "lsc-visible", "0,0.5|0px"]]), null);
    same("visible: tells nothing while it stays in view", await quiet(), 0);
    same("visible: a margin that pushes it out of view", patch([["listen", 953, 0, 0, "lsc-visible", "0|0px 0px -50px 0px"]]), null);
    const pushed = await next("lsc-hidden");
    same("visible: leaves under the new spec", pushed === null ? "none" : pushed.type + " " + pushed.id, "lsc-hidden 953");
    // An entry the node's old observer had queued still arrives after the
    // node moved to a new one: it is dropped, and the new observer's own
    // first report is still what settles the node. The entry is a real one
    // Chrome gave an earlier observer of the node, an enter, which would queue an
    // enter if it were taken, as the node is now hidden. (Nothing here waits for
    // the new observer's own first report: the stale entry is fed at once,
    // before any frame.)
    {
      const info953 = $mGet($mById, 953);
      const oldGroup = lastTrue.group;
      const caught = lastTrue.entry;
      check("visible: a stale entry is captured", caught !== null && oldGroup !== null && info953.vis.group !== oldGroup, String(caught));
      same("visible: the spec back", patch([["listen", 953, 0, 0, "lsc-visible", "0|0px"]]), null);
      check("visible: the new observer's first report is awaited", info953.vis.fresh === true && info953.vis.group !== oldGroup);
      realOnEntries([caught], oldGroup);
      same("visible: a stale entry queues nothing", takeAll().length, 0);
      check("visible: and settles nothing", info953.vis.fresh === true);
    }
    // The node is made again, so the rest starts from a known state.
    same("visible: the node goes", patch([["remove", 953, 0, 0, "", ""]]), null);
    await quiet();
    takeAll();
    root950.scrollTop = 0;
    same("visible: a new one", patch([
      ["create", 953, 0, 0, "p", ""], ["insert", 953, 950, 0, "", ""],
      ["style", 953, 0, 0, "height", "20px"], ["style", 953, 0, 0, "margin", "0"],
      ["listen", 953, 0, 0, "lsc-visible", "0|0px"], ["listen", 953, 0, 0, "lsc-hidden", ""],
    ]), null);
    await quiet();
    root950.scrollTop = 300;
    const third = await next("lsc-visible");
    same("visible: it enters", third === null ? "none" : third.id, 953);
    same("visible: and only once", await quiet(), 0);
    // A root change while visible tells nothing.
    same("visible: the marker off while visible", patch([["unlisten", 950, 0, 0, "lsc-root", ""]]), null);
    same("visible: tells nothing", await quiet(), 0);
    same("visible: the marker on while visible", patch([["listen", 950, 0, 0, "lsc-root", ""]]), null);
    same("visible: tells nothing again", await quiet(), 0);
    // Nested scroll roots: the nearest one is the observer's root.
    same("visible: a nested scroll root", patch([
      ["create", 954, 0, 0, "div", ""], ["insert", 954, 950, 0, "", ""],
      ["style", 954, 0, 0, "height", "50px"], ["style", 954, 0, 0, "width", "100px"],
      ["create", 955, 0, 0, "p", ""], ["insert", 955, 954, 0, "", ""],
      ["style", 955, 0, 0, "height", "20px"], ["style", 955, 0, 0, "margin", "0"],
    ]), null);
    nodeOf(954).style.overflow = "auto";
    same("visible: the inner root and its target listen", patch([
      ["listen", 954, 0, 0, "lsc-root", ""],
      ["listen", 955, 0, 0, "lsc-visible", "0|0px"],
    ]), null);
    same("visible: the inner one keys the observer", $vGroups.has(nodeOf(954)) && $vGroups.has(nodeOf(950)), true);
    same("visible: the outer one keeps its own target", $mGet($mGet($vGroups, nodeOf(950)), "0|0px").n, 1);
    await quiet();
    // Bad specs are refused whole.
    for (const bad of ["", "0", "0|0", "0|0 0 200px 0px", "2|0px", "0|10em", "0|0px 0px 0px 0px 0px", "0.1234567|0px", "|0px", "0,|0px"]) {
      check("visible: refuses spec " + JSON.stringify(bad), typeof patch([["listen", 953, 0, 0, "lsc-visible", bad]]) === "string");
    }
    check("visible: refuses a value on leave", typeof patch([["listen", 953, 0, 0, "lsc-hidden", "x"]]) === "string");
    // An explicit root (`root_id:`, `viewport: true`). Node 955 sits in the
    // inner scroll root 954, itself in the outer scroll root 950; the default
    // root is 954.
    const lines = [];
    const realLine = $domConsoleLine;
    $domConsoleLine = (l) => { lines.push(l); };
    const rootOfGroup = (id) => $mGet($mById, id).vis.group === null ? "none" : $mGet($mById, id).vis.group.root;
    same("visible: default is the nearest scroll root", rootOfGroup(955), nodeOf(954));
    same("visible: an id on the outer root", patch([["attr", 950, 0, 0, "id", "outer"]]), null);
    same("visible: a named root", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|#outer"]]), null);
    same("visible: observed against the named element, not the nearest root", rootOfGroup(955), nodeOf(950));
    same("visible: the named root is no console line", lines.length, 0);
    same("visible: explicit viewport inside scroll roots", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|viewport"]]), null);
    same("visible: observed against the viewport", rootOfGroup(955), null);
    same("visible: and the default again", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px"]]), null);
    same("visible: the nearest root once more", rootOfGroup(955), nodeOf(954));
    // An id a component's view scoped (`<mount>-<id>`, from `root_id:`), and one
    // a placing view's `ElementId` names (`root:`).
    same("visible: a scoped id on the outer root", patch([["attr", 950, 0, 0, "id", "3-feed"]]), null);
    same("visible: a scoped root_id", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|#3-feed"]]), null);
    same("visible: observed against the scoped element", rootOfGroup(955), nodeOf(950));
    same("visible: a placed root", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|=3-feed"]]), null);
    same("visible: observed against the placing view's element", rootOfGroup(955), nodeOf(950));
    same("visible: the scoped id back", patch([["attr", 950, 0, 0, "id", "outer"], ["listen", 955, 0, 0, "lsc-visible", "0|0px"]]), null);
    same("visible: and no line", lines.length, 0);
    // A root id with no element: nothing is observed, one console line, and
    // no other root is used instead.
    same("visible: a missing root id", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|#nope"]]), null);
    same("visible: observed against nothing", rootOfGroup(955), "none");
    same("visible: one console line names the id", lines.length === 1 && lines[0].includes("root nope names no element"), true);
    same("visible: a later patch repeats no line", patch([["style", 955, 0, 0, "height", "21px"]]), null);
    same("visible: still one line", lines.length, 1);
    same("visible: and no group holds it", $mGet($mById, 955).vis.group, null);
    // The element appears later: it is observed against it from then on.
    same("visible: the element gets the id", patch([["attr", 950, 0, 0, "id", "nope"]]), null);
    same("visible: observed against it now", rootOfGroup(955), nodeOf(950));
    // Its id changes away: nothing is observed again, with a line.
    same("visible: the id goes", patch([["attr", 950, 0, 0, "id", "gone"]]), null);
    same("visible: observed against nothing again", rootOfGroup(955), "none");
    same("visible: and says so", lines.length, 2);
    // A root that is no ancestor observes nothing, with a line of its own.
    same("visible: a sibling with an id", patch([
      ["create", 956, 0, 0, "div", ""], ["insert", 956, 0, 0, "", ""], ["attr", 956, 0, 0, "id", "side"],
    ]), null);
    same("visible: a root that is no ancestor", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px|#side"]]), null);
    same("visible: observes nothing", rootOfGroup(955), "none");
    same("visible: with its own line", lines.length === 3 && lines[2].includes("is no ancestor"), true);
    // Bad root parts are refused whole.
    for (const bad of ["0|0px|", "0|0px|#", "0|0px|#9 x", "0|0px|body", "0|0px|#a|b"]) {
      check("visible: refuses spec " + JSON.stringify(bad), typeof patch([["listen", 955, 0, 0, "lsc-visible", bad]]) === "string");
    }
    same("visible: back to the default", patch([["listen", 955, 0, 0, "lsc-visible", "0|0px"]]), null);
    same("visible: named count is zero again", $vNamed, 0);
    // A root and a node that names it, made in one list as ui.diff makes a
    // new subtree (detached, then inserted, the child into its parent
    // first): no line, and it is observed against that root once the list
    // settles. A node made later under a root already in the page likewise.
    same("visible: a root and its node in one list", patch([
      ["create", 957, 0, 0, "div", ""], ["attr", 957, 0, 0, "id", "days"],
      ["create", 958, 0, 0, "p", ""], ["listen", 958, 0, 0, "lsc-visible", "0|0px|#days"],
      ["insert", 958, 957, 0, "", ""], ["insert", 957, 950, 0, "", ""],
    ]), null);
    same("visible: says nothing for a root made in the same list", lines.length, 3);
    same("visible: observed against the root made with it", rootOfGroup(958), nodeOf(957));
    same("visible: a new node under that root", patch([
      ["create", 959, 0, 0, "p", ""], ["listen", 959, 0, 0, "lsc-visible", "0|0px|#days"],
      ["insert", 959, 957, 0, "", ""],
    ]), null);
    same("visible: says nothing for a node inserted under its root", lines.length, 3);
    same("visible: observed against it", rootOfGroup(959), nodeOf(957));
    // A root still missing once the list settles is said, once.
    same("visible: a new node naming a root no list makes", patch([
      ["create", 964, 0, 0, "p", ""], ["listen", 964, 0, 0, "lsc-visible", "0|0px|#never"],
      ["insert", 964, 957, 0, "", ""],
    ]), null);
    same("visible: one line for it after the list", lines.length === 4 && lines[3].includes("root never names no element"), true);
    same("visible: and none again on the next list", patch([["style", 964, 0, 0, "height", "20px"]]), null);
    same("visible: still that one", lines.length, 4);
    same("visible: those nodes go", patch([["remove", 957, 0, 0, "", ""]]), null);
    same("visible: named count is zero once more", $vNamed, 0);
    $domConsoleLine = realLine;
    // Taking the page down forgets every observer.
    same("visible: the tree goes", patch([["remove", 950, 0, 0, "", ""]]), null);
    same("visible: and no node or observer is left", $vNodes.size === 0 && $vGroups.size === 0, true);
    same("visible: and no root is kept", $vRoots.size, 0);
    // The refresh after a patch list walks no ancestors while the page has no
    // scroll root, and does while it has one.
    const realRootOf = $vRootOf;
    let walks = 0;
    $vRootOf = (info) => {
      walks++;
      return realRootOf(info);
    };
    same("visible: a plain page with a listener", patch([
      ["create", 940, 0, 0, "div", ""], ["insert", 940, 0, 0, "", ""],
      ["create", 941, 0, 0, "p", ""], ["insert", 941, 940, 0, "", ""],
      ["listen", 941, 0, 0, "lsc-visible", "0|0px"],
    ]), null);
    walks = 0;
    same("visible: a patch on it", patch([["style", 941, 0, 0, "height", "10px"]]), null);
    same("visible: walks no ancestors without a scroll root", walks, 0);
    same("visible: the page gets a root", patch([["listen", 940, 0, 0, "lsc-root", ""]]), null);
    walks = 0;
    same("visible: a patch under a root", patch([["style", 941, 0, 0, "height", "12px"]]), null);
    check("visible: walks ancestors with a scroll root", walks > 0, String(walks));
    // The last root goes in the patch that moves its listener out: the
    // listener is observed against the viewport.
    const el940 = nodeOf(940);
    same("visible: the last root goes with its listener moved out", patch([
      ["create", 942, 0, 0, "div", ""], ["insert", 942, 0, 0, "", ""],
      ["insert", 941, 942, 0, "", ""], ["remove", 940, 0, 0, "", ""],
    ]), null);
    same("visible: the moved listener observes the viewport", $vGroups.has(null) && !$vGroups.has(el940), true);
    same("visible: and the removed root is not kept", $vRoots.size, 0);
    same("visible: the listener and its page go", patch([["remove", 942, 0, 0, "", ""]]), null);
    same("visible: no node or observer is left again", $vNodes.size === 0 && $vGroups.size === 0, true);
    // A removed root is not kept when no node listens.
    same("visible: a root with no listener", patch([
      ["create", 943, 0, 0, "div", ""], ["insert", 943, 0, 0, "", ""], ["listen", 943, 0, 0, "lsc-root", ""],
    ]), null);
    same("visible: it is kept while live", $vRoots.size, 1);
    same("visible: it goes", patch([["remove", 943, 0, 0, "", ""]]), null);
    same("visible: and is not kept", $vRoots.size, 0);
    $vRootOf = realRootOf;
    $vOnEntries = realOnEntries;
    takeAll();
  }

  // Refusals: each list changes nothing, and says why.
  const boxId = idOf(R.mount, "class", "box");
  const pathId = idOf(R.mount, "create", "path");
  const svgId = idOf(R.mount, "create", "svg");
  const okId = idOf(R.mount, "alt", "ok");
  const snapshot = () => [...root.querySelectorAll("*")].map((el) => el.localName + [...el.attributes].map((a) => a.name + "=" + a.value).join(",")).join("|");
  const was = snapshot();
  const refused = (name, list) => {
    const got = patch(list);
    refusedAs("refused: " + name, got);
  };
  for (const [name, value] of [["onclick", "alert(1)"], ["ONCLICK", "alert(1)"], ["onmouseover", "x"], ["style", "color: red"], ["srcdoc", "x"], ["data-lsc-root", "x"], ["form", "f"], ["list", "l"], ["label", "x"]]) {
    refused(name + " on a div", [["attr", boxId, 0, 0, name, value]]);
  }
  // A data- name may start with a digit, as 1Password's `data-1p-ignore`.
  same("data-1p-ignore on a div", patch([["attr", boxId, 0, 0, "data-1p-ignore", ""]]), null);
  same("and it is written", root.querySelector("[data-1p-ignore]") !== null, true);
  same("its removal", patch([["clear", boxId, 0, 0, "data-1p-ignore", ""]]), null);
  for (const href of ["javascript:alert(1)", "JavaScript:alert(1)", " javascript:alert(1)", "https://evil.test/x", "http://example.com/x", "https://example.com.evil.test/", "https://example.com\\@evil.test/", "/undeclared", "//evil.test/x", "#bad id"]) {
    refused("href " + href, [["attr", linkCId, 0, 0, "href", href]]);
  }
  // `links` matches a path link's path and query alone, and its
  // fragment is one id; a save link's whole href is held to `saves`.
  for (const href of FRAGMENT_REFUSED) refused("href " + href, [["attr", linkCId, 0, 0, "href", href]]);
  // A link's `_blank` and no other target, and a
  // link's `download` with no name.
  for (const [name, value] of [["target", "_top"], ["target", "_self"], ["target", "_BLANK"], ["target", ""], ["target", "frame"], ["download", "x.csv"], ["download", "../x"]]) {
    refused(name + " " + JSON.stringify(value) + " on a link", [["attr", linkCId, 0, 0, name, value]]);
  }
  refused("target on a div", [["attr", boxId, 0, 0, "target", "_blank"]]);
  refused("download on a div", [["attr", boxId, 0, 0, "download", ""]]);
  refused("rel on a new-tab link", [["attr", linkCId, 0, 0, "target", "_blank"], ["attr", linkCId, 0, 0, "rel", "opener"]]);
  for (const src of ["/secret/x.png", "/img/../secret/x.png", "https://other.test/a.png", "//other.test/a.png", "blob:http://127.0.0.1/x", "javascript:alert(1)", "data:text/html,x", "data:image/svg+xml,<svg onload=alert(1)>"]) {
    refused("src " + src, [["attr", okId, 0, 0, "src", src]]);
  }
  refused("srcset", [["attr", okId, 0, 0, "srcset", "/img/ok.png 2x"]]);
  refused("name on an img", [["attr", okId, 0, 0, "name", "x"]]);
  refused("an id with a space", [["attr", boxId, 0, 0, "id", "a b"]]);
  // A scoped id is `<mount>-<id>`: 1 to 19 digits, no leading 0, then a
  // view's id. Every near miss is refused, in each place an id goes.
  for (const id of ["0-q", "07-q", "7", "7-", "7-9q", "7--q", "7_q", "7.q", "7:q", "-q", "_7-q", "7-8-q", "7-q r", "12345678901234567890-q", "7-" + "q".repeat(65)]) {
    refused("id " + id, [["attr", boxId, 0, 0, "id", id]]);
  }
  refused("for 07-q", [["attr", idOf(R.mount, "for", "draft"), 0, 0, "for", "07-q"]]);
  refused("aria-describedby hint 7-", [["attr", draftId, 0, 0, "aria-describedby", "hint 7-"]]);
  refused("href #7-8-q", [["attr", linkCId, 0, 0, "href", "#7-8-q"]]);
  refused("popovertarget 0-menu", [["attr", idOf(R.mount, "id", "opener"), 0, 0, "popovertarget", "0-menu"]]);
  refused("anchor 7_q", [["attr", idOf(R.mount, "id", "menu"), 0, 0, "anchor", "7_q"]]);
  // An anchor's three words, made by hand: an id, then start or end, then
  // a whole gap from 0 to 64 with no leading 0, between single spaces.
  for (const v of ["b middle 4", "b end 65", "b  end 4", "b end 04", "b end", "b end 4 x", "b End 4", "b end -1", "b end 4.5", " b end 4", "b end 4 ", "b end 4 top 300", "b end 4 top 300 open"]) {
    for (const name of ["anchor", "popupof"]) refused(name + " " + JSON.stringify(v), [["attr", idOf(R.mount, "id", "menu"), 0, 0, name, v]]);
  }
  // A hint's own words, after the side: a delay 0 to 5000 with no leading 0, then open, shut or dopen.
  for (const v of ["b end 4 top 5001", "b end 4 top 04", "b end 4 top 300 x", "b end 4 top 300 open x", "b end 4 top x", "b end 4 up 300"]) {
    refused("hintfor " + JSON.stringify(v), [["attr", idOf(R.mount, "id", "menu"), 0, 0, "hintfor", v]]);
  }
  // A dialog is a layer of its own, never a popover, as check.lsc says.
  for (const v of ["auto", "flow"]) {
    const got = patch([["attr", idOf(R.mount, "id", "dlg"), 0, 0, "popover", v]]);
    check("refused: popover " + v + " on a dialog", typeof got === "string" && got.includes("a dialog is no popover"), got);
  }
  refused("a switch that is no button", [["attr", boxId, 0, 0, "role", "switch"]]);
  for (const v of ["url(/img/ok.png)", "URL(/img/ok.png)", "\\75 rl(/img/ok.png)", "image-set(1x)", "u\\72l(/x)", "var(--a) /* x */", "\"x\""]) {
    refused("style " + v, [["style", boxId, 0, 0, "--x", v]]);
    refused("svg fill " + v, [["attr", pathId, 0, 0, "fill", v]]);
  }
  refused("a style property off the list", [["style", boxId, 0, 0, "position", "fixed"]]);
  // object-fit and object-position: the membrane checks their values too,
  // as check.lsc does.
  for (const v of ["fill", "contain", "cover", "none", "scale-down", "inherit", "initial", "unset", "revert", "revert-layer", "var(--x)", "var(--x, 50%)"]) {
    const got = patch([["style", boxId, 0, 0, "object-fit", v]]);
    check("object-fit takes " + v, got === null, got);
  }
  for (const v of ["fill contain", "10px", "FILL"]) {
    refused("style object-fit " + JSON.stringify(v), [["style", boxId, 0, 0, "object-fit", v]]);
  }
  for (const v of ["center", "left", "20%", "0", "left top", "top left", "center center", "left 10px top 20px", "top 20% left 30px", "left 10% bottom 0", "var(--x)", "calc(50% - 10px)"]) {
    const got = patch([["style", boxId, 0, 0, "object-position", v]]);
    check("object-position takes " + v, got === null, got);
  }
  for (const v of ["10px 20px 30px", "left 10px center", "center top 10px", "top 20%", "20% left"]) {
    refused("style object-position " + JSON.stringify(v), [["style", boxId, 0, 0, "object-position", v]]);
  }
  // The styles the takes above put on the box come off again, so the pages
  // beside this one hold what they held.
  same("the object styles come off the box", patch([["unstyle", boxId, 0, 0, "object-fit", ""], ["unstyle", boxId, 0, 0, "object-position", ""]]), null);
  // The shared value table (tests/dom_membrane/style-values.txt), run through
  // this membrane; tests/lib_ui.rs runs the same rows through check.lsc. A
  // value one engine accepts and the other refuses fails, so the grammars
  // here cannot drift from check.lsc's on any row of the table.
  for (const [p, v, ok] of STYLE_VALUES) {
    const ops = [["style", boxId, 0, 0, p, v]];
    if (ok) {
      const got = patch(ops);
      check("style " + p + " takes " + JSON.stringify(v), got === null, got);
      same("the style comes off the box again", patch([["unstyle", boxId, 0, 0, p, ""]]), null);
    } else {
      const got = patch(ops);
      check("style " + p + " refuses " + JSON.stringify(v), got !== null, got);
    }
  }
  // Which properties move is the stylesheet's, and a closed layer's hold.
  for (const name of ["transition", "transition-property"]) refused("style " + name, [["style", boxId, 0, 0, name, "opacity"]]);
  // The svg itself takes no opacity, and nothing inside it a style.
  refused("opacity on the svg itself, as a style", [["style", svgId, 0, 0, "opacity", "0"]]);
  refused("a style inside an svg", [["style", pathId, 0, 0, "width", "1px"]]);
  refused("an svg href", [["attr", pathId, 0, 0, "href", "#x"]]);
  refused("an svg xlink:href", [["attr", pathId, 0, 0, "xlink:href", "#x"]]);
  refused("transform on the svg itself", [["attr", svgId, 0, 0, "transform", "scale(9)"]]);
  for (const name of ["opacity", "fill-opacity", "stroke-opacity"]) refused(name + " on the svg itself", [["attr", svgId, 0, 0, name, "0"]]);
  for (const w of ["9e9", "16385", "100%", "2000px", "1.5"]) refused("an svg width of " + w, [["attr", svgId, 0, 0, "width", w]]);
  refused("loading that is no keyword", [["attr", okId, 0, 0, "loading", "soon"]]);
  for (const v of ["0", "1001", "1e2", "+3", " 2", "02", "\uff12"]) {
    refused("colspan " + JSON.stringify(v), [["create", 900, 0, 0, "td", ""], ["attr", 900, 0, 0, "colspan", v]]);
  }
  refused("scope on a td", [["create", 900, 0, 0, "td", ""], ["attr", 900, 0, 0, "scope", "col"]]);
  refused("start on a div", [["attr", boxId, 0, 0, "start", "3"]]);
  refused("start on an li", [["create", 900, 0, 0, "li", ""], ["attr", 900, 0, 0, "start", "3"]]);
  for (const v of ["", "1.5", "1e2", "+3", " 2", "02", "-0", "-", "1000001", "-1000001", "\uff12"]) {
    refused("start " + JSON.stringify(v), [["create", 900, 0, 0, "ol", ""], ["attr", 900, 0, 0, "start", v]]);
  }
  for (const tag of ["script", "iframe", "object", "embed", "base", "meta", "link", "style", "template", "picture", "source", "video", "audio", "canvas", "use", "image", "foreignObject", "animate", "set", "math"]) {
    refused("<" + tag + ">", [["create", 900, 0, 0, tag, ""]]);
  }
  refused("an event lsc/ui does not deliver", [["listen", boxId, 0, 0, "mouseover", ""]]);
  refused("a key binding that is no key", [["listen", boxId, 0, 0, "keydown", "Mod+Mod+k"]]);
  refused("a click listener with a value", [["listen", boxId, 0, 0, "click", "x"]]);
  refused("a paste listener on a div", [["listen", boxId, 0, 0, "paste", ""]]);
  refused("a paste listener with a value that is no consume", [["create", 900, 0, 0, "textarea", ""], ["listen", 900, 0, 0, "paste", "x"]]);
  refused("a paste listener accepting nothing it knows", [["create", 900, 0, 0, "textarea", ""], ["listen", 900, 0, 0, "paste", "accept:"]]);
  refused("readonly on a div", [["attr", boxId, 0, 0, "readonly", ""]]);
  refused("readonly with a value", [["attr", idOf(R.mount, "id", "draft"), 0, 0, "readonly", "yes"]]);
  refused("indeterminate on a div", [["indeterminate", boxId, 0, 0, "", "true"]]);
  refused("indeterminate with a value of yes", [["indeterminate", idOf(R.mount, "type", "checkbox"), 0, 0, "", "yes"]]);
  // A punctuation key takes no Shift+, and "+" is written last (F29).
  for (const spec of ["Shift+[", "Mod+Shift+/", "Shift++", "++", "a+", "Ctrl+", "[["]) {
    refused("the key binding " + JSON.stringify(spec), [["listen", boxId, 0, 0, "keydown", spec]]);
  }
  // And takes what lib/ui's keySpecOk passes, so a later tightening here
  // can't refuse it.
  for (const spec of ["+", "Ctrl++", "`", "\\", "Mod+Alt+.", "Ctrl+Alt+[", "Shift+K", "Space"]) {
    const listen = ["listen", boxId, 0, 0, "keydown", spec];
    same("the key binding " + JSON.stringify(spec), patch([listen, ["unlisten", boxId, 0, 0, "keydown", spec]]), null);
  }
  // A drag's patches, the membrane's own checks of what lib/ui's `ui.check`
  // refuses: a bad spec, a drag on a tag that takes none, a snap that is
  // no snap, and the custom properties the membrane alone writes.
  refused("a drag with a bad spec", [["listen", boxId, 0, 0, "lsc-drag", "x"]]);
  refused("a drag with one snap", [["listen", boxId, 0, 0, "lsc-drag", "y 8 0 0px"]]);
  refused("a drag on an img", [["listen", okId, 0, 0, "lsc-drag", "y 8 0 0px 100%"]]);
  refused("lsc-snap-9", [["listen", boxId, 0, 0, "lsc-snap-9", ""]]);
  refused("a snap with a value", [["listen", boxId, 0, 0, "lsc-snap-0", "x"]]);
  refused("style --lsc-drag", [["style", boxId, 0, 0, "--lsc-drag", "10px"]]);
  refused("style --lsc-drag-progress", [["style", boxId, 0, 0, "--lsc-drag-progress", "0.5"]]);
  refused("showPopover on no popover", [["showPopover", boxId, 0, 0, "", ""]]);
  refused("showModal on no dialog", [["showModal", boxId, 0, 0, "", ""]]);
  refused("a patch on the root", [["attr", 0, 0, 0, "class", "x"]]);
  refused("removing the root", [["remove", 0, 0, 0, "", ""]]);
  refused("a text node in an svg", [["createText", 900, 0, 0, "", "x"], ["insert", 900, svgId, 0, "", ""]]);
  refused("an id out of range", [["attr", -1, 0, 0, "class", "x"]]);
  refused("an id that is not a number", [["attr", String(boxId), 0, 0, "class", "x"]]);
  refused("a node that is gone", [["attr", 899, 0, 0, "class", "x"]]);
  refused("an op the membrane does not know", [["eval", boxId, 0, 0, "", ""]]);
  const outId = idOf(R.mount, "href", "https://example.com/x");
  refused("clearing REL, which the browser reads as rel", [["clear", outId, 0, 0, "REL", ""]]);
  refused("clearing ID", [["clear", boxId, 0, 0, "ID", ""]]);
  refused("a node into itself", [["insert", boxId, boxId, 0, "", ""]]);
  refused("a node into one inside it", [["move", 1, boxId, 0, "", ""]]);
  refused("a node before one in another parent", [["move", boxId, 0, svgId, "", ""]]);
  refused("a node into one the list removed", [["remove", boxId, 0, 0, "", ""], ["create", 900, 0, 0, "div", ""], ["insert", 900, boxId, 0, "", ""]]);
  refused("an id below a node the list moved, as if it were free", [["move", formId, 0, 0, "", ""], ["create", idOf(R.mount, "name", "who"), 0, 0, "p", ""]]);
  refused("a whole list, when its last patch is refused", [
    ["create", 900, 0, 0, "div", ""],
    ["insert", 900, boxId, 0, "", ""],
    ["attr", boxId, 0, 0, "onclick", "x"],
  ]);
  refused("a dialog that is not in the view, opened", [["create", 900, 0, 0, "dialog", ""], ["showModal", 900, 0, 0, "", ""]]);
  refused("a popover that is not in the view, opened", [
    ["create", 900, 0, 0, "div", ""],
    ["attr", 900, 0, 0, "popover", "auto"],
    ["showPopover", 900, 0, 0, "", ""],
  ]);
  // The attribute alone is refused on a dialog, so the call alone.
  refused("showPopover on a dialog", [["showPopover", dlgId, 0, 0, "", ""]]);
  same("a list that is not a list", typeof patch("create"), "string");
  // SVG geometry: d on a path and points on a polygon or polyline take up to
  // 262144 bytes of a narrow alphabet; every other attribute and style stays
  // at 1024.
  for (const v of GEO_BAD_D) refused("d " + JSON.stringify(v), [["attr", pathId, 0, 0, "d", v]]);
  for (const v of GEO_BAD_POINTS) refused("points " + JSON.stringify(v) + " on a polygon", [["create", 900, 0, 0, "polygon", ""], ["attr", 900, 0, 0, "points", v]]);
  refused("d over 262144 bytes", [["attr", pathId, 0, 0, "d", "0 ".repeat(131072) + "0"]]);
  refused("a long d over 262144 bytes", [["attr", pathId, 0, 0, "d", GEO_UNIT.repeat(13800)]]);
  refused("a long d with a paren at its end", [["attr", pathId, 0, 0, "d", GEO_UNIT.repeat(13000) + "("]]);
  refused("an empty d", [["attr", pathId, 0, 0, "d", ""]]);
  refused("points over 262144 bytes on a polyline", [["create", 900, 0, 0, "polyline", ""], ["attr", 900, 0, 0, "points", "0 ".repeat(131072) + "0"]]);
  refused("a svg fill over 1024 bytes", [["attr", pathId, 0, 0, "fill", "0".repeat(1025)]]);
  refused("points over 1024 bytes on a path", [["attr", pathId, 0, 0, "points", "0 ".repeat(600)]]);
  refused("d over 1024 bytes on a g", [["create", 900, 0, 0, "g", ""], ["attr", 900, 0, 0, "d", "0 ".repeat(600)]]);
  refused("a style over 1024 bytes", [["style", boxId, 0, 0, "--x", "0".repeat(1025)]]);
  same("a refused list changes nothing", snapshot(), was);
  // And the long, valid ones are written whole, then taken off again.
  const longD = GEO_UNIT.repeat(13000);
  const longPoints = GEO_POINTS.repeat(15000);
  same("a long valid d", patch([["attr", pathId, 0, 0, "d", longD]]), null);
  same("is written whole", root.querySelector("path").getAttribute("d"), longD);
  same("d at 262144 bytes", patch([["attr", pathId, 0, 0, "d", "0 ".repeat(131072)]]), null);
  same("a long valid points on a polygon and a polyline", patch([
    ["create", 900, 0, 0, "polygon", ""], ["attr", 900, 0, 0, "points", longPoints], ["insert", 900, svgId, 0, "", ""],
    ["create", 901, 0, 0, "polyline", ""], ["attr", 901, 0, 0, "points", longPoints], ["insert", 901, svgId, 0, "", ""],
  ]), null);
  same("are written whole", root.querySelector("polygon").getAttribute("points") + root.querySelector("polyline").getAttribute("points"), longPoints + longPoints);
  same("they come off", patch([["remove", 900, 0, 0, "", ""], ["remove", 901, 0, 0, "", ""], ["attr", pathId, 0, 0, "d", "M0 0L8 8"]]), null);
  same("leaving the svg as it was", snapshot(), was);

  // A `<base>` on another origin, there or added later, sends no link
  // there: a `#id` link, as a path link, is written whole.
  const base = document.createElement("base");
  base.href = "https://other.test/";
  document.head.append(base);
  same("a #id link under a <base> on another origin", patch([["attr", linkCId, 0, 0, "href", "#draft"]]), null);
  same("names the page's own URL", linkC.href, new URL("#lsc-app-draft", document.URL).href);
  base.remove();
  same("the link goes back", patch([["attr", linkCId, 0, 0, "href", "/app?c=c"]]), null);

  // The root moved or restyled by the page since `main`: a list waits.
  const holder = document.createElement("form");
  root.before(holder);
  holder.append(root);
  const inForm = patch([["attr", boxId, 0, 0, "class", "box"]]);
  check("a list waits while the root is in a form", typeof inForm === "string" && inForm.includes("<form>"), inForm);
  holder.before(root);
  holder.remove();
  for (const d of ["contents", "inline", "table-row", "none"]) {
    root.style.setProperty("display", d, "important");
    const unboxed = patch([["attr", boxId, 0, 0, "class", "box"]]);
    check("and while the root is display: " + d, typeof unboxed === "string" && unboxed.includes("display is " + d), unboxed);
  }
  root.style.setProperty("display", "block", "important");
  same("and applies once the root is a block again", patch([["attr", boxId, 0, 0, "class", "box"]]), null);

  // A field whose app listens for change only: typing no record carries
  // yet, and typing a change record carries, survive a render.
  const ft = () => root.lastElementChild;
  same("a field that listens for change only", patch([
    ["create", 965, 0, 0, "textarea", ""],
    ["attr", 965, 0, 0, "aria-label", "Note"],
    ["listen", 965, 0, 0, "change", ""],
    ["insert", 965, 0, 0, "", ""],
    ["value", 965, 0, 0, "", "hi"],
  ]), null);
  const typeIn = (el, text) => {
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
    if (!document.execCommand("insertText", false, text)) {
      el.setRangeText(text, el.selectionStart, el.selectionEnd, "end");
      el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }));
    }
  };
  typeIn(ft(), "x");
  ft().dispatchEvent(new Event("change", { bubbles: true }));
  same("a render that resets it", patch([["value", 965, 0, 0, "", ""]]), null);
  same("keeps what the waiting change carries", ft().value, "x");
  r = take();
  check("and the change record says so", r !== null && r.type === "change" && r.value === "x" && take() === null, JSON.stringify(r));
  typeIn(ft(), "y");
  same("a render before any record", patch([["value", 965, 0, 0, "", "z"]]), null);
  same("keeps the typing no record carries yet", ft().value, "zy");
  same("the field goes", patch([["remove", 965, 0, 0, "", ""]]), null);
  takeAll();

  // A value set with no event (a script's `.value =`) on a controlled field
  // whose model has not changed: the render writes the model's value back,
  // for a text field, a colour and a month; typing with no record, and a
  // composition's text, stand.
  {
    const field = (id, type, model) => [
      ["create", id, 0, 0, "input", ""],
      ["attr", id, 0, 0, "type", type],
      ["insert", id, 0, 0, "", ""],
      ["value", id, 0, 0, "", model],
    ];
    same("silent value: three fields", patch([...field(3060, "text", "abc"), ...field(3061, "color", "#336699"), ...field(3062, "month", "2026-11")]), null);
    const el = (id) => $mGet($mById, id).node;
    el(3060).value = "script";
    el(3061).value = "#aa5500";
    el(3062).value = "2027-02";
    same("silent value: a render with the models unchanged", patch([["value", 3060, 0, 0, "", "abc"], ["value", 3061, 0, 0, "", "#336699"], ["value", 3062, 0, 0, "", "2026-11"]]), null);
    same("silent value: the text field shows its model", el(3060).value, "abc");
    same("silent value: the colour shows its model", el(3061).value, "#336699");
    same("silent value: the month shows its model", el(3062).value, "2026-11");
    typeIn(el(3060), "x");
    takeAll();
    same("silent value: a render after typing", patch([["value", 3060, 0, 0, "", "abc"]]), null);
    same("silent value: typing with no record stands after a render", el(3060).value, "abcx");
    // A record the app has yet to answer, a composition, a textarea, a select
    // and a value the field cleans.
    const opt = (id, parent, v) => [["create", id, 0, 0, "option", ""], ["attr", id, 0, 0, "value", v], ["insert", id, parent, 0, "", ""]];
    same("silent value: more fields", patch([
      ...field(3063, "text", "m"),
      ["listen", 3063, 0, 0, "input", ""],
      ["create", 3064, 0, 0, "textarea", ""],
      ["insert", 3064, 0, 0, "", ""],
      ["value", 3064, 0, 0, "", "t"],
      ["create", 3065, 0, 0, "select", ""],
      ["insert", 3065, 0, 0, "", ""],
      ...opt(3066, 3065, "a"),
      ...opt(3067, 3065, "b"),
      ["value", 3065, 0, 0, "", "a"],
      ...field(3068, "color", "#FF0000"),
    ]), null);
    typeIn(el(3063), "q");
    same("silent value: a render with a record waiting", patch([["value", 3063, 0, 0, "", "m"]]), null);
    same("silent value: the text the waiting record carries stands", el(3063).value, "mq");
    takeAll();
    el(3064).value = "zzz";
    el(3065).value = "b";
    same("silent value: a render for a textarea and a select", patch([["value", 3064, 0, 0, "", "t"], ["value", 3065, 0, 0, "", "a"]]), null);
    same("silent value: the textarea shows its model", el(3064).value, "t");
    same("silent value: the select shows its model", el(3065).value, "a");
    same("silent value: a colour in capitals shows its cleaned form", el(3068).value, "#ff0000");
    same("silent value: a render with the models unchanged", patch([["value", 3068, 0, 0, "", "#FF0000"]]), null);
    same("silent value: the cleaned form is what the page last saw", $mGet($mById, 3068).ctl.seen, "#ff0000");
    {
      const area = el(3064);
      area.focus();
      area.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
      area.setRangeText("日", area.value.length, area.value.length, "end");
      area.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: "日" }));
      same("silent value: a render in a composition", patch([["value", 3064, 0, 0, "", "t"]]), null);
      same("silent value: the composition's text stands", area.value, "t日");
      area.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日" }));
    }
    takeAll();
    same("silent value: the other fields go", patch([3063, 3064, 3065, 3068].map((id) => ["remove", id, 0, 0, "", ""])), null);
    same("silent value: the fields go", patch([3060, 3061, 3062].map((id) => ["remove", id, 0, 0, "", ""])), null);
    takeAll();
  }

  // A paste listener: a consuming one takes the paste (the browser inserts
  // nothing) and gives the app the clipboard's text, with the key "files"
  // when the clipboard holds a file; a plain one leaves the default.
  for (const [mode, spec] of [["consuming", "consume"], ["plain", ""]]) {
    same("a " + mode + " paste listener is accepted", patch([
      ["create", 966, 0, 0, "textarea", ""],
      ["attr", 966, 0, 0, "aria-label", "Note"],
      ["listen", 966, 0, 0, "paste", spec],
      ["insert", 966, 0, 0, "", ""],
    ]), null);
    const pasteInto = (init) => {
      const dt = new DataTransfer();
      init(dt);
      const e = new ClipboardEvent("paste", { bubbles: true, cancelable: true, clipboardData: dt });
      ft().dispatchEvent(e);
      return e.defaultPrevented;
    };
    const prevented = pasteInto((dt) => dt.setData("text/plain", "some text"));
    r = take();
    check(mode + " paste: the text, no files", r !== null && r.type === "paste" && r.value === "some text" && r.key === "" && take() === null, JSON.stringify(r));
    same(mode + " paste: the default is " + (spec === "" ? "left" : "prevented"), prevented, spec !== "");
    pasteInto((dt) => dt.items.add(new File(["x"], "a.png", { type: "image/png" })));
    r = take();
    check(mode + " paste: a file gives key files and no text", r !== null && r.type === "paste" && r.value === "" && r.key === "files" && take() === null, JSON.stringify(r));
    same(mode + " paste listener goes", patch([["remove", 966, 0, 0, "", ""]]), null);
    takeAll();
  }

  // An accepting paste listener takes only what it names: a URL or files. The
  // rest is the browser's: not prevented, and no record.
  for (const [spec, urlOk, filesOk] of [["accept:url", true, false], ["accept:files", false, true], ["accept:url,files", true, true]]) {
    same(spec + " listener is accepted", patch([
      ["create", 966, 0, 0, "textarea", ""],
      ["attr", 966, 0, 0, "aria-label", "Note"],
      ["listen", 966, 0, 0, "paste", spec],
      ["insert", 966, 0, 0, "", ""],
    ]), null);
    const pasteWith = (init) => {
      const dt = new DataTransfer();
      init(dt);
      const e = new ClipboardEvent("paste", { bubbles: true, cancelable: true, clipboardData: dt });
      ft().dispatchEvent(e);
      return e.defaultPrevented;
    };
    const png = (dt) => dt.items.add(new File(["x"], "a.png", { type: "image/png" }));
    const text = (dt, t) => dt.setData("text/plain", t);
    const expectTaken = (what, taken, prevented, value, key) => {
      const rec = take();
      if (!taken) {
        check(spec + " " + what + ": left to the browser, no record", rec === null && prevented === false, JSON.stringify(rec) + " prevented " + prevented);
        return;
      }
      check(spec + " " + what + ": taken once", rec !== null && rec.type === "paste" && rec.value === value && rec.key === key && take() === null && prevented === true, JSON.stringify(rec) + " prevented " + prevented);
    };
    let pv = pasteWith((dt) => text(dt, "https://example.com/a?b=1"));
    expectTaken("a URL", urlOk, pv, "https://example.com/a?b=1", "");
    pv = pasteWith((dt) => text(dt, "  http://localhost:3000/x\n"));
    expectTaken("a trimmed localhost URL with a port", urlOk, pv, "http://localhost:3000/x", "");
    pv = pasteWith((dt) => text(dt, "plain words"));
    expectTaken("plain text", false, pv, "", "");
    pv = pasteWith((dt) => text(dt, "https://a.com b"));
    expectTaken("a URL with a word after it", false, pv, "", "");
    pv = pasteWith((dt) => text(dt, "https://a.com\u3000word"));
    expectTaken("a URL with an ideographic space and a word", false, pv, "", "");
    pv = pasteWith((dt) => text(dt, "\u3000https://a.com/z\u2003"));
    expectTaken("a URL with Unicode space at its ends", urlOk, pv, "https://a.com/z", "");
    pv = pasteWith((dt) => text(dt, "https://"));
    expectTaken("a scheme alone", false, pv, "", "");
    pv = pasteWith((dt) => text(dt, "ftp://example.com"));
    expectTaken("another scheme", false, pv, "", "");
    pv = pasteWith(png);
    expectTaken("a file with no text", filesOk, pv, "", "files");
    pv = pasteWith((dt) => { png(dt); text(dt, "a.png"); });
    expectTaken("a file with a filename as text", filesOk, pv, "a.png", "files");
    pv = pasteWith((dt) => { png(dt); text(dt, " https://example.com/p "); });
    if (filesOk || urlOk) expectTaken("a file and a URL", true, pv, urlOk ? "https://example.com/p" : " https://example.com/p ", "files");
    same(spec + " listener goes", patch([["remove", 966, 0, 0, "", ""]]), null);
    takeAll();
  }

  // A main landmark is an element lsc/ui allows: the membrane makes it,
  // and drops it with its node.
  same("a <main> landmark is accepted", patch([
    ["create", 968, 0, 0, "main", ""],
    ["attr", 968, 0, 0, "aria-label", "Page"],
    ["insert", 968, 0, 0, "", ""],
  ]), null);
  check("the <main> is in the page", document.querySelector("main[aria-label=Page]") !== null, "no <main> in the document");
  same("the <main> goes", patch([["remove", 968, 0, 0, "", ""]]), null);
  takeAll();

  // A readonly field takes no paste: an accepting listener on one leaves a URL to the browser.
  same("a readonly accepting field is accepted", patch([
    ["create", 967, 0, 0, "textarea", ""],
    ["attr", 967, 0, 0, "aria-label", "Locked"],
    ["attr", 967, 0, 0, "readonly", ""],
    ["listen", 967, 0, 0, "paste", "accept:url"],
    ["insert", 967, 0, 0, "", ""],
  ]), null);
  {
    const dt = new DataTransfer();
    dt.setData("text/plain", "https://example.com/ro");
    const e = new ClipboardEvent("paste", { bubbles: true, cancelable: true, clipboardData: dt });
    ft().dispatchEvent(e);
    const rec = take();
    check("a readonly field: a URL paste is left to the browser, no record", rec === null && e.defaultPrevented === false, JSON.stringify(rec) + " prevented " + e.defaultPrevented);
  }
  same("the readonly accepting listener goes", patch([["remove", 967, 0, 0, "", ""]]), null);
  takeAll();

  // A removed node's ids are free again in the same list, as lsc/ui's
  // diff frees them; and its waiting records go with it.
  const rowB = lb;
  const rowBId = $mInfo(rowB).id;
  const linkBId = idOf(R.mount, "href", "/app?c=b");
  rowB.querySelector("a").click();
  same("a list that removes a row and takes its link's id", patch([
    ["remove", rowBId, 0, 0, "", ""],
    ["create", linkBId, 0, 0, "p", ""],
    ["insert", linkBId, 0, 0, "", ""],
  ]), null);
  check("makes the new node", !rowB.isConnected && root.lastElementChild.localName === "p");
  same("and the click on the removed row is no record", take(), null);
  same("the new node goes", patch([["remove", linkBId, 0, 0, "", ""]]), null);

  // `dom.reset()`, as `page.render` calls it after a list that
  // stopped part way: the membrane forgets what it mounted but leaves it
  // in place, an open modal closes first, with no record and no lock left,
  // and the next list mounts afresh, keeping the typed text.
  const draft = byId("draft");
  draft.value = "kept through a reset";
  opener.focus();
  same("a modal before the reset", patch(modal), null);
  check("is open", dlg.open);
  const closedBefore = closes;
  $pageReset();
  check(
    "a reset leaves the view in place and closes the modal",
    draft.isConnected && draft.value === "kept through a reset" && !dlg.open && dlg.isConnected,
    draft.isConnected + " " + draft.value + " " + dlg.open
  );
  check("with no lock left", document.documentElement.style.getPropertyValue("overflow") !== "hidden", document.documentElement.getAttribute("style"));
  check("the browser fires its close", await untilDrawn(() => closes > closedBefore), closes);
  same("which is no record", take(), null);
  same("the next list mounts afresh", patch(R.mount), null);
  check("and keeps the typed text", byId("draft") !== draft && byId("draft").value === "kept through a reset", byId("draft") && byId("draft").value);
  takeAll();
  // Email inputs retain text edits and first-paint state even though
  // their native selection API is unavailable. The typed model path must
  // agree with native ui.check and must not widen credential autofill.
  $pageReset();
  const emailMount = R["email-mount"];
  const emailId = idOf(emailMount, "id", "email");
  same("an email input mounts", patch(emailMount), null);
  const emailEl = byId("email");
  same("email control semantics", emailEl.type, "email");
  same("email keyboard hint", emailEl.inputMode, "email");
  emailEl.focus();
  same("email has no selection API", emailEl.selectionStart, null);
  emailEl.value = "first+typed@example.invalid";
  emailEl.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "+typed" }));
  same("email model update rebases queued text", patch(R["email-change"]), null);
  same("queued email edit is retained", emailEl.value, "second+typed@example.invalid");
  const emailEvent = take();
  same("the email event carries the rebased value", emailEvent && emailEvent.value, "second+typed@example.invalid");
  same("and its input type, but no selection, which email has no API for", emailEvent && [emailEvent.selStart, emailEvent.selEnd, emailEvent.selBack, emailEvent.inputType, emailEvent.composing].join(" "), "-1 -1 false insertText false");
  same("email model clears after submit", patch(R["email-clear"]), null);
  same("submit clear reaches the typed field", emailEl.value, "");
  same("email model with whitespace", patch(R["email-spaced"]), null);
  same("native email trims surrounding whitespace", emailEl.value, "space@example.invalid");
  emailEl.value = "space+typed@example.invalid";
  emailEl.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "+typed" }));
  same("model update after sanitized email", patch(R["email-sanitized-next"]), null);
  same("sanitized baseline retains only the typed edit", emailEl.value, "next+typed@example.invalid");
  const sanitizedEmail = take();
  same("sanitized email event matches the control", sanitizedEmail && sanitizedEmail.value, emailEl.value);
  for (const [model, want] of [
    ["\t\f line\r\n@example.invalid \t\f", "line@example.invalid"],
    ["\vkept@example.invalid\v", "\vkept@example.invalid\v"],
    ["\u00a0kept@example.invalid\u00a0", "\u00a0kept@example.invalid\u00a0"],
  ]) {
    same("email model sanitization patch", patch([["value", emailId, 0, 0, "", model]]), null);
    same("email follows native whitespace rules", emailEl.value, want);
  }
  for (const mode of ["none", "text", "decimal", "numeric", "tel", "search", "email", "url"]) {
    same("keyboard hint " + mode, patch([["attr", emailId, 0, 0, "inputmode", mode]]), null);
    same("keyboard hint reflected " + mode, emailEl.inputMode, mode);
  }
  for (const mode of ["", "EMAIL", " email", "email ", "email tel", "javascript:alert(1)"]) {
    const before = emailEl.getAttribute("inputmode");
    const bad = patch([["attr", emailId, 0, 0, "inputmode", mode]]);
    refusedAs("invalid keyboard hint refused " + JSON.stringify(mode), bad);
    same("invalid keyboard hint changes nothing", emailEl.getAttribute("inputmode"), before);
  }
  for (const kind of ["password", "file"]) {
    const bad = patch([["attr", emailId, 0, 0, "type", kind]]);
    refusedAs("unsupported type still refused " + kind, bad);
    same("email type remains", emailEl.type, "email");
  }
  const otp = patch([["attr", emailId, 0, 0, "autocomplete", "one-time-code"]]);
  refusedAs("email keeps credential autofill refused", otp);
  // A credential autocomplete stays refused (its value would reach
  // the app's loop), and so does a value outside the standard's grammar;
  // an autocomplete that asks for no credential, the month type, `min`,
  // `max`, `pattern` and `enterkeyhint` are taken.
  for (const fill of ["cc-number", "billing cc-csc", "current-password", "new-password", "username webauthn", "section-a shipping cc-exp", "card-number", "email email", "shipping", "home name", "Email"]) {
    const before = emailEl.getAttribute("autocomplete");
    refusedAs("autofill refused " + fill, patch([["attr", emailId, 0, 0, "autocomplete", fill]]));
    same("a refused autofill changes nothing", emailEl.getAttribute("autocomplete"), before);
  }
  for (const fill of ["on", "off", "email", "work email", "section-billing billing email", "shipping postal-code", "mobile tel", "username", "bday-month"]) {
    same("autofill taken " + fill, patch([["attr", emailId, 0, 0, "autocomplete", fill]]), null);
    same("autofill reflected " + fill, emailEl.getAttribute("autocomplete"), fill);
  }
  for (const hint of ["enter", "done", "go", "next", "previous", "search", "send"]) {
    same("enter key hint " + hint, patch([["attr", emailId, 0, 0, "enterkeyhint", hint]]), null);
    same("enter key hint reflected " + hint, emailEl.enterKeyHint, hint);
  }
  refusedAs("an enter key hint outside the list is refused", patch([["attr", emailId, 0, 0, "enterkeyhint", "submit"]]));
  same("a pattern is taken", patch([["attr", emailId, 0, 0, "pattern", "[a-z]+@example\\.invalid"]]), null);
  same("the pattern is the field's", emailEl.pattern, "[a-z]+@example\\.invalid");
  refusedAs("an empty pattern is refused", patch([["attr", emailId, 0, 0, "pattern", ""]]));
  refusedAs("a long pattern is refused", patch([["attr", emailId, 0, 0, "pattern", "a".repeat(1025)]]));
  same("a month type is taken", patch([["attr", emailId, 0, 0, "type", "month"]]), null);
  same("the field is a month field", emailEl.getAttribute("type"), "month");
  same("a month bound is taken", patch([["attr", emailId, 0, 0, "min", "2026-01"], ["attr", emailId, 0, 0, "max", "2026-12"]]), null);
  same("the month bounds are the field's", emailEl.min + " " + emailEl.max, "2026-01 2026-12");
  refusedAs("a bound written as no value is refused", patch([["attr", emailId, 0, 0, "min", "soon"]]));
  same("the email type comes back", patch([["attr", emailId, 0, 0, "type", "email"], ["clear", emailId, 0, 0, "min", ""], ["clear", emailId, 0, 0, "max", ""], ["clear", emailId, 0, 0, "pattern", ""], ["clear", emailId, 0, 0, "enterkeyhint", ""], ["attr", emailId, 0, 0, "autocomplete", "email"]]), null);
  takeAll();
  // An input method on an email field: its records say whether it
  // composes and carry the edit's input type, with no selection, which
  // email has no API for; the composition's end gives the closing record.
  emailEl.focus();
  const emailBefore = emailEl.value;
  emailEl.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true, data: "" }));
  emailEl.value = emailBefore + "日";
  emailEl.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertCompositionText", data: "日", isComposing: true }));
  const ec = take();
  same(
    "an email field's record while it composes says so",
    ec && [ec.value === emailBefore + "日", ec.composing, ec.inputType, ec.selStart, ec.selEnd, ec.selBack].join(" "),
    "true true insertCompositionText -1 -1 false",
  );
  emailEl.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日" }));
  const ed = take();
  same(
    "and its closing record does not compose",
    ed && [ed.value === emailBefore + "日", ed.composing, ed.inputType, ed.selStart, ed.selEnd].join(" "),
    "true false insertCompositionText -1 -1",
  );
  same("and nothing more waits after the email's closing record", take(), null);
  takeAll();
  $pageReset();
  emailEl.value = "kept@example.invalid";
  emailEl.focus();
  same("email remount keeps first-paint edits", patch(emailMount), null);
  const remountedEmail = byId("email");
  check("email node is replaced", remountedEmail !== emailEl);
  same("email text survives reset", remountedEmail.value, "kept@example.invalid");
  same("email focus survives reset", document.activeElement, remountedEmail);
  const restoredEmail = take();
  same("email first-paint edit is queued", restoredEmail && restoredEmail.value, "kept@example.invalid");
  takeAll();

  // A text field that becomes a search field, and back, is the
  // same element: only its type changes, so focus and the caret stay.
  $pageReset();
  same("a text field mounts", patch(R["kind-mount"]), null);
  const kindEl = byId("kind");
  same("as a text field", kindEl && kindEl.type, "text");
  kindEl.focus();
  kindEl.setSelectionRange(3, 5);
  for (const [scene, type] of [["kind-search", "search"], ["kind-text", "text"]]) {
    same(scene + ": applies", patch(R[scene]), null);
    same(scene + ": one type patch besides the value", JSON.stringify(R[scene].filter((p) => p[0] !== "value").map((p) => p[0] + " " + p[4])), JSON.stringify(["attr type"]));
    same(scene + ": the same element", byId("kind") === kindEl, true);
    same(scene + ": its type", kindEl.type, type);
    same(scene + ": focus kept", document.activeElement === kindEl, true);
    same(scene + ": caret kept", kindEl.selectionStart + "," + kindEl.selectionEnd, "3,5");
    same(scene + ": value kept", kindEl.value, "hello world");
  }
  takeAll();

  // The typed fields beside email and time: url and tel are text fields
  // (url trims, as email does); number, date and datetime-local take a
  // value whole, as time does.
  $pageReset();
  same("typed fields mount", patch(R["types-mount"]), null);
  for (const [id, type, value] of [
    ["link", "url", "https://example.invalid/a"],
    ["phone", "tel", "+1 555 0100"],
    ["count", "number", "12"],
    ["day", "date", "2026-11-30"],
    ["slot", "datetime-local", "2026-11-30T09:30"],
  ]) {
    const el = byId(id);
    same(id + ": its type", el && el.type, type);
    same(id + ": its value", el && el.value, value);
  }
  const linkEl = byId("link");
  linkEl.focus();
  linkEl.setSelectionRange(8, 8);
  same("a url field has a caret", linkEl.selectionStart, 8);
  linkEl.value = "https://example.invalid/a2";
  linkEl.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: "2" }));
  const linkEvent = take();
  same("a url field's input is a record with its text", linkEvent && linkEvent.value, "https://example.invalid/a2");
  takeAll();
  same("typed fields change", patch(R["types-next"]), null);
  for (const [id, value] of [
    ["link", "https://example.invalid/b"],
    ["phone", "+1 555 0199"],
    ["count", ""],
    ["day", "2026-12-01"],
    ["slot", "2026-12-01T08:00"],
  ]) {
    same(id + ": its changed value", byId(id) && byId(id).value, value);
  }
  takeAll();
  // A number the browser can't read. The model holds "12"; the person
  // types "-", so the field reports "" while it still shows the text
  // (validity.badInput), and the record waits, untaken. The model then
  // sends "", which differs from the "12" the app knew. The record still
  // waits, so the person's latest choice ("") stands; it is what the field
  // already reports, so the membrane writes nothing and the half-typed
  // text stays. A write would clear badInput.
  const countId = idOf(R["types-mount"], "id", "count");
  const countEl = byId("count");
  same("a number the model sets", patch([["value", countId, 0, 0, "", "12"]]), null);
  same("a number the model set", countEl.value, "12");
  takeAll();
  countEl.focus();
  countEl.select();
  document.execCommand("insertText", false, "-");
  same("an unreadable number reports nothing", countEl.value, "");
  check("an unreadable number holds the typed text", countEl.validity.badInput, "badInput is false after typing -");
  same("a model value of nothing, with the record waiting", patch([["value", countId, 0, 0, "", ""]]), null);
  check("the typed text survives the model's nothing", countEl.validity.badInput, "badInput is false after the patch");
  const countRecord = take();
  same("an unreadable number's record", countRecord && countRecord.value, "");
  takeAll();
  $pageReset();
  const phoneEl = byId("phone");
  phoneEl.value = "+1 555 0142";
  same("typed fields remount", patch(R["types-mount"]), null);
  check("the phone field is replaced", byId("phone") !== phoneEl);
  same("typed phone text survives reset", byId("phone") && byId("phone").value, "+1 555 0142");
  takeAll();

  // Focus and blur on an element that takes focus but is no control: a list
  // item with a tabindex and a link with an href. The record carries no
  // value, and the link's own activation is left to the browser.
  // A page of its own, with no click listener above the link.
  $pageReset();
  const focusables = [
    { n: 981, tag: "li", attrs: [["tabindex", "0"]] },
    { n: 982, tag: "li", attrs: [["tabindex", "-1"]] },
    { n: 983, tag: "a", attrs: [["href", "/app?c=c"]] },
  ];
  for (const f of focusables) {
    same("a focusable <" + f.tag + "> mounts with focus and blur listeners", patch([
      ["create", f.n, 0, 0, f.tag, ""],
      ["attr", f.n, 0, 0, "id", "fx" + f.n],
      ...f.attrs.map((a) => ["attr", f.n, 0, 0, a[0], a[1]]),
      ["listen", f.n, 0, 0, "focus", ""],
      ["listen", f.n, 0, 0, "blur", ""],
      ["insert", f.n, 0, 0, "", ""],
    ]), null);
    takeAll();
    const el = byId("fx" + f.n);
    el.focus();
    let r = take();
    check(f.tag + " " + JSON.stringify(f.attrs) + ": focus is a record with no value", r !== null && r.type === "focus" && r.value === "" && r.checked === false && r.seq === 0 && take() === null, JSON.stringify(r));
    el.blur();
    r = take();
    check(f.tag + " " + JSON.stringify(f.attrs) + ": blur is a record with no value", r !== null && r.type === "blur" && r.value === "" && r.checked === false && r.seq === 0 && take() === null, JSON.stringify(r));
    if (f.tag === "a") {
      // The harness's listener on the document records whether the membrane
      // prevented the click, then stops the navigation.
      el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      same("a link that listens for focus and blur: its click is not prevented", lastPrevented(), "click:false");
      takeAll();
    }
  }
  // `read_only:`, `on_focus:` and `on_blur:` on an input, a textarea and a
  // date field. Neither event bubbles: the root hears each field's own in
  // capture, and its record carries the field's value as it stands, which the
  // app never took (it listens for neither input nor change), so a blur
  // gives it what was typed. A focus record changes nothing the app is taken to
  // know; a blur record hands the app the text, as a change does.
  $pageReset();
  same("the fields mount", patch(R["fields-mount"]), null);
  takeAll();
  const fieldIds = { amount: idOf(R["fields-mount"], "id", "amount"), note: idOf(R["fields-mount"], "id", "note"), due: idOf(R["fields-mount"], "id", "due") };
  const firstValue = { amount: "1234.5", note: "a note", due: "2026-11-30" };
  const typedValue = { amount: "12", note: "typed", due: "2026-12-24" };
  for (const id of ["amount", "note", "due"]) {
    const el = byId(id);
    same(id + ": not read-only at first", el.readOnly, false);
    takeAll();
    el.focus();
    let r = take();
    check(id + ": focus is a record with the value", r !== null && r.type === "focus" && r.id === fieldIds[id] && r.value === firstValue[id] && r.checked === false && r.seq === 0 && take() === null, JSON.stringify(r));
    el.value = typedValue[id];
    el.blur();
    r = take();
    check(id + ": blur is a record with the value as typed", r !== null && r.type === "blur" && r.id === fieldIds[id] && r.value === typedValue[id] && r.checked === false && r.seq === 0 && take() === null, JSON.stringify(r));
    el.value = firstValue[id];
  }
  const quietEl = byId("quiet");
  quietEl.focus();
  quietEl.blur();
  same("a field that listens for neither gives no record", take(), null);
  // Focus that goes from one field to another is a blur and a focus.
  byId("amount").focus();
  takeAll();
  byId("note").focus();
  const focusMoves = takeAll().map((r) => r.type + " " + r.id);
  same("focus moving between fields", JSON.stringify(focusMoves), JSON.stringify(["blur " + fieldIds.amount, "focus " + fieldIds.note]));
  byId("note").blur();
  takeAll();
  // A blur hands the app the field's text, as a change does: what the app
  // sends next is its answer, so the field takes it even where it is the
  // text the app sent before (an amount retyped as "1234.5" and formatted
  // back to what it was).
  byId("amount").focus();
  byId("amount").value = "12";
  byId("amount").blur();
  takeAll();
  same("the app answers the blur with the value it sent before", patch(R["fields-again"]), null);
  same("a blur-only field takes that answer, not what was typed", byId("amount").value, "1234.5");
  takeAll();
  // The app answers a blur with a value of its own, which the field takes.
  byId("amount").focus();
  takeAll();
  byId("amount").value = "12";
  byId("note").value = "typed";
  byId("due").value = "2026-12-24";
  byId("amount").blur();
  const blurAmount = take();
  check("blur carries the text the app then reformats", blurAmount !== null && blurAmount.type === "blur" && blurAmount.value === "12" && take() === null, JSON.stringify(blurAmount));
  same("the app's reformatted values apply", patch(R["fields-format"]), null);
  same("the amount is reformatted", byId("amount").value, "12.00");
  same("the note is reformatted", byId("note").value, "typed!");
  same("the date is reformatted", byId("due").value, "2026-12-25");
  check("reformatting queues no record", take() === null);
  // readonly is native: the field keeps focus and takes no text, and it is
  // no more disabled for it.
  same("readonly is taken", patch(R["fields-readonly"]), null);
  for (const id of ["amount", "note", "due"]) {
    const el = byId(id);
    same(id + ": read-only", el.readOnly, true);
    same(id + ": not disabled", el.disabled, false);
    check(id + ": matches :read-only and not :disabled", el.matches(":read-only") && !el.matches(":disabled"));
    el.focus();
    same(id + ": still takes focus", document.activeElement, el);
    el.blur();
  }
  takeAll();
  for (const id of ["amount", "note"]) {
    const el = byId(id);
    const before = el.value;
    el.focus();
    document.execCommand("insertText", false, "9");
    same(id + ": read-only takes no typing", el.value, before);
    el.blur();
  }
  check("typing into read-only fields queued no input record", takeAll().every((r) => r.type === "focus" || r.type === "blur"));
  same("readonly is taken off", patch(R["fields-editable"]), null);
  for (const id of ["amount", "note", "due"]) same(id + ": editable again", byId(id).readOnly, false);
  takeAll();

  // `indeterminate:` on a checkbox is the element's `indeterminate` property
  // (no attribute), set at mount and on each render, and a click clears it:
  // a render whose model still says true sets it again, but not while the
  // click's record waits for the app, which answers it first.
  $pageReset();
  same("the indeterminate box mounts", patch(R["indet-mount"]), null);
  takeAll();
  const tri = byId("tri");
  same("it is indeterminate at mount", tri.indeterminate, true);
  same("and unchecked", tri.checked, false);
  check("with no indeterminate attribute", !tri.hasAttribute("indeterminate"));
  same("a patch to false clears it", patch(R["indet-off"]), null);
  same("so it is not indeterminate", tri.indeterminate, false);
  same("a patch to true sets it", patch(R["indet-on"]), null);
  same("so it is again", tri.indeterminate, true);
  same("the same view again leaves it set", patch(R["indet-again"]), null);
  same("still indeterminate", tri.indeterminate, true);
  // A user's click clears it, and checks the box.
  tri.click();
  same("a click clears the property", tri.indeterminate, false);
  same("and checks the box", tri.checked, true);
  same("a render while the click's record waits", patch(R["indet-again"]), null);
  same("leaves the property to the app's answer", tri.indeterminate, false);
  same("and the click's choice", tri.checked, true);
  const clicked = takeAll();
  check("the click is a change record with the box checked", clicked.length > 0 && clicked[0].type === "change" && clicked[0].checked === true, JSON.stringify(clicked));
  // The app took the click and its model still says indeterminate and
  // unchecked: the next render sets both again, as it does a checked state.
  same("the app keeps the state it had", patch(R["indet-again"]), null);
  same("so the dash comes back", tri.indeterminate, true);
  same("and the box is unchecked again", tri.checked, false);
  // A click the app answers with a model that is no longer indeterminate
  // leaves it clear.
  tri.click();
  takeAll();
  same("the app answers with no dash", patch(R["indet-off"]), null);
  same("it stays clear", tri.indeterminate, false);
  // A render sets it where it differs from the element's own, whatever
  // the membrane last sent: the page cleared it behind the membrane's back.
  same("the model says indeterminate", patch(R["indet-on"]), null);
  tri.indeterminate = false;
  same("the same view once the element lost it", patch(R["indet-again"]), null);
  same("sets it", tri.indeterminate, true);
  takeAll();

  // `ui.onPageKey`: a `Page+` key binding on a nested node fires for a key
  // with focus on nothing, the first drawn node in document order taking it.
  {
    $pageReset();
    takeAll();
    const pk = (init) => document.body.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "j", ...init }));
    const sent = (init) => document.body.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "j", ...init }));
    const fired = () => {
      const got = takeAll().filter((x) => x.type === "keydown");
      return got.map((x) => x.key + "@" + x.id).join(",");
    };
    same("page keys: nested nodes with Page+ bindings mount", patch([
      ["create", 3004, 0, 0, "div", ""],
      ["listen", 3004, 0, 0, "keydown", "Page+t"],
      ["listen", 3004, 0, 0, "keydown", "w"],
      ["insert", 3004, 0, 0, "", ""],
      ["create", 3000, 0, 0, "div", ""],
      ["create", 3001, 0, 0, "div", ""],
      ["listen", 3001, 0, 0, "keydown", "Page+j"],
      ["insert", 3001, 3000, 0, "", ""],
      ["create", 3002, 0, 0, "div", ""],
      ["listen", 3002, 0, 0, "keydown", "Page+j"],
      ["listen", 3002, 0, 0, "keydown", "Page+x"],
      ["listen", 3002, 0, 0, "keydown", "Page+w"],
      ["listen", 3002, 0, 0, "keydown", "v"],
      ["create", 3003, 0, 0, "input", ""],
      ["attr", 3003, 0, 0, "type", "text"],
      ["attr", 3003, 0, 0, "aria-label", "q"],
      ["insert", 3003, 3002, 0, "", ""],
      ["insert", 3000, 0, 0, "", ""],
      ["insert", 3002, 0, 0, "", ""],
    ]), null);
    const nodeOf = (id) => $mGet($mById, id).node;
    const a = nodeOf(3001);
    const b = nodeOf(3002);
    const field = nodeOf(3003);
    same("page keys: a taken key's default is prevented", sent({}), false);
    same("page keys: a nested binding fires from the body", fired(), "Page+j@3001");
    same("page keys: a key nothing binds keeps its default", sent({ key: "q" }), true);
    takeAll();
    pk({ key: "x" });
    same("page keys: the later node's other key fires", fired(), "Page+x@3002");
    pk({ key: "q" });
    same("page keys: an unbound key fires nothing", fired(), "");
    pk({ key: "t" });
    same("page keys: a Page+ binding on the view's top element fires", fired(), "Page+t@3004");
    pk({ key: "w" });
    same("page keys: the top element's plain binding goes before a nested Page+ one", fired(), "w@3004");
    pk({ key: "v" });
    same("page keys: a nested node's plain binding never fires from the body", fired(), "");
    // A node that is not drawn takes no key through one that is: its ancestor's binding stays its own.
    same("page keys: an undrawn ancestor and a drawn child mount", patch([
      ["create", 3020, 0, 0, "div", ""],
      ["listen", 3020, 0, 0, "keydown", "Page+g"],
      ["create", 3021, 0, 0, "div", ""],
      ["listen", 3021, 0, 0, "keydown", "Page+h"],
      ["insert", 3021, 3020, 0, "", ""],
      ["insert", 3020, 0, 0, "", ""],
    ]), null);
    nodeOf(3020).style.visibility = "hidden";
    nodeOf(3021).style.visibility = "visible";
    pk({ key: "g" });
    same("page keys: an undrawn ancestor's binding does not fire through its drawn child", fired(), "");
    pk({ key: "h" });
    same("page keys: the drawn child's own binding fires", fired(), "Page+h@3021");
    same("page keys: they go", patch([["remove", 3020, 0, 0, "", ""]]), null);
    // Exclusions: the page's conditions for a key binding.
    field.focus();
    field.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key: "j" }));
    same("page keys: typing in a field fires nothing", fired(), "");
    field.blur();
    // Focus inside a node that has a `Page+` binding: a button, which types nothing, takes the key as an element does.
    same("page keys: buttons inside a registered node and inside the top element mount", patch([
      ["create", 3005, 0, 0, "button", ""],
      ["insert", 3005, 3002, 0, "", ""],
      ["create", 3006, 0, 0, "button", ""],
      ["insert", 3006, 3004, 0, "", ""],
    ]), null);
    for (const [id, key] of [[3005, "x"], [3006, "t"]]) {
      const btn = nodeOf(id);
      btn.focus();
      same("page keys: " + key + " with focus inside its node keeps its default", btn.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, key })), true);
      same("page keys: and fires nothing (never from the element or below it)", fired(), "");
      btn.blur();
    }
    pk({ ctrlKey: true });
    same("page keys: Ctrl+j is not j", fired(), "");
    pk({ shiftKey: true });
    same("page keys: Shift+j is not j", fired(), "");
    pk({ isComposing: true });
    same("page keys: an IME composition fires nothing", fired(), "");
    pk({ keyCode: 229 });
    same("page keys: keyCode 229 fires nothing", fired(), "");
    const stop = (e) => e.preventDefault();
    document.body.addEventListener("keydown", stop);
    pk({});
    document.body.removeEventListener("keydown", stop);
    same("page keys: a key the page took first fires nothing", fired(), "");
    // Hidden or inert nodes are skipped, and the next in document order takes the key.
    a.hidden = true;
    pk({});
    same("page keys: a hidden node is skipped", fired(), "Page+j@3002");
    a.hidden = false;
    a.inert = true;
    pk({});
    same("page keys: an inert node is skipped", fired(), "Page+j@3002");
    a.inert = false;
    const wrap = nodeOf(3000);
    wrap.hidden = true;
    pk({});
    same("page keys: a node under a hidden parent is skipped", fired(), "Page+j@3002");
    wrap.hidden = false;
    for (let i = 0; i < 3; i++) {
      pk({});
      same("page keys: document order decides, the first takes the key (" + i + ")", fired(), "Page+j@3001");
    }
    // An open layer holds them back.
    same("page keys: a popover opens", patch([
      ["create", 3010, 0, 0, "div", ""],
      ["attr", 3010, 0, 0, "popover", "auto"],
      ["insert", 3010, 0, 0, "", ""],
      ["showPopover", 3010, 0, 0, "", ""],
    ]), null);
    pk({});
    same("page keys: an open popover holds them back", fired(), "");
    nodeOf(3010).hidePopover();
    takeAll();
    same("page keys: the popover goes", patch([["remove", 3010, 0, 0, "", ""]]), null);
    same("page keys: a dialog opens as a modal", patch([
      ["create", 3011, 0, 0, "dialog", ""],
      ["insert", 3011, 0, 0, "", ""],
      ["showModal", 3011, 0, 0, "", ""],
    ]), null);
    pk({});
    same("page keys: an open modal holds them back", fired(), "");
    nodeOf(3011).close();
    takeAll();
    same("page keys: the dialog goes", patch([["remove", 3011, 0, 0, "", ""]]), null);
    pk({});
    same("page keys: and they fire again", fired(), "Page+j@3001");
    // Refusals.
    refused("a page binding that consumes", [["listen", 3001, 0, 0, "keydown", "Page+Consume+Escape"]]);
    refused("a page binding written twice", [["listen", 3001, 0, 0, "keydown", "Page+Page+j"]]);
    refused("a page binding with Shift and a punctuation key", [["listen", 3001, 0, 0, "keydown", "Page+Shift+["]]);
    // Unlisten and unmount unregister.
    same("page keys: a binding is taken off", patch([["unlisten", 3001, 0, 0, "keydown", "Page+j"]]), null);
    pk({});
    same("page keys: it fires no more, the next node takes the key", fired(), "Page+j@3002");
    same("page keys: a nested node goes with its parent", patch([["remove", 3000, 0, 0, "", ""]]), null);
    same("page keys: its binding is gone from the registry", $mPages.has(3001), false);
    pk({});
    same("page keys: the node left still takes it", fired(), "Page+j@3002");
    same("page keys: the last node goes", patch([["remove", 3002, 0, 0, "", ""]]), null);
    pk({});
    same("page keys: none left, none fires", fired(), "");
    same("page keys: only the top element's binding is left", $mPages.size, 1);
    same("page keys: the top element goes", patch([["remove", 3004, 0, 0, "", ""]]), null);
    same("page keys: and the registry is empty", $mPages.size, 0);
    takeAll();
  }

  {
    // A callback a list's patches emit as they apply (a placed
    // record, from the open that places the layer) is of that list's render,
    // not the one before.
    takeAll();
    same("render stamp: an anchor", patch([
      ["create", 3021, 0, 0, "button", ""],
      ["attr", 3021, 0, 0, "id", "stampa"],
      ["insert", 3021, 0, 0, "", ""],
    ]), null);
    const open = (id, listen) => [
      ...(listen ? [["create", id, 0, 0, "div", ""], ["attr", id, 0, 0, "popover", "auto"], ["attr", id, 0, 0, "anchor", "stampa start 4 top"]] : []),
      ["listen", id, 0, 0, "placed", ""],
      ...(listen ? [["insert", id, 0, 0, "", ""]] : []),
      ["showPopover", id, 0, 0, "", ""],
    ];
    same("render stamp: mount and open in one list", patch(open(3020, true)), null);
    const now = $pageLists(true);
    const got = takeAll().filter((r) => r.id === 3020);
    check("render stamp: onPlaced of the mounting list comes, with that list's render", got.length === 1 && got[0].type === "placed" && got[0].render === now, JSON.stringify([got, now]));
    // A listener replaced in the same list as the open.
    same("render stamp: a popover shut", patch([["hidePopover", 3020, 0, 0, "", ""], ["unlisten", 3020, 0, 0, "placed", ""]]), null);
    takeAll();
    same("render stamp: a listener put back and the popover opened in one list", patch(open(3020, false)), null);
    const now2 = $pageLists(true);
    const got2 = takeAll().filter((r) => r.id === 3020);
    check("render stamp: that record carries the new render", got2.length === 1 && got2[0].type === "placed" && got2[0].render === now2 && now2 === now + 2, JSON.stringify([got2, now, now2]));
    // The other records a list's patches emit keep the render before the list:
    // a light dismiss the browser made, caught up by the next list's open, is
    // of the render the user saw.
    same("render stamp: a popover with a toggle listener opens", patch([
      ["create", 3022, 0, 0, "div", ""],
      ["attr", 3022, 0, 0, "popover", "auto"],
      ["listen", 3022, 0, 0, "toggle", ""],
      ["insert", 3022, 0, 0, "", ""],
      ["showPopover", 3022, 0, 0, "", ""],
    ]), null);
    takeAll();
    $mGet($mById, 3022).node.hidePopover();
    same("render stamp: the browser's close is no record until a list catches it up", $mHead === $mTail, true);
    const seen = $pageLists(true);
    same("render stamp: the next list opens it again", patch([["showPopover", 3022, 0, 0, "", ""]]), null);
    const got3 = takeAll().filter((r) => r.id === 3022 && r.type === "toggle");
    check("render stamp: the toggle a list catches up is of the render before it", got3.length === 1 && got3[0].render === seen, JSON.stringify([got3, seen]));
    // A layer the browser opened (a `popovertarget` press), caught up by the
    // next list: its placed record is of the render the user saw too.
    same("render stamp: a placed popover, shut", patch([
      ["create", 3023, 0, 0, "div", ""],
      ["attr", 3023, 0, 0, "popover", "auto"],
      ["attr", 3023, 0, 0, "anchor", "stampa start 4 top"],
      ["listen", 3023, 0, 0, "placed", ""],
      ["insert", 3023, 0, 0, "", ""],
    ]), null);
    takeAll();
    $mGet($mById, 3023).node.showPopover();
    const seen2 = $pageLists(true);
    same("render stamp: the list's own open catches the browser's up", patch([["showPopover", 3023, 0, 0, "", ""]]), null);
    const got4 = takeAll().filter((r) => r.id === 3023 && r.type === "placed");
    check("render stamp: a catch-up's placed record is of the render before the list", got4.length === 1 && got4[0].render === seen2, JSON.stringify([got4, seen2]));
    same("render stamp: that popover goes", patch([["remove", 3023, 0, 0, "", ""]]), null);
    takeAll();
    // Records keep the order of their renders, which `dom.oldest` reads: a
    // placed record that waits for its list's render does not pass a record
    // of the same list that came before it.
    same("render stamp: a field with a blur listener", patch([
      ["create", 3024, 0, 0, "input", ""],
      ["listen", 3024, 0, 0, "blur", ""],
      ["insert", 3024, 0, 0, "", ""],
    ]), null);
    $mGet($mById, 3024).node.focus();
    takeAll();
    same("render stamp: a placed layer opens with focus in the field", patch(open(3025, true)), null);
    const oldest = $pageOldest(true);
    const got5 = takeAll();
    check("render stamp: the blur of the field comes first, of the render before, then the layer's placed record, of the list's", got5.length === 2 && got5[0].type === "blur" && got5[0].id === 3024 && got5[0].render === oldest && got5[1].type === "placed" && got5[1].id === 3025 && got5[1].render === oldest + 1, JSON.stringify([got5.map((r) => r.type + "@" + r.render), oldest]));
    same("render stamp: the field and the layer go", patch([["remove", 3025, 0, 0, "", ""], ["remove", 3024, 0, 0, "", ""]]), null);
    takeAll();
    // A list whose open throws partway stops; the layer's placed record then
    // comes from the list's settle, at the list's render, and is not lost.
    same("render stamp: a placed popover for a throwing open", patch([
      ["create", 3026, 0, 0, "div", ""],
      ["attr", 3026, 0, 0, "popover", "auto"],
      ["attr", 3026, 0, 0, "anchor", "stampa start 4 top"],
      ["listen", 3026, 0, 0, "placed", ""],
      ["insert", 3026, 0, 0, "", ""],
    ]), null);
    takeAll();
    {
      const realPlace = $mPlace;
      let thrown = 0;
      $mPlace = (info) => {
        if (thrown++ === 0) throw new Error("stub: the first place throws");
        return realPlace(info);
      };
      let problem;
      try {
        problem = patch([["showPopover", 3026, 0, 0, "", ""]]);
      } finally {
        $mPlace = realPlace;
      }
      const now6 = $pageLists(true);
      const got6 = takeAll().filter((r) => r.id === 3026 && r.type === "placed");
      check("render stamp: an open that throws stops the list", typeof problem === "string" && thrown >= 1, JSON.stringify([problem, thrown]));
      check("render stamp: the layer's placed record still comes, from the settle, of the list's render", got6.length === 1 && got6[0].render === now6, JSON.stringify([got6, now6]));
    }
    same("render stamp: that popover goes", patch([["remove", 3026, 0, 0, "", ""]]), null);
    takeAll();
    same("render stamp: the toggle popover goes", patch([["remove", 3022, 0, 0, "", ""]]), null);
    takeAll();
    same("render stamp: the anchor and popover go", patch([["remove", 3020, 0, 0, "", ""], ["remove", 3021, 0, 0, "", ""]]), null);
    takeAll();
  }

  // `ui.noImplicitSubmit()`: Enter in a one-line field under the element
  // submits no form, held or not, and sends no message; the fields of the
  // form outside it, a button, a textarea, a select, a checkbox and a
  // composition keep what the browser does; a field's own Enter binding
  // still sends its message.
  {
    takeAll();
    const field = (id, parent, type) => [["create", id, 0, 0, "input", ""], ["attr", id, 0, 0, "type", type], ["insert", id, parent, 0, "", ""]];
    same("no implicit submit: a form around a group", patch([
      ["create", 3030, 0, 0, "form", ""],
      ["create", 3031, 0, 0, "div", ""],
      ["attr", 3031, 0, 0, "noimplicitsubmit", ""],
      ["create", 3032, 0, 0, "div", ""],
      ["insert", 3030, 0, 0, "", ""],
      ["insert", 3031, 3030, 0, "", ""],
      ["insert", 3032, 3031, 0, "", ""],
      ...field(3033, 3031, "text"),
      ...field(3034, 3032, "email"),
      ...field(3035, 3030, "text"),
      ...field(3036, 3031, "checkbox"),
      ["create", 3037, 0, 0, "textarea", ""],
      ["insert", 3037, 3031, 0, "", ""],
      ["create", 3038, 0, 0, "select", ""],
      ["insert", 3038, 3031, 0, "", ""],
      ["create", 3039, 0, 0, "button", ""],
      ["attr", 3039, 0, 0, "type", "button"],
      ["insert", 3039, 3031, 0, "", ""],
      ...field(3040, 3031, "text"),
      ["listen", 3040, 0, 0, "keydown", "Enter"],
    ]), null);
    const at = (id) => $mGet($mById, id).node;
    const enter = (id, init) => {
      takeAll();
      key(at(id), { key: "Enter", ...init });
      return JSON.stringify([lastPrevented(), takeAll().map((r) => r.type)]);
    };
    same("no implicit submit: Enter in a field of the group is prevented", enter(3033, {}), '["keydown:true",[]]');
    same("no implicit submit: held, too", enter(3033, { repeat: true }), '["keydown:true",[]]');
    same("no implicit submit: in a field a level down", enter(3034, {}), '["keydown:true",[]]');
    same("no implicit submit: with Shift", enter(3033, { shiftKey: true }), '["keydown:true",[]]');
    same("no implicit submit: not in a composition", enter(3033, { isComposing: true }), '["keydown:false",[]]');
    same("no implicit submit: not a field outside the group", enter(3035, {}), '["keydown:false",[]]');
    same("no implicit submit: not a checkbox", enter(3036, {}), '["keydown:false",[]]');
    same("no implicit submit: not a textarea", enter(3037, {}), '["keydown:false",[]]');
    same("no implicit submit: not a select", enter(3038, {}), '["keydown:false",[]]');
    same("no implicit submit: not a button", enter(3039, {}), '["keydown:false",[]]');
    same("no implicit submit: a field's own Enter still sends its message", enter(3040, {}), '["keydown:true",["keydown"]]');
    same("no implicit submit: held, its own Enter sends none", enter(3040, { repeat: true }), '["keydown:true",[]]');
    same("no implicit submit: the attribute goes", patch([["clear", 3031, 0, 0, "noimplicitsubmit", ""]]), null);
    same("no implicit submit: Enter in the field is the browser's again", enter(3033, {}), '["keydown:false",[]]');
    same("no implicit submit: a value is refused", patch([["attr", 3031, 0, 0, "noimplicitsubmit", "x"]]), "the membrane refused patch 0 (attr): noimplicitsubmit takes no value");
    same("no implicit submit: the form goes", patch([["remove", 3030, 0, 0, "", ""]]), null);
    takeAll();
  }

  // A bare Enter binding on a container leaves Enter on a link, a button or a
  // summary inside it to the control: the browser follows the link and no
  // message is sent; Enter on the container itself, on a plain element
  // inside it, and on a binding of the control's own still sends.
  {
    takeAll();
    same("enter nested: a bound item around a link, a button, a summary, a chord and text", patch([
      ["create", 3050, 0, 0, "li", ""],
      ["attr", 3050, 0, 0, "tabindex", "0"],
      ["listen", 3050, 0, 0, "keydown", "Enter"],
      ["insert", 3050, 0, 0, "", ""],
      ["create", 3051, 0, 0, "a", ""],
      ["attr", 3051, 0, 0, "href", "#booking"],
      ["insert", 3051, 3050, 0, "", ""],
      ["create", 3052, 0, 0, "span", ""],
      ["insert", 3052, 3051, 0, "", ""],
      ["create", 3053, 0, 0, "button", ""],
      ["attr", 3053, 0, 0, "type", "button"],
      ["insert", 3053, 3050, 0, "", ""],
      ["create", 3054, 0, 0, "span", ""],
      ["insert", 3054, 3050, 0, "", ""],
      ["create", 3055, 0, 0, "a", ""],
      ["attr", 3055, 0, 0, "href", "#own"],
      ["listen", 3055, 0, 0, "keydown", "Enter"],
      ["insert", 3055, 3050, 0, "", ""],
      ["create", 3056, 0, 0, "details", ""],
      ["insert", 3056, 3050, 0, "", ""],
      ["create", 3057, 0, 0, "summary", ""],
      ["insert", 3057, 3056, 0, "", ""],
      ["create", 3058, 0, 0, "button", ""],
      ["attr", 3058, 0, 0, "type", "button"],
      ["listen", 3050, 0, 0, "keydown", "Ctrl+Enter"],
      ["listen", 3050, 0, 0, "keydown", "Shift+Enter"],
      ["listen", 3050, 0, 0, "keydown", "Alt+Enter"],
      ["listen", 3050, 0, 0, "keydown", "Meta+Enter"],
      ["insert", 3058, 3050, 0, "", ""],
    ]), null);
    const nat = (id) => $mGet($mById, id).node;
    const enterAt = (id, init) => {
      takeAll();
      key(nat(id), { key: "Enter", ...init });
      return JSON.stringify([lastPrevented(), takeAll().map((r) => r.id)]);
    };
    same("enter nested: Enter on the item is its binding", enterAt(3050, {}), '["keydown:true",[3050]]');
    same("enter nested: Enter on a plain element inside is its binding", enterAt(3054, {}), '["keydown:true",[3050]]');
    same("enter nested: Enter on a link inside is the browser's", enterAt(3051, {}), '["keydown:false",[]]');
    same("enter nested: Enter on the link's child is the browser's", enterAt(3052, {}), '["keydown:false",[]]');
    same("enter nested: Enter on a button inside is the browser's", enterAt(3053, {}), '["keydown:false",[]]');
    same("enter nested: a link's own binding still sends", enterAt(3055, {}), '["keydown:true",[3055]]');
    same("enter nested: Enter on a summary inside is the browser's", enterAt(3057, {}), '["keydown:false",[]]');
    same("enter nested: held, a button's Enter is the browser's too", enterAt(3053, { repeat: true }), '["keydown:false",[]]');
    same("enter nested: Ctrl+Enter on a button inside is still the item's binding", enterAt(3058, { ctrlKey: true }), '["keydown:true",[3050]]');
    same("enter nested: Shift+Enter on a button inside is still the item's binding", enterAt(3058, { shiftKey: true }), '["keydown:true",[3050]]');
    same("enter nested: Alt+Enter on a button inside is still the item's binding", enterAt(3058, { altKey: true }), '["keydown:true",[3050]]');
    same("enter nested: Meta+Enter on a button inside is still the item's binding", enterAt(3058, { metaKey: true }), '["keydown:true",[3050]]');
    same("enter nested: the item goes", patch([["remove", 3050, 0, 0, "", ""]]), null);
    takeAll();
  }

  // `lsc-keycopy`: listen stays strictly validated, unlisten with "" is
  // allowed on an HTML element and drops the listener, unlisten with a
  // non-empty invalid value or on an svg is refused.
  {
    const kcBad = "the membrane refused patch 0 (listen): lsc-keycopy is a Ctrl, Meta or Mod chord, a newline, the text";
    same("keycopy: create node", patch([["create", 3070, 0, 0, "div", ""], ["insert", 3070, 0, 0, "", ""]]), null);
    same("keycopy: empty listen refused", patch([["listen", 3070, 0, 0, "lsc-keycopy", ""]]), kcBad);
    same("keycopy: bare chord listen refused", patch([["listen", 3070, 0, 0, "lsc-keycopy", "c\nCode 7"]]), kcBad);
    same("keycopy: Page chord listen refused", patch([["listen", 3070, 0, 0, "lsc-keycopy", "Page+Mod+c\nCode 7"]]), kcBad);
    same("keycopy: Consume chord listen refused", patch([["listen", 3070, 0, 0, "lsc-keycopy", "Consume+Mod+c\nCode 7"]]), kcBad);
    same("keycopy: valid listen applies", patch([["listen", 3070, 0, 0, "lsc-keycopy", "Mod+c\nCode 7"]]), null);
    same("keycopy: unlisten with invalid value refused", patch([["unlisten", 3070, 0, 0, "lsc-keycopy", "bad"]]), "the membrane refused patch 0 (unlisten): lsc-keycopy is a Ctrl, Meta or Mod chord, a newline, the text");
    same("keycopy: unlisten applies", patch([["unlisten", 3070, 0, 0, "lsc-keycopy", ""]]), null);
    same("keycopy: unlisten on svg refused", patch([["create", 3071, 0, 0, "svg", ""], ["unlisten", 3071, 0, 0, "lsc-keycopy", ""]]), "the membrane refused patch 1 (unlisten): an svg element takes no unlisten");
    same("keycopy: cleanup", patch([["remove", 3070, 0, 0, "", ""]]), null);
  }

  // Split-owner `popupof` (`^<id>`): malformed values and `^<id>` on `anchor`/`hintfor`
  // are refused; removing either the `place_at` element or the owner element while open
  // closes the popup and reports the missing element cleanly.
  {
    const badMsg = (n) => "the membrane refused patch 0 (attr): " + n + " must name an id, then start, end or center and a gap, then top, bottom, left or right, and for a hint its delay and open, shut or dopen";
    same("split popup: create owner, marker and popup", patch([
      ["create", 3080, 0, 0, "div", ""],
      ["attr", 3080, 0, 0, "id", "spOwn"],
      ["attr", 3080, 0, 0, "tabindex", "0"],
      ["insert", 3080, 0, 0, "", ""],
      ["create", 3081, 0, 0, "span", ""],
      ["attr", 3081, 0, 0, "id", "spMark"],
      ["attr", 3081, 0, 0, "aria-hidden", "true"],
      ["insert", 3081, 3080, 0, "", ""],
      ["create", 3082, 0, 0, "div", ""],
      ["attr", 3082, 0, 0, "popover", "auto"],
      ["attr", 3082, 0, 0, "popupof", "spOwn center 4 top ^spMark"],
      ["insert", 3082, 0, 0, "", ""],
      ["showPopover", 3082, 0, 0, "", ""],
    ]), null);
    for (const v of [
      "b start 0 bottom ^",
      "b start 0 ^pin",
      "b start 0 bottom ^1pin",
      "b start 0 bottom ^pin @box",
      "b start 0 bottom ^p1 ^p2",
      "b start 0 bottom 300 ^pin",
      "b start 0 bottom @box ^pin extra",
    ]) {
      same("split popupof refused: " + v, patch([["attr", 3082, 0, 0, "popupof", v]]), badMsg("popupof"));
    }
    same("anchor refuses ^place_at", patch([["attr", 3082, 0, 0, "anchor", "b start 0 bottom ^pin"]]), badMsg("anchor"));
    same("hintfor refuses ^place_at", patch([["attr", 3082, 0, 0, "hintfor", "b start 0 bottom ^pin"]]), badMsg("hintfor"));
    const spPopEl = $mGet($mById, 3082).node;
    const spMarkEl = $mGet($mById, 3081).node;
    check("split popup: open after mount", $mGet($mById, 3082).layer.open, "not open");
    // Boundary-less `place_at` writes `data-side` after a flip, updates on re-place,
    // and removes `data-side` when `place_at` is dropped or `popupof` is cleared.
    const rootTop = root.getBoundingClientRect().top;
    spMarkEl.style.position = "fixed";
    spMarkEl.style.top = (4 - rootTop) + "px";
    spMarkEl.style.left = "100px";
    spMarkEl.style.width = "12px";
    spMarkEl.style.height = "12px";
    spPopEl.style.width = "120px";
    spPopEl.style.height = "60px";
    window.dispatchEvent(new Event("resize"));
    same("split popup without boundary flips to bottom and writes data-side", spPopEl.getAttribute("data-side"), "bottom");
    spMarkEl.style.top = (200 - rootTop) + "px";
    window.dispatchEvent(new Event("resize"));
    same("split popup without boundary moves back to top and updates data-side", spPopEl.getAttribute("data-side"), "top");
    same("split popup: dropping place_at clears data-side", patch([["attr", 3082, 0, 0, "popupof", "spOwn center 4 top"]]), null);
    same("split popup: data-side removed when place_at dropped", spPopEl.getAttribute("data-side"), null);
    same("split popup: restoring place_at writes data-side again", patch([["attr", 3082, 0, 0, "popupof", "spOwn center 4 top ^spMark"]]), null);
    same("split popup: data-side restored with place_at", spPopEl.getAttribute("data-side"), "top");
    same("split popup: clearing popupof removes data-side", patch([["clear", 3082, 0, 0, "popupof", ""]]), null);
    same("split popup: data-side removed when popupof cleared", spPopEl.getAttribute("data-side"), null);
    same("split popup: re-attach popupof with place_at", patch([["attr", 3082, 0, 0, "popupof", "spOwn center 4 top ^spMark"]]), null);
    same("split popup: data-side present after re-attach", spPopEl.getAttribute("data-side"), "top");
    same("split popup: removing place_at marker closes and reports", patch([["remove", 3081, 0, 0, "", ""]]), 'a popover\'s anchor "spMark" is not in the view, so it closed');
    check("split popup: closed after marker removal", !$mGet($mById, 3082).layer.open, "still open");
    same("split popup: re-insert marker and re-open", patch([
      ["create", 3083, 0, 0, "span", ""],
      ["attr", 3083, 0, 0, "id", "spMark"],
      ["attr", 3083, 0, 0, "aria-hidden", "true"],
      ["insert", 3083, 0, 0, "", ""],
      ["showPopover", 3082, 0, 0, "", ""],
    ]), null);
    check("split popup: open again", $mGet($mById, 3082).layer.open && spPopEl.isConnected, "not open");
    same("split popup: removing owner closes and reports", patch([["remove", 3080, 0, 0, "", ""]]), 'a popover\'s anchor "spOwn" is not in the view, so it closed');
    check("split popup: closed after owner removal", !$mGet($mById, 3082).layer.open, "still open");
    same("split popup: cleanup", patch([["remove", 3082, 0, 0, "", ""], ["remove", 3083, 0, 0, "", ""]]), null);
  }

  // Native availability states (`disabled`, `hidden`, `inert`, ancestor
  // `hidden`, ancestor `inert`, and disabled `<fieldset>` ancestor) suppress
  // click, key, copy, key-copy, and typeahead activation in the membrane even
  // for programmatic `.click()` and synthetic `keydown` dispatches.
  {
    takeAll();
    same("availability: create box, fieldset, and trigger button", patch([
      ["create", 3090, 0, 0, "div", ""],
      ["insert", 3090, 0, 0, "", ""],
      ["create", 3092, 0, 0, "fieldset", ""],
      ["insert", 3092, 3090, 0, "", ""],
      ["create", 3091, 0, 0, "button", ""],
      ["attr", 3091, 0, 0, "type", "button"],
      ["listen", 3091, 0, 0, "click", ""],
      ["listen", 3091, 0, 0, "keydown", "Enter"],
      ["listen", 3091, 0, 0, "lsc-copy", "hello"],
      ["listen", 3091, 0, 0, "lsc-keycopy", "Ctrl+c\nCode 7"],
      ["listen", 3091, 0, 0, "typeahead", ""],
      ["insert", 3091, 3092, 0, "", ""],
    ]), null);
    const btn = $mGet($mById, 3091).node;
    const allLive = "click,click,keydown,lsc-copy,lsc-copy,lsc-keycopy,typeahead";
    const fireAll = () => {
      const prevState = $domState;
      $domState = 1;
      try {
        btn.click();
        btn.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
        btn.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
        btn.dispatchEvent(new KeyboardEvent("keydown", { key: "c", ctrlKey: true, bubbles: true, cancelable: true }));
        btn.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true, cancelable: true }));
      } finally {
        $domState = prevState;
      }
      return takeAll().map((r) => r.type).sort().join(",");
    };
    // Enabled and visible: all 5 listener paths activate normally.
    same("availability: enabled button activates all paths", fireAll(), allLive);
    // `disabled` on button suppresses all paths.
    same("availability: set disabled", patch([["attr", 3091, 0, 0, "disabled", ""]]), null);
    same("availability: disabled suppresses activation", fireAll(), "");
    same("availability: clear disabled", patch([["clear", 3091, 0, 0, "disabled", ""]]), null);
    // `hidden` on button suppresses all paths.
    same("availability: set hidden", patch([["attr", 3091, 0, 0, "hidden", ""]]), null);
    same("availability: hidden suppresses activation", fireAll(), "");
    same("availability: clear hidden", patch([["clear", 3091, 0, 0, "hidden", ""]]), null);
    // `inert` on button suppresses all paths.
    same("availability: set inert on button", patch([["attr", 3091, 0, 0, "inert", ""]]), null);
    same("availability: inert suppresses activation", fireAll(), "");
    same("availability: clear inert on button", patch([["clear", 3091, 0, 0, "inert", ""]]), null);
    // Ancestor `hidden` suppresses all paths.
    same("availability: set hidden on ancestor", patch([["attr", 3090, 0, 0, "hidden", ""]]), null);
    same("availability: ancestor hidden suppresses activation", fireAll(), "");
    same("availability: clear hidden on ancestor", patch([["clear", 3090, 0, 0, "hidden", ""]]), null);
    // Ancestor `inert` suppresses all paths.
    same("availability: set inert on ancestor", patch([["attr", 3090, 0, 0, "inert", ""]]), null);
    same("availability: ancestor inert suppresses activation", fireAll(), "");
    same("availability: clear inert on ancestor", patch([["clear", 3090, 0, 0, "inert", ""]]), null);
    // Disabled `<fieldset>` ancestor suppresses all paths (`:disabled`).
    same("availability: set disabled on fieldset ancestor", patch([["attr", 3092, 0, 0, "disabled", ""]]), null);
    same("availability: disabled fieldset suppresses activation", fireAll(), "");
    same("availability: clear disabled on fieldset ancestor", patch([["clear", 3092, 0, 0, "disabled", ""]]), null);
    // Removing the availability flags restores activation on the same node.
    same("availability: restored button activates all paths again", fireAll(), allLive);
    same("availability: cleanup", patch([["remove", 3090, 0, 0, "", ""]]), null);
  }

  check("no op returns a host object", hostObjects.length === 0, hostObjects.join("; "));
  const unusedRefusals = [...REFUSALS.keys()].filter((name) => !usedRefusals.has(name));
  check("every listed refusal is checked", unusedRefusals.length === 0, "unused: " + JSON.stringify(unusedRefusals));
  return lines;
})().then(
  (lines) => {
    const all = lines.concat(lscTestTaken.map((r) => "record " + r));
    const hex = [...new TextEncoder().encode(all.join("\n"))].map((b) => b.toString(16).padStart(2, "0")).join("");
    document.getElementById("report").textContent = "lsc-out:" + hex + ":lsc-end";
  },
  (e) => {
    document.getElementById("report").textContent = "lsc-error:" + (e && e.stack ? e.stack : String(e)) + ":lsc-end";
  }
);
