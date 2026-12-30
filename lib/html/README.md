# lsc/html

The HTML parser of the WHATWG HTML Living Standard (§13.2), in
LightScript, with no capability: the tokenizer (§13.2.5,
"Tokenization"), the tree builder (§13.2.6, "Tree construction") and the
fragment parsing algorithm (§13.4), building an arena DOM; the
serializer of §13.3; read-only queries over that DOM: text content,
attributes, element lookups, a subset of Selectors Level 4, and typed
extraction of the title, links, headings, `meta` elements and forms; URL
resolution against the document's base URL; a static page reader that
turns a page into readable text with its links, or says that only
script would fill it in; and a static accessibility tree (HTML-AAM
roles, accname names, states and a text rendering).

```lsc-fragment
import lsc/html

fn main[log]():
  doc = html.parse("<!DOCTYPE html><p class=a>Hi <b>there</p>")
  for id in doc.children(doc.root):
    log(doc.at(id).name)
  log(doc.issues.length())
  frag = html.parseFragment("<td>x", html.Context(name: "tr"))
  log(frag.children(frag.root).length())
```

## Tree API

- `parse(input, scripting = false)` → `Document`: a whole document. With
  `scripting` (the parser's scripting flag) on, `<noscript>` holds raw
  text, as in a browser that runs script; off, its contents are parsed as
  markup. No script ever runs.
- `parseFragment(input, context, scripting = false)` → `Document`: the
  HTML fragment parsing algorithm (§13.4) for a `Context(name, namespace
  = .html, attributes = [], mode = .no_quirks, in_form = false)` element:
  `mode` is the quirks mode of the context element's document, which the
  result's `mode` takes, and `in_form` says a `form` element is among the
  context element's ancestors. The tokenizer state, insertion mode,
  template mode and form element pointer follow from these. The result's
  `root` is a `.document_fragment` holding the parsed nodes.
- `Document`: an arena of `Node`s named by id. `root` is the node whose
  children are the result (the `.document` node, id 0, for `parse`);
  `at(id)`, `parent`, `firstChild`, `lastChild`, `previousSibling`,
  `nextSibling` (-1 for none) and `children(id)` walk it; `attribute(id,
  name)` reads an attribute; `mode` is the `QuirksMode` (`.no_quirks`,
  `.quirks`, `.limited_quirks`) the DOCTYPE set (for `parseFragment`, the
  context's `mode`); `issues` are the parse
  errors, the tokenizer's and the tree builder's, in input order.
- `Node(kind, name, namespace, attributes, data, public_id, system_id,
  template_content)`. `kind` is `.document`, `.document_fragment`,
  `.doctype` (`name`, `public_id`, `system_id`), `.element` (`name`, the
  local name, `namespace` `.html`, `.svg` or `.mathml`, and `attributes`),
  `.text` and `.comment` (`data`) or `.processing_instruction` (`name`,
  the target, and `data`). An HTML `template`'s `template_content` is the
  id of its contents `.document_fragment`; -1 otherwise.
- `Attr(name, value, namespace, prefix)`: `namespace` is `.none`,
  `.xlink`, `.xml` or `.xmlns` after §13.2.6.1's "adjust foreign
  attributes"; SVG and MathML names are adjusted as that section says.

The whole of §13.2.6 is here: every insertion mode, the stack of open
elements and its scopes, the list of active formatting elements with the
Noah's Ark clause, the adoption agency algorithm, foster parenting,
template contents and the stack of template insertion modes, foreign
content with its integration points, quirks mode from the DOCTYPE,
`<frameset>`, the form element pointer, the scripting flag, the
tokenizer state switches (RCDATA, RAWTEXT, script data, PLAINTEXT, CDATA
in foreign content), processing instructions, the relaxed `<select>`
rules, and `select`'s children parsed steps, which copy the selected
`option` into each `selectedcontent` (§4.10.17).

## Tokenizer API

- `tokenize(input, options)` → `Tokens`: `tokens`, every token through
  `.end_of_file`, and `issues`, the parse errors in the order found.
- `tokenizer(input, options)` → `Tokenizer`, the same machine one token
  at a time: `now t.next()` gives the next `Token` (`.end_of_file` at the
  end and after). `next` returns right after each start tag, before the
  tag's contents are read, so a tree builder can call `setState`,
  `setLastStartTag` and `setCdataAllowed` as §13.2.6 says. `t.issues`
  holds the parse errors so far.
- `Options(state:, last_start_tag:, cdata_allowed:)`: the initial `State`
  (`.data`, `.rcdata`, `.rawtext`, `.script_data`, `.plaintext` or
  `.cdata_section`; `.data` by default), the last start tag's name, which
  decides an "appropriate end tag" in RCDATA, RAWTEXT and script data, and
  whether `<![CDATA[` opens a CDATA section (the adjusted current node is
  foreign) rather than a bogus comment (the default).
- `Token` is `Doctype(name, public_id, system_id, force_quirks)`,
  `StartTag(name, attributes, self_closing)`, `EndTag(name)`,
  `Comment(data)`, `ProcessingInstruction(target, data)`,
  `Character(data)` or `.end_of_file`. A missing DOCTYPE name or
  identifier is `null`. Adjacent characters come as one `Character`.
  Attributes keep the first of each name in source order; a later one is
  dropped with a `duplicate-attribute` error.
- `ParseIssue(code, line, column)`: the error's code as §13.2.2 names it.

Input is preprocessed as §13.2.3.5 says: each CR LF and each lone CR
becomes LF. The whole Living Standard's tokenizer is here: every state of
§13.2.5, the complete named character reference table (2231 names,
entities.lsc), numeric references with the C1 table, RCDATA, RAWTEXT,
script data with all of its escape states, PLAINTEXT, CDATA sections and
processing instructions (§13.2.5.72 to 76).

## Serializer

```lsc-fragment
import lsc/html

fn main[log]():
  doc = html.parse("<p class=a>1 &lt; 2<br>")
  log(html.serialize(doc, doc.root))
  p = html.querySelector(doc, doc.root, "p") catch -1
  if p >= 0: log(html.outerHtml(doc, p))
```

- `serialize(doc, id, scripting = false)` → `str`: the HTML fragment
  serialization algorithm of §13.3 for node `id`, the markup of its
  children as `innerHTML` gives it. Serialize `doc.root` for a whole
  document or fragment. A `template` element gives its template contents;
  an element that serializes as void gives "". `scripting` says whether
  scripting is enabled for the node, which decides whether a `noscript`
  element's text is written literally or escaped.
- `outerHtml(doc, id, scripting = false)` → `str`: the markup of node `id`
  itself: an element's start tag, children and end tag; a Text, Comment,
  processing instruction or DOCTYPE node as `serialize` writes it as a
  child of its parent; a Document or DocumentFragment, which has no markup
  of its own, its children's. An id outside the Document gives "".

Elements are written by their local name, attributes in their order,
each value double-quoted, with `xml:`, `xmlns` and `xlink:` names as
§13.3 says. Text, and attribute values, escape `&`, U+00A0, `<` and `>`
(and `"` in attribute values), as the standard's "escaping a string" now
does in both modes; text inside an HTML `style`, `script`, `xmp`,
`iframe`, `noembed`, `noframes` or `plaintext` element, or a `noscript`
element with scripting on, is written as it is. The void elements of
§13.1.2, and `basefont`, `bgsound`, `frame`, `keygen` and `param`, get no
end tag. A DOCTYPE is written `<!DOCTYPE name>` and a processing
instruction `<?target data?>`. This DOM has no shadow roots or custom
element registries, so §13.3's steps for those never apply. Nodes are
written from an explicit stack, so a deep tree needs no deep call stack.

## Queries

Read-only lookups over a `Document`, by node id, in tree order; -1 means
none. A walk from a node covers its descendants alone and doesn't enter a
`template` element's contents (a DocumentFragment of their own, as in the
DOM): start one at the element's `template_content` for those.

- `descendants(doc, id)`, `elements(doc, id)` (descendant elements) and
  `childElements(doc, id)` → `List<int>`.
- `textContent(doc, id)` → `str`: the DOM's `textContent`: every Text
  descendant's data, in tree order, for an element or fragment; the data of
  a Text, Comment or processing instruction; "" for a Document or DOCTYPE
  (where the DOM gives null). `childText(doc, id)` joins `id`'s Text
  children alone. `collapseWhitespace(s)` is Infra's "strip and collapse
  ASCII whitespace". `htmlAwareText(doc, id, include_alt)` is §4.10.10's
  "get HTML-aware text content": the Text descendants' data without what
  is inside an HTML or SVG `script` or an `img`, an `img`'s `alt` in its
  place when `include_alt`, whitespace stripped and collapsed.
- `getAttribute(doc, id, name)` → `str | null` and `hasAttribute`: the
  first attribute whose qualified name (`xlink:href` for a namespaced one)
  is `name`, lowered to ASCII lower case first on an HTML element.
- `getElementById(doc, element_id)` → `int`, over the whole result;
  `getElementsByTagName(doc, id, name)` (`"*"` for all) and
  `getElementsByClassName(doc, id, names)` (every class in `names`; ASCII
  case-insensitive in a quirks-mode document) → `List<int>`.

## Selectors

`parseSelector(text)` → `Selector | SelectorError` parses a selector list
once; a `Selector`'s `test(doc, id)`, `all(doc, root)` and
`first(doc, root)` match it. `querySelectorAll(doc, root, selectors)` →
`List<int> | SelectorError`, `querySelector` → `int | SelectorError` (-1
for none), `matches(doc, id, selectors)` → `bool | SelectorError` and
`closest(doc, id, selectors)` → `int | SelectorError` are the DOM's
methods of those names. As in the DOM, `querySelectorAll` returns
descendants of `root` alone, but a combinator may look above it: `div p`
matches a `p` under `root` whose `div` ancestor is above `root`.

The subset of Selectors Level 4 supported:

- type selectors and `*`; `#id`; `.class`; attribute selectors `[a]`,
  `[a=v]`, `[a~=v]`, `[a|=v]`, `[a^=v]`, `[a$=v]` and `[a*=v]`, the value
  an identifier or a quoted string, with an `i` or `s` flag;
- the combinators ` ` (descendant), `>`, `+` and `~`, and selector lists
  (`,`);
- `:first-child`, `:last-child`, `:only-child`, `:first-of-type`,
  `:last-of-type`, `:only-of-type`, `:nth-child(An+B)`,
  `:nth-last-child()`, `:nth-of-type()` and `:nth-last-of-type()` (with
  `odd` and `even`; A and B within ±10⁹);
- `:not()`, `:is()` and `:where()` over selector lists, nested at most 32
  deep; `:root`, `:empty` (as browsers match it: whitespace-only text
  counts, so `<p> </p>` is not empty, though Selectors 4 says it is),
  `:scope` (the scoping root when it is an
  element; otherwise, with a Document as root or no scoping root as in
  `Selector.test`, the same as `:root`, which matches nothing in a
  fragment, whose top elements have no Document parent), `:any-link` and `:link` (an HTML
  `a` or `area` with an `href`: nothing is visited here);
- CSS escapes in names and strings.

Type selectors and attribute names match HTML elements ASCII
case-insensitively and other elements exactly. Attribute values compare
case-sensitively, except, on HTML elements without an `s` flag, those of
the attributes §4.16.2 lists as case-insensitive (`type`, `lang`, `rel`
and so on). In a quirks-mode document, `#id` and `.class` compare ASCII
case-insensitively.

Anything else is a `SelectorError(message, offset)`, the offset counted in
code points from 0, never a selector that silently matches nothing:
pseudo-elements (`::before`), namespace prefixes (`svg|a`, `[*|href]`),
any other pseudo-class (`:hover`, `:has()`, `:lang()`, ...), `:nth-child(An+B
of S)`, and malformed selectors. `:is()` and `:where()` take a strict
list here, not Selectors 4's forgiving one: an error inside them is an
error.

## Extraction

Typed records in tree order, over the whole result:

- `title(doc)` → `str`: `document.title`: the first HTML `title`
  element's child text, or, for an SVG `svg` document element, its first
  SVG `title` child's child text, with its whitespace stripped and
  collapsed; "" for none. For a fragment, its first element stands for
  the document element.
- `links(doc, document_url = "")` → `List<Link(node, href, text, rel,
  title, url)>`: each HTML `a` or `area` with an `href`, as
  `document.links` lists them; `href` as written, `text` the `a`'s
  `htmlAwareText` with alt text (so an image link reads as its image's
  `alt`, and script text is left out) or the `area`'s `alt`. Given
  `document_url`, the URL the document came from, `url` is `href`
  resolved against the document's base URL (below); "" without it, or
  for an `href` that doesn't resolve.
- `headings(doc)` → `List<Heading(node, level, text)>`: each `h1` to `h6`,
  `level` 1 to 6, `text` its `htmlAwareText` with alt text.
- `metas(doc)` → `List<Meta(node, name, property, content, http_equiv,
  charset)>`, "" for each missing attribute.
- `forms(doc, document_url = "")` → `List<Form(node, action, method,
  fields, action_url)>`: `action` as written; given `document_url`,
  `action_url` is where the form submits (§4.10.21.3): `action` resolved
  against the document's base URL, or `document_url` itself for an empty
  or missing `action` ("" without `document_url`, or for an action that
  doesn't resolve); `method` `get`, `post` or `dialog` (`get` for a missing or
  unknown one), and `fields`, its `input`, `select`, `textarea` and
  `button` controls as `Field(node, tag, name, type, value, checked,
  disabled, options)`. `type` is an `input`'s type keyword (`text` for a
  missing or unknown one), a `button`'s (`submit` by default),
  `select-one` or `select-multiple`, or `textarea`; `value` is the value
  the markup gives (`on` for a checkbox or radio button without one; a
  `textarea`'s text; a `select`'s first selected option's value);
  `options` are a `select`'s `Choice(node, value, text, selected)`s
  (`text` the option's `htmlAwareText` without alt text, as §4.10.10's
  `text` gives it; `value` its `value` attribute, else that text), its
  §4.10.7 list of options (the `option` descendants, not inside a nested
  `select`, `hr`, `option`, `datalist`, `selectedcontent` or nested
  `optgroup`), selected as their `selected` attributes and the
  selectedness setting algorithm say: without `multiple`, only the last
  selected one, or with none and a display size of 1, the first option
  neither it nor its `optgroup` disables. The display size is the `size`
  attribute by the rules for parsing non-negative integers (`+2` is 2,
  and `0` is 0, so a `size=0` select selects nothing by default; §4.10.7
  makes no exception for 0), else 4 with `multiple` and 1 without. The
  parser's `selectedcontent` step uses the same list of options, display
  size and choice, so the two always agree. A control belongs to the form
  its `form` attribute names by id (when the first element with that id
  is a `form`), or else to its nearest `form` ancestor; the
  parser's form element pointer, which can tie a control in misnested
  markup to a form that is not its ancestor, is not kept in the
  `Document`, so such a control goes with its ancestor form, if any.

## URLs

URLs resolve with `lsc/url`, the WHATWG URL Standard's parser.

- `resolveUrl(reference, base_url)` → `str | null`: the URL `reference`
  names with `base_url` as its base, as a browser resolves a link
  (`"../b?x"` against `"https://h/a/c"` is `"https://h/b?x"`; a whole URL
  ignores the base), after the URL parser's own stripping (ASCII tabs
  and newlines anywhere, C0 controls and spaces at either end). `null`
  when it names none: a relative reference with no usable base, or a
  reference that is not a valid URL.
