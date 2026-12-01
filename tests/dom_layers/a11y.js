// ---------------------------------------------------------------------
// The page's half of the accessibility check of tests/dom_layers.rs.
// It only measures: each element
// in tree order with the facts the checker needs, as one JSON line. The
// checker, lib/ui/tests/a11y, is LightScript and judges them natively,
// with the rules of axe-core's that these pages use. The test appends
// this file to the page's module before driver.js, which calls it on
// each open state, then again with the faulty elements below in the top
// modal (else in a box fixed to the window), so that each run shows the
// checker still catches each failure there.
//
// A node is { tag, parent, attrs, parts, display, visibility, opacity,
// color, background, image, shadow, font, rect, modal, hit, value,
// stack, spacing, overflow, scroll, look }:
//   parts       its children in order: a string for a text node, the
//               index of an element
//   display ... the computed `display`, `visibility`, `opacity`,
//               `color` and `background-color` as Chrome writes them;
//               `image` and `shadow`, whether it has a background image
//               or a text shadow; `font`, its size in px and weight
//   rect        its border box, [x, y, width, height] in CSS px
//   modal       whether it matches `:modal`; `hit`, for a modal, the
//               element at its centre (`elementFromPoint`), or -1
//   value       an `input`'s value
//   stack       for an element with text of its own, or an input: the
//               elements at the centre of its first line of text, top
//               first (`elementsFromPoint`); [] off screen
//   spacing     for an element with a `style` attribute: for each of
//               letter-spacing, word-spacing and line-height, [name,
//               whether the inline value is !important, the computed
//               value in px, or -1 for `normal`]
//   overflow    the computed `overflow-x` and `overflow-y`; `scroll`,
//               [scrollWidth, scrollHeight, clientWidth, clientHeight]
//   look        for a link (`a[href]` or `role="link"`) and its ancestors:
//               the computed `font-family`, `text-decoration-line`,
//               `text-decoration-style`, `font-style` and `text-decoration`;
//               `border-bottom`, `border-top` and `outline`, each as
//               [style, width in px, colour]; and whether `::before` or
//               `::after` has content
// ---------------------------------------------------------------------
// An element's look, as link-in-text-block compares a link with its
// block: see `look` above.
const lscA11yLook = (el, cs) => {
  const edge = (name) => [cs.getPropertyValue(name + "-style"), parseFloat(cs.getPropertyValue(name + "-width")) || 0, cs.getPropertyValue(name + "-color")];
  const pseudo = ["::before", "::after"].some((p) => getComputedStyle(el, p).content !== "none");
  return [
    cs.fontFamily,
    cs.textDecorationLine,
    cs.textDecorationStyle,
    cs.fontStyle,
    cs.textDecoration,
    edge("border-bottom"),
    edge("border-top"),
    edge("outline"),
    pseudo,
  ];
};

// The values lib/ui/tests/a11y/snapshot.lsc gives a field a node leaves out.
const lscA11yDefaults = {
  parts: [],
  display: "inline",
  visibility: "visible",
  opacity: 1,
  color: "rgb(0, 0, 0)",
  background: "rgba(0, 0, 0, 0)",
  image: false,
  shadow: false,
  font: [16, 400],
  modal: false,
  hit: -1,
  value: "",
  stack: [],
  spacing: [],
  overflow: ["visible", "visible"],
};

