
// ---------------------------------------------------------------------
// The test driver of tests/dom_membrane.rs (M6 U2). The test puts it
// into a page's module, after the generated code, which keeps the
// membrane through lsc/page's loop and a read (tests/dom_membrane.rs,
// `PAGE_SOURCE`), so it calls the membrane's
// `$domPatch` and `$domTake` as U4's `ui.render` and `ui.listen` will,
// and plays the user with DOM events. `SCENES` (lib/ui/tests/membrane's
// output) is defined just above it, and `globalThis.lscTestMode` names the
// page: "main", "fallback" (no Popover API), "badgrant", "badany" and
// "badfrom" (`*` or a link source alone), "badplace", "anyhost" (outbound
// links to any host, for a URL a link source's reply held),
// "badname", "nodrag" (a page whose code makes no `ui.Drag`, so carries
// no drag runtime), "untyped" (the user is in the server's draft and has
// typed nothing), "transit" (the root a block only while a transition runs),
// "canary", or "parts" and "partsother" (text typed into an instance's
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
    $pageTake($mHead);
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
  // Each refusal's whole text: the patch the membrane
  // refused, its op and the reason, so a list refused for another reason
  // than the case's fails. A check whose name is not listed fails too.
  const REFUSALS = new Map([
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
    ["refused: form on a div", "the membrane refused patch 0 (attr): form is not an attribute lsc/ui allows"],
    ["refused: list on a div", "the membrane refused patch 0 (attr): list is not an attribute lsc/ui allows"],
    ["refused: href javascript:alert(1)", "the membrane refused patch 0 (attr): href \"javascript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href JavaScript:alert(1)", "the membrane refused patch 0 (attr): href \"JavaScript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href  javascript:alert(1)", "the membrane refused patch 0 (attr): href \" javascript:alert(1)\" is not a declared path, an https: URL or #id"],
    ["refused: href https://evil.test/x", "the membrane refused patch 0 (attr): href \"https://evil.test/x\" names host evil.test, which the page does not declare for outbound links"],
    ["refused: href http://example.com/x", "the membrane refused patch 0 (attr): href \"http://example.com/x\" is not a declared path, an https: URL or #id"],
    ["refused: href https://example.com.evil.test/", "the membrane refused patch 0 (attr): href \"https://example.com.evil.test/\" names host example.com.evil.test, which the page does not declare for outbound links"],
    ["refused: href https://example.com\\@evil.test/", "the membrane refused patch 0 (attr): href \"https://example.com\\@evil.test/\" has no plain host name"],
    ["refused: href /undeclared", "the membrane refused patch 0 (attr): href \"/undeclared\" is not a path the page declares for links"],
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
    ["refused: name on a form", "the membrane refused patch 0 (attr): name is only for a control"],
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
    ["refused: anchor 7_q", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b middle 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b middle 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end 65\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end 65\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b  end 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b  end 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end 04\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end 04\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end 4 x\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end 4 x\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b End 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b End 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end -1\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end -1\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end 4.5\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end 4.5\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \" b end 4\"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \" b end 4\"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: anchor \"b end 4 \"", "the membrane refused patch 0 (attr): anchor must name an id, then start, end or center and a gap, and top for one above it"],
    ["refused: popupof \"b end 4 \"", "the membrane refused patch 0 (attr): popupof must name an id, then start, end or center and a gap, and top for one above it"],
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
    ["unsupported type still refused password", "the membrane refused patch 0 (attr): an input's type is text, email, search, url, tel, time, number, date, month, datetime-local, checkbox or radio"],
    ["unsupported type still refused file", "the membrane refused patch 0 (attr): an input's type is text, email, search, url, tel, time, number, date, month, datetime-local, checkbox or radio"],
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
    check("the recorder sees a violation", await until(() => recorded().includes("img-src")), recorded());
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
    same("taking a drag off is refused", patch([["unlisten", boxId, 0, 0, "lsc-drag", ""]]), "the membrane refused patch 0 (unlisten): " + missing);
    same("the membrane's hook is null", $gRun, null);
    same("and the page holds none of the drag's code", typeof $gListen + " " + typeof $gTick + " " + typeof $gOn, "undefined undefined undefined");
    same("a list after them still applies", patch([["attr", boxId, 0, 0, "title", "t"]]), null);
    return lines;
  }

  // The server's first paint, and text typed into it before mount; the
  // root keeps its display through mount, though `#app:empty` would make
  // it `display: contents` once the paint goes.
  const serverDraft = byId("draft");
  same("the server's first paint is there", serverDraft !== null && serverDraft.value, "typed before mount");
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
  check("a control's name is prefixed", root.querySelector('input[name="lsc-app-who"]') !== null);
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
  await until(() => {
    takeBroken();
    return okImg.complete && okImg.naturalWidth > 0 && broken.length > 0;
  });
  check("a declared image path loads through fetch, shown from a blob: URL", (okImg.getAttribute("src") || "").startsWith("blob:") && okImg.naturalWidth > 0, okImg.getAttribute("src"));
  check("a declared image path that redirects shows nothing", !moved.hasAttribute("src"), moved.getAttribute("src"));
  const movedId = idOf(R.mount, "alt", "moved");
  check(
    "and is a broken record, not a silent drop",
    broken.length === 1 && broken[0].id === movedId && broken[0].value.includes("/img/moved.png"),
    JSON.stringify(broken)
  );
  same("an image answer that is no image", patch([["attr", movedId, 0, 0, "src", "/img/text.png"]]), null);
  broken.length = 0;
  await until(() => {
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
  // (apart from data-lsc-posts); a mounted submit still never navigates.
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
    same("a mounted posting form's submit never navigates", lastPrevented(), "submit:true");
    same("and, with no listener, gives no record", take(), null);
    same("the posting form goes", patch([["remove", 991, 0, 0, "", ""]]), null);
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
  check("and Enter inside the composition was no binding", r !== null && r.type === "input" && r.value === "日本" && take() === null, JSON.stringify(r));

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
  same("and nothing more waits", take(), null);

  // The same, where the composition's last edit has no input event before
  // its end, as some browsers order them: the end makes that edit to the
  // held text too, and the late input event carries it.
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
  same("and its late input event carries it", r && r.value, "日本語");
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

  // A dialog's `close` waits for the next frame. Chrome runs this page
  // under a virtual time budget, whose clock stands still while a fetch is
  // pending: `pause` waits 20 ms of the real clock for the loopback
  // server's answer to `/pause`, and Chrome draws frames meanwhile.
  const pause = () => fetch("/pause").then((a) => a.text());
  const untilDrawn = async (ok) => {
    for (let i = 0; i < 100 && !ok(); i++) await pause();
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

  // A radio of the view's joins no group of the page's.
  const hostRadio = document.getElementById("host-choice");
  same("a radio named as the page's", patch([
    ["create", 961, 0, 0, "input", ""],
    ["attr", 961, 0, 0, "type", "radio"],
    ["attr", 961, 0, 0, "aria-label", "Choice"],
    ["attr", 961, 0, 0, "name", "choice"],
    ["insert", 961, 0, 0, "", ""],
    ["checked", 961, 0, 0, "", "true"],
  ]), null);
  check("is checked, and the page's stays checked", root.lastElementChild.checked && hostRadio.checked, root.lastElementChild.name);
  same("the radio goes", patch([["remove", 961, 0, 0, "", ""]]), null);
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
  for (const [name, value] of [["onclick", "alert(1)"], ["ONCLICK", "alert(1)"], ["onmouseover", "x"], ["style", "color: red"], ["srcdoc", "x"], ["data-lsc-root", "x"], ["form", "f"], ["list", "l"]]) {
    refused(name + " on a div", [["attr", boxId, 0, 0, name, value]]);
  }
  for (const href of ["javascript:alert(1)", "JavaScript:alert(1)", " javascript:alert(1)", "https://evil.test/x", "http://example.com/x", "https://example.com.evil.test/", "https://example.com\\@evil.test/", "/undeclared", "//evil.test/x", "#bad id"]) {
    refused("href " + href, [["attr", linkCId, 0, 0, "href", href]]);
  }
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
  refused("name on a form", [["attr", formId, 0, 0, "name", "x"]]);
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
  for (const v of ["b middle 4", "b end 65", "b  end 4", "b end 04", "b end", "b end 4 x", "b End 4", "b end -1", "b end 4.5", " b end 4", "b end 4 "]) {
    for (const name of ["anchor", "popupof"]) refused(name + " " + JSON.stringify(v), [["attr", idOf(R.mount, "id", "menu"), 0, 0, name, v]]);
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
  for (const tag of ["script", "iframe", "object", "embed", "base", "meta", "link", "style", "template", "picture", "source", "video", "audio", "canvas", "use", "image", "foreignObject", "animate", "set", "math"]) {
    refused("<" + tag + ">", [["create", 900, 0, 0, tag, ""]]);
  }
  refused("an event lsc/ui does not deliver", [["listen", boxId, 0, 0, "mouseover", ""]]);
  refused("a key binding that is no key", [["listen", boxId, 0, 0, "keydown", "Mod+Mod+k"]]);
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
  same("a refused list changes nothing", snapshot(), was);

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