- `documentBaseUrl(doc, document_url)` → `str`: the document's base URL
  (§2.4.1): the frozen base URL (§4.2.3) of the first HTML `base`
  element with an `href`, that `href` resolved against `document_url`;
  `document_url` when there is none, or when it doesn't resolve or names
  a `data:` or `javascript:` URL.

## Page reader

```lsc-fragment
import lsc/html

fn main[log]():
  page = html.readPage("<title>Hi</title><p>See <a href=/x>this</a>.", "https://example.test/a")
  log(page.title)
  if page.needs_script: log("needs script: " + page.reason) else: log(page.text)
```

`readPage(input, base_url)` parses a whole page with the scripting flag
on, as a browser that runs script would (so a `noscript` element holds
only its raw text), and reads it with `readDocument(doc, base_url)`, which
takes a `Document` already parsed. `base_url` is the URL the page came
from; with "" a relative link resolves only against an absolute `base`
element's URL and is otherwise left as written. Both give a `PageRead(title,
text, needs_script, reason)`. Nothing is fetched and no script runs.

`title` is `title(doc)` with all whitespace, the no-break space included,
collapsed to single spaces. It comes back in every case.

**Static or app shell.** Before any text is rendered, one walk of the
whole document measures its visible text (the bytes of its Text nodes
outside the elements the text leaves out, below, whitespace not
counted) and finds its scripts that run (a `script` with no `type`, a
JavaScript MIME type or `module`, §4.12.1.1; a data block such as
`application/json` or `application/ld+json` is not one), `noscript`
elements, mount points (an HTML element whose `id` is `root`, `app`,
`__next`, `__nuxt`, `___gatsby` or `svelte`, an `app-root` element, or
one with an `ng-app`, `data-ng-app` or `data-reactroot` attribute; empty
when it holds under 64 bytes of visible text, such as a "Loading..."
placeholder, and no content element: an `h1` to `h6`, `p`, `main`,
`article`, `form` or a link with an `href`, which a server-rendered page
would have), content elements outside mount points, and refresh pragmas
(`<meta http-equiv=refresh>` whose content names a non-empty URL after
its delay, read as §4.2.5.3's shared declarative refresh steps read it:
the delay must start with a digit or `.` and be followed by `;`, `,` or
whitespace, so `0 url=/x` redirects while `; url=/x` and
`soon; url=/x` do nothing; the URL is bare or after `url=`, and quoted
or not; a delay alone reloads the page itself and is not counted). A page needs script only on
positive evidence that it is a shell, never for being short: a short
page with a script is still a page. Missing a shell costs the caller
near-empty text, which it can see and act on; calling a real page a
shell drops its text, so every rule leans toward static. The page needs
script, with `text` "" and the first `reason` that holds, when:

| `reason` | When |
|---|---|
| `empty-mount` | a script runs, a mount point is empty, no content element is outside the mount points, and the page has under 200 bytes of visible text, under 80 of them outside its empty mount points |
| `javascript-warning` | a script runs, the page has under 80 bytes of visible text, and that text or a `noscript` element's text (in `head`, or not inside another element the text leaves out) asks for JavaScript (read as whole words, in any case, punctuation aside, it says one of "enable javascript", "javascript enabled", "javascript is disabled", "javascript is not enabled", "javascript is turned off", "javascript is off", "javascript is required", "javascript must be enabled", "requires javascript", "require javascript", "need javascript", "needs javascript", "turn on javascript", "allow javascript", "support javascript", "without javascript", "enable js", "js enabled", "js is disabled" or "without js"; naming JavaScript alone is not asking for it, and "enable js" is not in "enable json") |
| `script-redirect` | the page has under 80 bytes of visible text and an inline script that runs sets `location` (`location.href=`, `location=`, `location.replace(` or `location.assign(`, whitespace aside, where `location` is a whole name, not `geolocation`, and `=` is not `==`) |
| `meta-refresh` | the page has under 80 bytes of visible text and a refresh pragma to a URL |
| `script-only` | a script runs and the page has no visible text and no links at all |

Otherwise `needs_script` is false and `reason` "": a page with analytics
or helper scripts beside its own text, however short ("Hi" and a script
is static), a server-rendered app whose mount point holds the page, an
empty widget mount beside an article, a short note or a heading and a
paragraph, a server-rendered "404" page in its mount point, a page that
names JavaScript without asking for it, and a `noscript` that asks for
JavaScript beside more than a shell's text (for comments or a map) all
stay static.
These rules are heuristics; lib/html/reader.test.lsc holds the shells
(Create React App, Vite, Next.js, Nuxt, Vue, Angular, AngularJS, Gatsby,
SvelteKit and Flutter starter pages, warnings, redirects) and the static
pages with scripts they are tested on.

**Text.** One walk of the document in tree order, linear in its size:

- Left out, with all they hold: `head`, `script`, `style`, `noscript`,
  `template`, `svg`, `iframe`, `object`, `canvas`, `noembed` and
  `noframes` (by local name, in any namespace), and comments, DOCTYPEs
  and processing instructions. A `template`'s contents are never
  children of the element, so they are never read.
- Each HTML `p`, `div`, `br`, `li`, `ul`, `ol`, `tr`, `table`,
  `section`, `article`, `header`, `footer`, `nav`, `main`, `aside`,
  `h1` to `h6`, `pre`, `blockquote`, `hr`, `dt`, `dd`, `figure`,
  `figcaption`, `form` and `title` starts and ends a line (`br` and
  `hr`, which have no end, once), and each `td` and `th` is set apart by
  spaces.
- An HTML `a` whose `href`, stripped as the URL parser strips it, is not
  empty and not a `javascript:` URL is written `[label](url)`: `url` the
  `href` resolved against the document's base URL (`documentBaseUrl` of
  `base_url`), or the stripped `href` as written when it doesn't resolve;
  `label` the link's text with its line breaks (the block elements
  inside it, which give spaces there) and whitespace collapsed to single
  spaces. An empty label gives the bare URL. Any other `a` gives its
  text alone. A link inside a link (which the parser makes only from
  odd markup) adds its text to the outer one's label.
- The text's lines then have each run of whitespace (Unicode White_Space,
  the no-break space included) made one space, no more than one blank
  line in a row, and no whitespace at either end.

**Compared with a tag scanner.** These text rules are the ones of a
reader that scans the markup for tags with string searches, so that the
two give the same text for ordinary pages. Reading the parsed tree
instead differs, on purpose, where the scanner misreads markup: a bare
`<` or `>` in text is kept; a `>` inside an attribute value doesn't end
the tag; an unquoted `href` is read, and `data-href` is not taken for
`href`; every named and numeric character reference is decoded (the
scanner decodes 15 common ones), including the legacy ones written
without `;`; a nested `svg` is left out whole; a paragraph or link that
the next one closes ends there (`<p>a<p>b` is two paragraphs, a blank
line apart; `<a href=/x>one<a href=/y>two</a>` is two links); a title is
one line; a `javascript:` URL with leading spaces or tabs inside is
still dropped; links resolve against a `base` element's URL; a whole URL
given with no usable base is written as the URL parser writes it
(`https://a.test` is `https://a.test/`); `noembed` and `noframes` are left
out; table cells are set apart by spaces instead of run together; a
`head` whose end tag is left out ends where the body starts (the scanner
skips to a `</head>` that never comes and reads nothing); a link left
open at the end of the page keeps its text, which the scanner drops;
character references are decoded once (the scanner decodes a link's
label twice, so `&amp;lt;` reads as `<`); and text inside a table but
outside its cells is read before the table, where the parser puts it
(§13.2.6.1, foster parenting) and a browser shows it.
Like the scanner, the reader doesn't leave out elements with the
`hidden` attribute or `aria-hidden`, read an image's `alt`, or keep a
`pre` element's own spacing.

**Tests.** `lsc test lib/html` runs lib/html/reader.test.lsc, natively
and with `--target node`. `lsc test lib/html/tests` also runs a timing
check (lib/html/tests/reader.lsc; `--reader` runs it alone) that reads
two pages, one four times the size of the other, and fails when the
bigger one takes more than 8 times as long, so a reader whose time grew
with the square of the size would fail it. Natively the pages are about
1 MB and 4 MB and one `readPage` is timed, parsing included. On node,
building the tree takes time that grows with the square of the page's
size (each change to the tree copies the arena's lists there), so
`readPage` on a page of megabytes is slow there; the pages are about
22 KB and 88 KB, parsed first, and 10 runs of `readDocument`, the
reader's own walk, are timed after one untimed run.

## Accessibility tree

`accessibilityTree(doc, base_url = "", scripting = false)` → `AxTree`:
the tree a screen reader would be given for the document, worked out
from markup alone, as HTML-AAM 1.0, accname 1.2 and WAI-ARIA 1.2 map it.
`AxTree.nodes[0]` is the Document (role `document`, named by its
title), and each other `AxNode` follows its parent in tree order:

- `node`: the DOM node (for a text run, its first Text node); `role`;
  `name` and `description`; `parent` and `children` (indexes into
  `nodes`).
- `level`: a heading's level (`h1` to `h6`, `aria-level` over it, 2 for
  a `heading` role with neither); 0 otherwise.
- `href`: a link's `href` as written; `url`: it resolved against the
  document's base URL, `resolveUrl(href, documentBaseUrl(doc,
  base_url))` (see URLs above), null when it doesn't resolve.
- `value` and `input_type`: an `input`'s value as a user sees it (a
  password masked with `•`; a range's `value`, or its default when
  `value` is not a valid floating-point number (the midpoint, or `min`
  when `max` is below `min`), raised to `min`, lowered to `max` unless
  `max` is below `min`, and rounded to `step` from the step base as HTML
  sanitizes it, in whole numbers: with a nonzero fraction or an exponent
  in `min`, `max`, `step`, `value` or the step base, a valid `value` as
  written and otherwise null; a color's `#000000`
  when it has none), a `textarea`'s text, a `select`'s selected options
  (their labels joined by `, `), a `meter`'s or `progress`'s `value`, or a
  range role's `aria-valuetext` or `aria-valuenow`.