const lscA11ySnapshot = (name, want) => {
  const elements = [];
  const index = new Map();
  const walk = (el, parent) => {
    index.set(el, elements.length);
    elements.push([el, parent]);
    const at = elements.length - 1;
    for (const c of el.children) walk(c, at);
  };
  walk(document.documentElement, -1);
  const at = (el) => (index.has(el) ? index.get(el) : -1);
  const firstLine = (el) => {
    if (el.localName === "input") return el.getBoundingClientRect();
    for (const n of el.childNodes) {
      if (n.nodeType !== 3 || n.data.trim() === "") continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      const rects = range.getClientRects();
      if (rects.length > 0) return rects[0];
    }
    return null;
  };
  const px = (v) => (v === "normal" ? -1 : parseFloat(v));
  // Each link (`a[href]` or `role="link"`) and its ancestors, whose looks
  // link-in-text-block compares.
  const looked = new Set();
  for (const [el] of elements) {
    if ((el.localName === "a" && el.hasAttribute("href")) || el.getAttribute("role") === "link") {
      for (let up = el; up !== null; up = up.parentElement) looked.add(up);
    }
  }
  const nodes = elements.map(([el, parent]) => {
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    const parts = [];
    for (const n of el.childNodes) {
      if (n.nodeType === 3) parts.push(n.data);
      else if (n.nodeType === 1) parts.push(at(n));
    }
    let stack = [];
    const line = firstLine(el);
    if (line !== null) {
      const x = line.left + line.width / 2;
      const y = line.top + line.height / 2;
      if (x >= 0 && y >= 0 && x < innerWidth && y < innerHeight) {
        stack = document.elementsFromPoint(x, y).map(at).filter((i) => i >= 0);
      }
    }
    const modal = el.matches(":modal");
    let hit = -1;
    if (modal) hit = at(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    const spacing = el.hasAttribute("style")
      ? ["letter-spacing", "word-spacing", "line-height"].map((p) => [
          p,
          el.style.getPropertyPriority(p) === "important",
          px(cs.getPropertyValue(p)),
        ])
      : [];
    const node = {
      tag: el.localName,
      parent,
      attrs: [...el.attributes].map((a) => [a.name, a.value]),
      parts: el.localName === "script" || el.localName === "style" ? [] : parts,
      display: cs.display,
      visibility: cs.visibility,
      opacity: parseFloat(cs.opacity),
      color: cs.color,
      background: cs.backgroundColor,
      image: cs.backgroundImage !== "none",
      shadow: cs.textShadow !== "none",
      font: [parseFloat(cs.fontSize), parseFloat(cs.fontWeight)],
      rect: [r.x, r.y, r.width, r.height],
      modal,
      hit,
      value: el.localName === "input" ? el.value : "",
      stack,
      spacing,
      overflow: [cs.overflowX, cs.overflowY],
      scroll: [el.scrollWidth, el.scrollHeight, el.clientWidth, el.clientHeight],
      look: looked.has(el) ? lscA11yLook(el, cs) : undefined,
    };
    // Each field at the value the checker takes for a missing one is left
    // out, which keeps a snapshot a third of the size.
    for (const [k, v] of Object.entries(lscA11yDefaults)) {
      if (JSON.stringify(node[k]) === JSON.stringify(v)) delete node[k];
    }
    if (node.overflow === undefined) delete node.scroll;
    return node;
  });
  const snapshot = { name, title: document.title, view: [innerWidth, innerHeight], elements: nodes };
  if (want !== undefined) snapshot.want = want;
  return JSON.stringify(snapshot);
};

// Builds `<tag id=... attrs...>` with text and children, with no
// `innerHTML` and no `style` attribute, which Note's policy refuses: styles
// go through the CSSOM.
const lscA11yMake = (tag, attrs, style, kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  for (const [k, v] of Object.entries(style)) {
    if (Array.isArray(v)) el.style.setProperty(k, v[0], v[1]);
    else el.style.setProperty(k, v);
  }
  for (const k of kids) el.append(k);
  return el;
};

// Elements that each break one rule, as `[element, the failures the checker
// must report]`, each failure `<rule> at #<id>`, and elements that break
// none, with `[]`, so that a rule that reports too much fails too. Our own
// cases, written from the standards, not axe-core's tests. Each sits in a
// box of its own, apart from the others, so that none is another's
// neighbour; a `meta` goes in the head.
const lscA11yFaults = () => {
  const m = lscA11yMake;
  const big = { width: "40px", height: "30px" };
  const tile = { display: "inline-block", width: "40px", height: "30px" };
  const region = { overflow: "auto", width: "80px", height: "30px" };
  const long = "A region that scrolls: its text runs well past the bottom of its box.";
  const viewport = (attrs) => m("meta", { name: "viewport", ...attrs }, {}, []);
  const fail = (rule, id) => rule + " at #" + id;
  return [
    [m("button", { id: "bad-button-name" }, {}, []), [fail("button-name", "bad-button-name")]],
    [
      m("div", {}, {}, [
        m("button", { id: "bad-target-1" }, { "min-width": "0", "min-height": "0", width: "10px", height: "10px", padding: "0", border: "0", "font-size": "8px" }, ["a"]),
        m("button", { id: "bad-target-2" }, { "min-width": "0", "min-height": "0", width: "10px", height: "10px", padding: "0", border: "0", "font-size": "8px" }, ["b"]),
      ]),
      [fail("target-size", "bad-target-1"), fail("target-size", "bad-target-2")],
    ],
    [m("div", { id: "bad-attr", "aria-bogus": "true" }, {}, ["unknown attribute"]), [fail("aria-valid-attr", "bad-attr")]],
    [m("button", { id: "bad-value", "aria-pressed": "maybe" }, {}, ["v"]), [fail("aria-valid-attr-value", "bad-value")]],
    [m("button", { id: "bad-allowed", "aria-checked": "true" }, {}, ["c"]), [fail("aria-allowed-attr", "bad-allowed")]],
    [m("div", { id: "bad-role", role: "bogus" }, {}, ["unknown role"]), [fail("aria-roles", "bad-role")]],
    [m("div", { id: "bad-required-attr", role: "checkbox", tabindex: "0" }, big, ["c"]), [fail("aria-required-attr", "bad-required-attr")]],
    [m("button", { id: "bad-switch", role: "switch", "aria-label": "s" }, big, []), [fail("aria-required-attr", "bad-switch")]],
    [m("div", { id: "bad-children", role: "menu" }, {}, [m("button", {}, {}, ["x"])]), [fail("aria-required-children", "bad-children")]],
    [m("div", { id: "bad-parent", role: "option" }, {}, ["o"]), [fail("aria-required-parent", "bad-parent")]],
    [m("div", { id: "bad-command", role: "button", tabindex: "0" }, big, []), [fail("aria-command-name", "bad-command")]],
    [m("div", { id: "bad-toggle", role: "checkbox", "aria-checked": "false", tabindex: "0" }, big, []), [fail("aria-toggle-field-name", "bad-toggle")]],
    [m("span", { id: "bad-prohibited", "aria-label": "p" }, {}, []), [fail("aria-prohibited-attr", "bad-prohibited")]],
    [m("div", { id: "bad-deprecated", role: "directory" }, {}, ["d"]), [fail("aria-deprecated-role", "bad-deprecated")]],
    [m("input", { id: "bad-conditional", type: "checkbox", "aria-checked": "true", "aria-label": "c" }, big, []), [fail("aria-conditional-attr", "bad-conditional")]],
    [m("div", { id: "bad-field", role: "textbox", tabindex: "0" }, big, []), [fail("aria-input-field-name", "bad-field")]],
    [m("div", { id: "bad-tooltip", role: "tooltip" }, big, []), [fail("aria-tooltip-name", "bad-tooltip")]],
    [m("p", { id: "bad-spacing" }, { "letter-spacing": ["0.05em", "important"] }, ["tight"]), [fail("avoid-inline-spacing", "bad-spacing")]],
    [
      m("div", { id: "bad-dup-ref", role: "group", "aria-labelledby": "bad-dup" }, {}, [
        m("span", { id: "bad-dup" }, {}, ["one"]),
        m("span", { id: "bad-dup" }, {}, ["two"]),
      ]),
      [fail("duplicate-id-aria", "bad-dup")],
    ],
    // The text fields are tall enough to be no small targets, wherever the
    // box puts them.
    [m("input", { id: "bad-label", type: "text" }, { width: "100px", height: "28px" }, []), [fail("label", "bad-label")]],
    [
      m("div", {}, {}, [
        m("label", { for: "bad-labels" }, {}, ["one"]),
        m("input", { id: "bad-labels", type: "text" }, { width: "100px", height: "28px" }, []),
        m("label", { for: "bad-labels" }, {}, ["two"]),
      ]),
      [fail("form-field-multiple-labels", "bad-labels")],
    ],
    [m("ul", { id: "bad-list" }, {}, [m("div", {}, {}, ["not an item"])]), [fail("list", "bad-list")]],
    [m("div", {}, {}, [m("li", { id: "bad-listitem" }, {}, ["orphan"])]), [fail("listitem", "bad-listitem")]],
    [m("button", { id: "bad-nested" }, {}, ["n", m("span", { role: "button", tabindex: "0" }, {}, ["m"])]), [fail("nested-interactive", "bad-nested"), fail("target-size", "bad-nested"), fail("target-size", "bad-nested > span[1]")]],
    [m("button", { id: "bad-nested-quiet" }, big, ["q", m("span", { role: "button", tabindex: "-1" }, {}, ["r"])]), [fail("nested-interactive", "bad-nested-quiet")]],
    [m("div", { role: "menu", "aria-label": "m" }, {}, [m("button", { id: "bad-button-role", role: "menuitem" }, {}, [])]), [fail("button-name", "bad-button-role")]],
    [m("div", { id: "bad-hidden-focus", "aria-hidden": "true" }, {}, [m("button", {}, {}, ["h"])]), [fail("aria-hidden-focus", "bad-hidden-focus")]],
    // link-name: a link whose name is empty, and one whose text names it
    // under no role that takes its name from its content.
    [m("a", { id: "bad-link", href: "#bad" }, big, []), [fail("link-name", "bad-link")]],
    [m("a", { id: "bad-link-hidden", href: "#bad" }, tile, [m("span", { "aria-hidden": "true" }, {}, ["x"])]), [fail("link-name", "bad-link-hidden")]],
    [m("a", { id: "bad-link-role", href: "#bad", role: "button" }, tile, []), [fail("link-name", "bad-link-role")]],
    [m("a", { id: "bad-link-group", href: "#bad", role: "group" }, {}, ["read more"]), [fail("link-name", "bad-link-group")]],
    // A link's name from its text, aria-label, aria-labelledby, title or a
    // child's title. Links in a line of text are no targets of their own,
    // but two small links with no text around them are.
    [
      m("p", {}, {}, [
        "Links in a line of text: ",
        m("a", { href: "#one" }, {}, ["one"]),
        ", ",
        m("a", { href: "#two", "aria-label": "the second" }, {}, ["2"]),
        ", ",
        m("a", { href: "#three", title: "the third" }, {}, []),
        " and ",
        m("a", { href: "#four" }, {}, [m("span", { title: "the fourth" }, {}, [])]),
        ".",
      ]),
      [],
    ],
    [m("div", {}, {}, [m("span", { id: "ok-link-name" }, {}, ["five"]), m("a", { href: "#five", "aria-labelledby": "ok-link-name" }, tile, [])]), []],
    [
      m("div", {}, {}, [m("a", { id: "bad-inline-1", href: "#one" }, {}, ["1"]), m("a", { id: "bad-inline-2", href: "#two" }, {}, ["2"])]),
      [fail("target-size", "bad-inline-1"), fail("target-size", "bad-inline-2")],
    ],
    // meta-viewport: zoom to 200% stopped by user-scalable=no or a number
    // under 1, or a maximum-scale under 2, where the last of a key wins.
    [viewport({ id: "bad-viewport-no", content: "width=device-width, user-scalable=no" }), [fail("meta-viewport", "bad-viewport-no")]],
    [viewport({ id: "bad-viewport-half", content: "user-scalable=0.5" }), [fail("meta-viewport", "bad-viewport-half")]],
    [viewport({ id: "bad-viewport-max", content: "initial-scale=1; maximum-scale=1.5" }), [fail("meta-viewport", "bad-viewport-max")]],
    [viewport({ id: "bad-viewport-yes", content: "maximum-scale=yes" }), [fail("meta-viewport", "bad-viewport-yes")]],
    [viewport({ id: "bad-viewport-last", content: "maximum-scale=3, MAXIMUM-SCALE=1" }), [fail("meta-viewport", "bad-viewport-last")]],
    [m("meta", { id: "bad-viewport-case", name: "Viewport", content: "user-scalable=no" }, {}, []), [fail("meta-viewport", "bad-viewport-case")]],
    [viewport({ content: "width=device-width, initial-scale=1" }), []],
    [viewport({ content: "user-scalable=yes; maximum-scale=2" }), []],
    [viewport({ content: "user-scalable=1, maximum-scale=-1" }), []],
    [viewport({ content: "maximum-scale=1, maximum-scale=5" }), []],
    [viewport({ content: "maximum-scale=device-width" }), []],
    [viewport({ content: "" }), []],
    // scrollable-region-focusable: what scrolls and holds content takes
    // focus or holds what does; a region that does not scroll, holds no
    // content or is a combobox's popup is left out.
    [m("div", { id: "bad-scroll" }, region, [long]), [fail("scrollable-region-focusable", "bad-scroll")]],
    [m("div", { id: "bad-scroll-nested" }, region, [m("p", {}, {}, [long])]), [fail("scrollable-region-focusable", "bad-scroll-nested")]],
    // An invalid contenteditable is no editing host, so takes no focus.
    [m("div", { id: "bad-scroll-editable", contenteditable: "bogus" }, region, [long]), [fail("scrollable-region-focusable", "bad-scroll-editable")]],
    [m("div", { tabindex: "0" }, region, [long]), []],
    [m("div", {}, region, ["Some text, ", m("button", {}, {}, ["more"]), " and the rest of it past the box."]), []],
    [m("div", {}, { ...region, overflow: "hidden" }, [long]), []],
    [m("div", {}, region, [m("div", {}, { height: "100px" }, [])]), []],
    [
      m("div", {}, {}, [
        m("input", { type: "text", role: "combobox", "aria-label": "pick", "aria-expanded": "true", "aria-controls": "ok-popup" }, { width: "60px", height: "30px" }, []),
        m(
          "div",
          { id: "ok-popup", role: "listbox", "aria-label": "choices" },
          region,
          ["one", "two", "three", "four", "five", "six"].map((t) => m("div", { role: "option", "aria-selected": "false" }, {}, [t])),
        ),
      ]),
      [],
    ],
    // What no ported rule checks yet: the checker refuses each, naming the
    // axe-core rule to port.
    [m("img", { id: "bad-img", src: "data:image/gif;base64,R0lGODlhAQABAAAAACw=" }, big, []), [fail("image-alt", "bad-img")]],
    [m("select", { id: "bad-select" }, big, [m("option", {}, {}, ["s"])]), [fail("select-name", "bad-select")]],
    [m("div", { id: "bad-img-role", role: "img" }, big, []), [fail("role-img-alt", "bad-img-role")]],
    [m("div", { id: "bad-progress", role: "progressbar" }, big, []), [fail("aria-progressbar-name", "bad-progress")]],
    [m("div", { id: "bad-tooltip", role: "tooltip" }, big, []), [fail("aria-tooltip-name", "bad-tooltip")]],
    // Last, so that in the box along the bottom of the window it sits on
    // the bottom row, where an open popover above does not cover it (text
    // under another element is for review, and no failure).
    [m("p", { id: "bad-contrast" }, { color: "#aaaaaa" }, ["faint text"]), [fail("color-contrast", "bad-contrast")]],
  ];
};

// The links in text that link-in-text-block judges, as `[element, the
// failures]`, in a box of their own in the snapshot with a bad `lang`.
const lscA11yLineFaults = () => {
  const m = lscA11yMake;
  const fail = (rule, id) => rule + " at #" + id;
  const close = { "text-decoration": "none", color: "#333333" };
  // A line of text and, from outside its block, an empty white cover
  // placed by `place`.
  const covered = (text, link, place) => {
    const cover = m("span", {}, { position: "absolute", top: "0", height: "100%", background: "#ffffff", ...place }, []);
    return m("div", {}, { position: "relative" }, [m("div", {}, {}, [text, link, "."]), cover]);
  };
  return [
    // link-in-text-block: a link in a line of text, each line its own (a
    // `br` ends it), that only a colour too close to the text's sets
    // apart, or only its background. One set apart by its weight, a
    // border or a colour with a contrast of 3 with the text's passes, and
    // so does one in the text's own colours, as axe-core has it. A line's
    // text is counted in UTF-16 units, as axe-core counts it: "Switch to
    // " and "." are 11 around the link's 7 (14 bytes).
    [
      m("div", {}, {}, [
        "By a colour too close: ",
        m("a", { id: "bad-text-link", href: "#a" }, { "text-decoration": "none", color: "#333333" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "By its background alone: ",
        m("a", { id: "bad-text-link-bg", href: "#b" }, { "text-decoration": "none", color: "#000000", "background-color": "#eeeeee" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "By its weight: ",
        m("a", { href: "#c" }, { "text-decoration": "none", color: "#333333", "font-weight": "700" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "By a border: ",
        m("a", { href: "#d" }, { "text-decoration": "none", color: "#333333", "border-bottom": "1px solid #333333" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "By a grey with a contrast of 4.6: ",
        m("a", { href: "#e" }, { "text-decoration": "none", color: "#767676" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "In the text's own colours: ",
        m("a", { href: "#f" }, { "text-decoration": "none", color: "#000000" }, ["a link"]),
        ".",
        m("br", {}, {}, []),
        "Switch to ",
        m("a", { id: "bad-text-link-ru", href: "#ru" }, { "text-decoration": "none", color: "#333333" }, ["Русский"]),
        ".",
      ]),
      [fail("link-in-text-block", "bad-text-link"), fail("link-in-text-block", "bad-text-link-bg"), fail("link-in-text-block", "bad-text-link-ru")],
    ],
    // The same colour too close, where the link's text is all in a `span`
    // and where its block has no text of its own (each measured from the
    // text inside); on a link hidden with `aria-hidden`, which axe-core
    // judges too; and on a link that hit testing skips, whose colours go
    // unmeasured, which fails as such.
    [
      m("div", {}, {}, ["In a span: ", m("a", { id: "bad-text-link-span", href: "#g" }, close, [m("span", {}, {}, ["a link"])]), "."]),
      [fail("link-in-text-block", "bad-text-link-span")],
    ],
    [m("span", {}, {}, ["A bare block: ", m("a", { id: "bad-text-link-deep", href: "#h" }, close, ["a link"]), "."]), [fail("link-in-text-block", "bad-text-link-deep")]],
    [
      m("div", {}, {}, ["Hidden: ", m("a", { id: "bad-text-link-hidden", href: "#i", "aria-hidden": "true", tabindex: "-1" }, close, ["a link"]), "."]),
      [fail("link-in-text-block", "bad-text-link-hidden")],
    ],
    [
      m("div", {}, {}, ["Not hit: ", m("a", { id: "bad-text-link-unhit", href: "#j" }, { ...close, "pointer-events": "none" }, ["a link"]), "."]),
      [fail("link-in-text-block", "bad-text-link-unhit")],
    ],
    // The block's own text under a cover from outside it: measured from
    // the link's text, which is clear. Under a cover over the whole line,
    // link too, it fails as not judged.
    [
      covered("Under a cover: ", m("a", { id: "bad-text-link-overlay", href: "#k" }, close, ["a link"]), { left: "0", width: "60px" }),
      [fail("link-in-text-block", "bad-text-link-overlay")],
    ],
    [covered("All covered: ", m("a", { id: "bad-text-link-covered", href: "#l" }, close, ["a link"]), { left: "0", width: "100%" }), [fail("link-in-text-block", "bad-text-link-covered")]],
    // A cover on the link alone, the text around it clear: it fails as not
    // judged. A transparent border in a colour the checker cannot read
    // does not set a link apart.
    [
      covered("A cover on the link, none on its line: ", m("a", { id: "bad-text-link-hid", href: "#n" }, close, ["a link"]), { right: "0", width: "40px" }),
      [fail("link-in-text-block", "bad-text-link-hid")],
    ],
    [
      m("div", {}, {}, ["Clear border: ", m("a", { id: "bad-text-link-oklch", href: "#o" }, { ...close, "border-bottom": "1px solid oklch(0 0 0 / 0)" }, ["a link"]), "."]),
      [fail("link-in-text-block", "bad-text-link-oklch")],
    ],
    // In a translucent block with a background, whose colours the checker
    // does not blend as the browser does: it fails as not judged.
    [
      m("div", {}, { opacity: "0.9", background: "#ffffff" }, ["Translucent: ", m("a", { id: "bad-text-link-faded", href: "#m" }, close, ["a link"]), "."]),
      [fail("link-in-text-block", "bad-text-link-faded")],
    ],
  ];
};

// The faults' box: in a modal, above its content, so that a popover
// anchored there stays clear of it; with none open, along the bottom of
// the page's window, or its top where the page sets `lscA11yBoxTop` (the
// toast scene, whose toast sits in the top layer at the window's foot and
// would cover the box's last row).
const lscA11yBoxStyle = (host) => {
  const style = { display: "flex", "flex-wrap": "wrap", "align-items": "center", gap: "14px", padding: "4px", background: "#fff", "font-size": "12px" };
  if (host !== null) return { ...style, width: "600px" };
  const edge = globalThis.lscA11yBoxTop === true ? { top: "0" } : { bottom: "0" };
  return { ...style, position: "fixed", left: "0", right: "0", ...edge, "z-index": "10" };
};

// Puts `faults` in a box in `host` (the top modal), or in a box fixed
// along the bottom of the window when no modal is open, and each `meta`
// in the head. Gives the failures they must give, and a function that
// takes them out again.
const lscA11yPut = (faults, host) => {
  const box = lscA11yMake("div", { id: "bad" }, lscA11yBoxStyle(host), []);
  const want = [];
  const metas = [];
  for (const [el, fails] of faults) {
    if (el.localName === "meta") metas.push(el);
    else box.append(lscA11yMake("div", {}, {}, [el]));
    want.push(...fails);
  }
  document.head.append(...metas);
  if (host === null) document.body.append(box);
  else host.prepend(box);
  const remove = () => {
    box.remove();
    for (const meta of metas) meta.remove();
  };
  return [want, remove];
};

// The state with `lscA11yFaults`: their snapshot, then they are taken out
// again.
const lscA11yWithFaults = (name, host) => {
  const [want, remove] = lscA11yPut(lscA11yFaults(), host);
  const snapshot = lscA11ySnapshot(name + ", with faults", want);
  remove();
  return snapshot;
};

// The page-wide faults: no title, no `lang`, and an `aria-hidden` body;
// then a `lang` that names no language, with `lscA11yLineFaults` in a box
// of their own, which keeps the first box small enough to stay clear of
// each state's own controls. Each is put back after.
const lscA11yWithPageFaults = (name, host) => {
  const html = document.documentElement;
  const title = document.title;
  const lang = html.getAttribute("lang");
  document.title = "";
  html.removeAttribute("lang");
  document.body.setAttribute("aria-hidden", "true");
  const first = lscA11ySnapshot(name + ", with page faults", [
    "document-title at html",
    "html-has-lang at html",
    "aria-hidden-body at body",
    "aria-hidden-focus at body",
  ]);
  document.title = title;
  document.body.removeAttribute("aria-hidden");
  html.setAttribute("lang", "english");
  const [want, remove] = lscA11yPut(lscA11yLineFaults(), host);
  const second = lscA11ySnapshot(name + ", with a bad lang and links in text", ["html-lang-valid at html", ...want]);
  remove();
  html.setAttribute("lang", lang);
  return [first, second];
};