- States: `checked` and `pressed` (`Toggle`: `.absent`, `.off`, `.on`,
  `.mixed`), `expanded` and `selected` (`bool | null`), `disabled`
  (natively, by a disabled `fieldset` outside its first `legend`, by its
  own `aria-disabled`, or by an ancestor's when it is focusable, as
  WAI-ARIA 1.2 says), `required`, `readonly`,
  `invalid`, `multiselectable`, `focusable` and `tab_index`. A native
  attribute wins where the element has one (`checked` on a checkbox,
  `selected` on an `option`, `required` on a field); ARIA's otherwise.

`tree.render()` gives one line per node, indented two spaces a level:
`- role "name"` then its properties, as `- link "Docs"
href=https://example.com/docs` or `- textbox "Email" value="a@b.c"
type=email required`; a link's URL (or its `href` as written, when it
doesn't resolve) is quoted when it is empty or holds a code point
outside printable ASCII (whitespace, a control character, a no-break
space or any other non-ASCII one), `"` or `\`, so it can't pose as a
state or a line (`href="javascript:x required"`). Quoted text escapes
`\`, `"`, control characters and U+2028/U+2029 (`\n`, `\u2028`), and
unquoted text turns them into spaces, so each node keeps to one line
even for a reader that splits on Unicode line breaks. A text run is
`- text: ...`; a node with no name whose only child is a text run
takes it on its line (`- paragraph: Hello`); text children that only repeat a name taken from them are left
out. `tree.interactive()` lists the nodes a user acts on (widget roles
and anything focusable) and `tree.landmarks()` the landmarks (banner,
complementary, contentinfo, main, navigation, search, and a form or
region with a name); `AxNode.isInteractive()` and `isLandmark()` test
one. `computedRole(doc, id)`, `accessibleName(doc, id)` and
`accessibleDescription(doc, id)` give one element's; each works the
whole document out again, so for many elements build the tree.

- Roles: the first token of `role` that names a WAI-ARIA 1.2 role that
  is not abstract (`image`, WAI-ARIA 1.3's synonym, is taken as `img`),
  else the element's implicit role from HTML-AAM §3.5, under its
  computed-role names (`html-` and the element name for one with no
  ARIA role, such as `html-input-password`, `html-summary` or
  `html-iframe`). `none` and `presentation` give way on a focusable
  element or one with a global ARIA attribute (WAI-ARIA 1.2 §9.3); list
  items and table parts follow a presentational container. An `li` is a
  `listitem` when its parent in the accessibility tree (past generic and
  presentational elements) is an `ol`, `ul` or `menu` with the list role,
  `none` when that list is presentational (WAI-ARIA 1.2 §9.3), else
  `generic`.
  `header`, `footer` and `aside` are scoped to their nearest `body`,
  `main` or sectioning element (`article`, `aside`, `nav`, `section`):
  scoped to `body`, `header` and `footer` are `banner` and `contentinfo`;
  scoped to `main` or a sectioning element, `sectionheader` and
  `sectionfooter`, left `generic` when unnamed, not focusable and
  without a global ARIA attribute. `aside` is `complementary`, except
  scoped to a sectioning element and unnamed (`generic`). `section` is
  `region` only when named. Whether such an element is named, for its
  role, is whether it has a non-blank `aria-label` or `title`, or an
  `aria-labelledby` naming an element whose content that is not hidden
  holds text, an `aria-label` or an `img` `alt` (all its content, for a
  hidden one): the full name computation needs the roles this decides.
  A `th` with no `scope` is a column header in a `thead`; elsewhere, by
  a heuristic of this package, a row header in a row with `td` cells and
  a column header otherwise (HTML's table model, which assigns headers
  through spans, is not run).
- `svg`: HTML-AAM leaves it to the SVG Accessibility API Mappings, which
  this package does not follow. As a simplification of its own, an
  `svg` named by `aria-label`, `aria-labelledby`, `title` or a `title`
  child is an `img` whose content is not walked, and an unnamed one has
  no role, its text joining the text around it.
- Names: accname 1.2 §4.3.2: `aria-labelledby` (its targets' content
  even when hidden), an embedded control's value inside another
  control's label, `aria-label`, the host language's own sources
  (HTML-AAM §4.1: `label` elements by `for` or wrapping, `alt`, `value`
  and the "Submit"/"Reset" defaults of button inputs, `placeholder`,
  `legend`, `caption`, the `figcaption` of a `figure` that holds no
  other flow content for its `img` (the elements around the image and
  `source` aside), an option's `label`, an SVG `title` child), name
  from content for the roles that allow it and for everything inside a
  label or reference, then `title`. A hidden `label`, `legend`, `caption`
  or `figcaption` still names its element, as a hidden reference does.
  A table's own `tr`, `td` and `th` are not named from their content
  (HTML-AAM §4.1.12), only by `aria-labelledby`, `aria-label` or
  `title`. Each node is consulted once in one computation (a second
  reference to it gives nothing), so a name costs time linear in the
  document. Block-level elements are set apart by spaces in name from
  content (accname leaves this open). Roles that prohibit a name
  (`generic`, `paragraph`, ...) get none. Descriptions (HTML-AAM §4.2):
  `aria-describedby`, a non-blank `aria-description`, a table's caption,
  a details element's first `summary`'s text, a button input's `value`, then `title`,
  each unless it is the name.
- What is pruned: the elements HTML's own style sheet doesn't render
  (§15.3.1: `head`, `script`, `style`, `template`, `datalist` and the
  rest; and SVG's `defs`, `title`, `desc` and other unrendered
  elements), the `hidden` attribute, `aria-hidden="true"` (not on `html`
  or `body`, as HTML-AAM says), `inert`, `input type=hidden`, a `dialog`
  without `open`, a closed `details` element's content other than its
  first `summary`, and with `scripting`, `noscript`. CSS is out of scope:
  no style sheet is applied, so content hidden by `display: none` or
  `visibility: hidden` in CSS stays in the tree, and generated content
  (`::before`) is absent.
- What the tree keeps: elements with a role, but not `generic`,
  `none` or no role (unless focusable), nor text-level ones (`strong`,
  `emphasis`, `code`, `mark`, `html-label`, ...), whose text joins the
  text around them; `computedRole` still gives their roles. Text joins
  into runs across inline elements, breaks at block-level elements and
  `br`, and has its whitespace collapsed. The children of roles whose
  children are presentational (`button`, `img`, `checkbox`, `option`,
  ...) and of `input`, `textarea`, `iframe`, `object`, `embed`, `audio`
  and `video` are not nodes.
- Not done: `aria-owns` reordering, `aria-activedescendant`, CSS, shadow
  roots and slots, form-associated custom elements, HTML-AAM's minimum
  roles, SVG-AAM (see `svg` above), HTML's table model for `th` (see
  above), value sanitizing beyond a range's whole numbers (a range with
  fractions, and `number` and date values, are shown as written), and the
  live state a script would change (`indeterminate`, a value typed in).
  A name computation follows the tree and references at most 200 levels
  deep; past that, text in a deeper document is left out of the name.
  The roles, states and scopes that depend on ancestors are worked out
  once per document, top down, so building the tree takes time linear in
  the document apart from the names themselves.

## Positions

Each `ParseIssue` has the line and column html5lib-tests expects, from 1,
the column in UTF-16 code units (a character past U+FFFF counts 2):

1. An error is at the current input character, or at the end of the
   input for an EOF error.
2. An input-stream error (`surrogate-in-input-stream`,
   `noncharacter-in-input-stream`, `control-character-in-input-stream`)
   is reported once, the first time its character is consumed.
3. A named reference's `missing-semicolon-after-character-reference` is at
   the character after the name, and the numeric character reference end
   state's errors (§13.2.5.84) at the character after the reference.
4. The markup declaration open state consumes one character first, so an
   `incorrectly-opened-comment` is at the character after `<!`; `PUBLIC`
   and `SYSTEM` after a DOCTYPE name are matched from the current
   character.
5. An `eof-in-processing-instruction` in a processing instruction's data
   is at the character that ended its target.

## html5lib-tests

`lsc test lib/html/tests` runs every `.test` file of html5lib-tests'
tokenizer suite, vendored at tests/html/html5lib-tests (commit
c5495c539ca8a79c3c5107f5f14010bcff9a35d5), each case once for each of its
`initialStates`, and compares the tokens and the parse errors (code, line
and column, in order) exactly. `doubleEscaped` cases have their `\uXXXX`
escapes decoded; `xmlViolationTests` compare only tokens, after the XML
coercion the suite's README describes; their errors are not compared,
since the suite lists none for inputs that raise some. The test fails on any
failure, any case it can't read, a skip it doesn't list, or a file or
count that changed. lib/html/tokenizer.test.lsc covers what the suite
can't reach: the pull API a tree builder drives, processing instruction
targets the suite doesn't use, CDATA sections where they are allowed and
the source order of attributes. Counts at that commit:

| File | Runs | Passed | Failed | Skipped | Crashed |
|---|---:|---:|---:|---:|---:|
| contentModelFlags.test | 24 | 24 | 0 | 0 | 0 |
| domjs.test | 56 | 56 | 0 | 0 | 0 |
| entities.test | 80 | 80 | 0 | 0 | 0 |
| escapeFlag.test | 9 | 9 | 0 | 0 | 0 |
| namedEntities.test | 4210 | 4210 | 0 | 0 | 0 |
| numericEntities.test | 336 | 336 | 0 | 0 | 0 |
| pendingSpecChanges.test | 1 | 1 | 0 | 0 | 0 |
| test1.test | 69 | 69 | 0 | 0 | 0 |
| test2.test | 46 | 46 | 0 | 0 | 0 |
| test3.test | 1802 | 1802 | 0 | 0 | 0 |
| test4.test | 85 | 85 | 0 | 0 | 0 |
| unicodeChars.test | 323 | 323 | 0 | 0 | 0 |
| unicodeCharsProblematic.test | 5 | 1 | 0 | 4 | 0 |
| xmlViolation.test | 4 | 4 | 0 | 0 | 0 |
| **Total** | **7050** | **7046** | **0** | **4** | **0** |

The 4 skipped runs are unicodeCharsProblematic.test's "Invalid Unicode
character U+DFFF", "U+D800", "U+DFFF with valid preceding character" and
"U+D800 with valid following character": their input is a lone
surrogate, which a `str` (UTF-8) can't hold, so no LightScript caller can
give it to the tokenizer.

## Tree construction

`lsc test lib/html/tests` also runs every `.dat` file of web-platform-tests'
(github.com/web-platform-tests/wpt, BSD-3-Clause) html/syntax/parsing
tree construction tests (html5lib-tests' tree construction suite, which
moved there), vendored at tests/html/wpt-parsing (commit
c9d94e6d524849876b44601154fb674b3f62915f). Each case runs once
with the scripting flag on and once off, or only in the mode its
`#script-on` or `#script-off` names; a `#document-fragment` case runs
`parseFragment` with that context element. The tree, written in the
suite's indented format, must equal `#document` exactly. Parse errors are
not graded, as html5lib's own runners don't grade them: the suite lists
its own messages, not the Living Standard's codes; the harness prints how
many runs give the expected number of errors (2921 of 3898) as
information. The suite pins each file's run count and passing count,
lists each run expected to fail by name, and fails on a crash, a passing
count below its pin, a failing run it doesn't list, a listed run that
passes, a missing or new file, a case it can't read, or a skip it
doesn't list. Counts at that commit:

| File | Runs | Passed | Failed | Skipped | Crashed |
|---|---:|---:|---:|---:|---:|
| adoption01.dat | 36 | 36 | 0 | 0 | 0 |
| adoption02.dat | 8 | 8 | 0 | 0 | 0 |
| blocks.dat | 96 | 96 | 0 | 0 | 0 |
| comments01.dat | 32 | 32 | 0 | 0 | 0 |
| doctype01.dat | 74 | 74 | 0 | 0 | 0 |
| domjs-unsafe.dat | 98 | 98 | 0 | 0 | 0 |
| entities01.dat | 150 | 150 | 0 | 0 | 0 |
| entities02.dat | 52 | 52 | 0 | 0 | 0 |
| foreign-fragment.dat | 132 | 132 | 0 | 0 | 0 |
| html5test-com.dat | 60 | 60 | 0 | 0 | 0 |
| inbody01.dat | 8 | 8 | 0 | 0 | 0 |
| isindex.dat | 8 | 8 | 0 | 0 | 0 |
| main-element.dat | 6 | 6 | 0 | 0 | 0 |
| math.dat | 16 | 16 | 0 | 0 | 0 |
| menuitem-element.dat | 40 | 40 | 0 | 0 | 0 |
| namespace-sensitivity.dat | 2 | 2 | 0 | 0 | 0 |
| noscript01.dat | 18 | 18 | 0 | 0 | 0 |
| pending-spec-changes-plain-text-unsafe.dat | 2 | 2 | 0 | 0 | 0 |
| pending-spec-changes.dat | 6 | 6 | 0 | 0 | 0 |
| plain-text-unsafe.dat | 106 | 106 | 0 | 0 | 0 |
| processing-instructions.dat | 247 | 247 | 0 | 0 | 0 |
| quirks01.dat | 8 | 8 | 0 | 0 | 0 |
| ruby.dat | 42 | 42 | 0 | 0 | 0 |
| scriptdata01.dat | 52 | 52 | 0 | 0 | 0 |
| scripted_adoption01.dat | 1 | 0 | 0 | 1 | 0 |
| scripted_ark.dat | 1 | 0 | 0 | 1 | 0 |
| scripted_foster01.dat | 2 | 0 | 0 | 2 | 0 |
| scripted_webkit01.dat | 2 | 0 | 0 | 2 | 0 |
| search-element.dat | 16 | 16 | 0 | 0 | 0 |
| svg.dat | 16 | 16 | 0 | 0 | 0 |
| tables01.dat | 38 | 38 | 0 | 0 | 0 |
| template.dat | 254 | 248 | 6 | 0 | 0 |
| tests1.dat | 224 | 224 | 0 | 0 | 0 |
| tests10.dat | 108 | 108 | 0 | 0 | 0 |
| tests11.dat | 26 | 26 | 0 | 0 | 0 |
| tests12.dat | 4 | 4 | 0 | 0 | 0 |
| tests14.dat | 14 | 14 | 0 | 0 | 0 |
| tests15.dat | 28 | 28 | 0 | 0 | 0 |
| tests16.dat | 382 | 382 | 0 | 0 | 0 |
| tests17.dat | 26 | 26 | 0 | 0 | 0 |
| tests18.dat | 71 | 71 | 0 | 0 | 0 |
| tests19.dat | 214 | 214 | 0 | 0 | 0 |
| tests2.dat | 126 | 126 | 0 | 0 | 0 |
| tests20.dat | 128 | 128 | 0 | 0 | 0 |
| tests21.dat | 46 | 46 | 0 | 0 | 0 |
| tests22.dat | 10 | 10 | 0 | 0 | 0 |
| tests23.dat | 10 | 10 | 0 | 0 | 0 |
| tests24.dat | 16 | 16 | 0 | 0 | 0 |
| tests25.dat | 52 | 52 | 0 | 0 | 0 |
| tests26.dat | 40 | 40 | 0 | 0 | 0 |
| tests3.dat | 48 | 48 | 0 | 0 | 0 |
| tests4.dat | 18 | 18 | 0 | 0 | 0 |
| tests5.dat | 32 | 32 | 0 | 0 | 0 |
| tests6.dat | 104 | 104 | 0 | 0 | 0 |
| tests7.dat | 68 | 68 | 0 | 0 | 0 |
| tests8.dat | 20 | 20 | 0 | 0 | 0 |
| tests9.dat | 54 | 54 | 0 | 0 | 0 |
| tests_innerHTML_1.dat | 162 | 162 | 0 | 0 | 0 |
| tricky01.dat | 18 | 18 | 0 | 0 | 0 |
| void-in-phrasing.dat | 26 | 26 | 0 | 0 | 0 |
| webkit01.dat | 104 | 104 | 0 | 0 | 0 |
| webkit02.dat | 96 | 96 | 0 | 0 | 0 |
| **Total (62 files)** | **3904** | **3892** | **6** | **6** | **0** |

The 6 skipped runs are the cases of scripted_adoption01.dat (1),
scripted_ark.dat (1), scripted_foster01.dat (2) and scripted_webkit01.dat
(2): each runs a script while the parser runs (`document.write`, or a
script that changes the DOM), and this parser runs none.

The 6 failing runs are template.dat's three cases
`<head><template></template></head><p><frameset>`,
`<template>x</template><p><frameset>` and
`<head></head><template></template><p><frameset>` (scripting on and off):
they expect the `<frameset>` to replace the body, but the Living
Standard's "in head" rules for a `template` start tag set the frameset-ok
flag to "not ok", so the "in body" rules for `<frameset>` ignore it. The
parser follows the standard.

Each run also checks the serializer: the parsed tree, serialized by
`serialize` and parsed again the same way (the same scripting flag, and
for a fragment case the same context element), should give the same tree.
§13.3 warns that some trees don't survive that trip: markup the parser
rearranged (misnested formatting elements, foster-parented table
content), a `pre`, `textarea` or `listing` whose text starts with a
newline, script text that holds `</script>` inside an escaped comment, a
DOCTYPE's public and system identifiers, and so on. So the suite pins
each file's count of runs that round-trip, and fails on a count below its
pin. At that commit 3717 of the 3898 runs that aren't skipped
round-trip: every run of 41 files (the 4 scripted files run none), and
in these 17:

| File | Runs | Round-trip |
|---|---:|---:|
| adoption02.dat | 8 | 6 |
| doctype01.dat | 74 | 42 |
| foreign-fragment.dat | 132 | 130 |
| plain-text-unsafe.dat | 106 | 98 |
| quirks01.dat | 8 | 0 |
| template.dat | 254 | 252 |
| tests1.dat | 224 | 216 |
| tests16.dat | 382 | 332 |
| tests18.dat | 71 | 34 |
| tests19.dat | 214 | 210 |
| tests2.dat | 126 | 122 |
| tests20.dat | 128 | 124 |
| tests26.dat | 40 | 38 |
| tests3.dat | 48 | 42 |
| tests4.dat | 18 | 12 |
| tests6.dat | 104 | 102 |
| webkit02.dat | 96 | 92 |

Each of the 181 others is one of those §13.3 cases: a DOCTYPE written
without its identifiers, so the document's quirks mode, and with it the
tree, changes (doctype01, quirks01, tests6); a nested `a`, `nobr`, `p`
or `form` the parser split or moved around a `table`; a `pre` or
`textarea` whose text starts with a newline; text with a CR or a NUL,
which the parser turns into LF or U+FFFD; `plaintext` text that holds
`</plaintext>` or other markup; a `script` left in its escaped state; and
a fragment whose context is a raw text element (`style`, `plaintext`),
whose text `serialize` escapes, since its parent is the fragment.
`lsc run lib/html/tests -- --tree -v` prints each one's markup.

html5lib-tests' `serializer/` fixtures (at the same pinned commit) are
not run: they test html5lib's own configurable serializer (unquoted
attribute values, omitted optional tags, whitespace and meta-charset
options) from token streams, not the §13.3 algorithm, so most of their
expected outputs are not what §13.3 writes. lib/html/serialize.test.lsc
tests §13.3 directly instead.

html5lib-tests' pinned commit (c5495c5, the tokenizer suite's) has no
`tree-construction/` folder: html5lib-tests 224991ec10db ("Tree
construction tests have moved to WPT") removed it. Its last copy, at
9329e64694e7835d0dcff9811e22856ef6ad16f9 (MIT), is not vendored, since
the WPT files above carry it on. Run once in place of the WPT files, it
gave 3541 passed, 8 failed, 4 skipped and 0 crashed of 3553 runs in 60
files; every failing run (html5test-com.dat 2, tests1.dat 6) expects
`<?...>` to be a bogus comment, where the Living Standard now parses a
processing instruction, and WPT's copies of those cases expect that.

## Provenance

Every hand-written source file here opens with a `Provenance:` line
naming what its author read; entities.lsc is generated and names its
source in its header. lib/html is written from the WHATWG HTML Living Standard
(html.spec.whatwg.org), the WHATWG DOM and Infra Standards
(dom.spec.whatwg.org, infra.spec.whatwg.org), W3C Selectors Level 4 and
CSS Syntax Level 3 (its An+B microsyntax), W3C HTML Accessibility API
Mappings 1.0 (Working Draft, 4 December 2026), Accessible Name and
Description Computation 1.2 (Working Draft, 4 November 2026) and
WAI-ARIA 1.2 (Recommendation, 6 June 2023), html5lib-tests (MIT) and
web-platform-tests' html/syntax/parsing tests (BSD-3-Clause) alone. Ladybird (BSD-2)
may be read and a passage ported only with its notice and a provenance
line naming a pinned commit. The source of Blink, WebKit, Gecko, Servo
and html5ever is never read for this package, so that none of their
LGPL or MPL code reaches it: those engines are black-box oracles only.
entities.lsc is generated by tools/generate-html-entities.lsc from the
standard's entities.json; its header names that file's sha256.
reader.lsc also follows the WHATWG URL Standard, and takes its text rules
(above, "Compared with a tag scanner") from our own earlier tag-scanner
page reader; its app-shell heuristics are our own.
