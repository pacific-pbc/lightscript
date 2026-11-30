# The `lsc/url` package

URLs for LightScript, written in LightScript in `lib/url/`, the same on
native and on node, with no capability. It parses and writes URLs as the
WHATWG URL Standard does, as browsers and node's `URL` do, and has the
percent-encoding and query-string codecs that HTTP clients and servers
need. Before it, programs hand-rolled `encodeURIComponent` and Host-header
parsing (three copies in one downstream project).

## The package

1. `lib/url/package.lsc`: name `lsc/url`, version `0.2.0`, no
   capabilities and no dependencies. Code imports it as `lsc/url` from the
   packages lsc embeds (docs/script-mode.md), or as `url` with
   `Dep(name: "url", path: ...)`.
2. Files: `url.lsc` (`Url`, `parse`), `parser.lsc` (the URL Standard's
   basic URL parser, as a byte-wise state machine), `host.lsc` (host,
   IPv4 and IPv6 parsing), `idna.lsc` and the generated `idnatables.lsc`
   (UTS #46 domain to ASCII, Punycode), `encode.lsc` (percent-encoding,
   and `urlError`, which builds the `ParseError`) and `query.lsc` (query
   strings and forms).

## Parsing and writing

1. `parse(text: String) -> Url | ParseError`. `Url` has the fields
   `scheme`, `username`, `password`, `host: String | null`,
   `port: Port | null`, `path`, `query: String | null` and
   `fragment: String | null`, each percent-encoded as the URL holds it.
   The parser lowercases the scheme and host, resolves `.` and `..`
   segments, percent-encodes what a part cannot hold, drops a default
   port, and turns an international domain into its `xn--` form.
2. `u.text()` is the URL Standard's serializer; `parse(u.text())` gives
   `u` again. `Url` implements `Text`, so `f'${u}'` works.
3. `u.resolve(reference) -> Url | ParseError` parses a relative reference
   against `u`, as a browser resolves a link (RFC 3986 section 5.4's
   examples are in the tests).
4. Accessors for HTTP: `authority()` (the Host header: `host:port`, no
   user info, no default port), `target()` (the request target: path and
   query, `/` for an empty path), `portOrDefault() -> Port | null`,
   `origin()`, `hasOpaquePath()`, and `queryPairs()`.
5. Builders: `withQuery(pairs)` (written as `encodeQuery` writes them, or
   no query for an empty list), `withFragment(text | null)` and
   `withPath(path) -> Url | ParseError`. The last two take text as a URL
   holds it, as the URL Standard's `hash` and `pathname` setters do:
   `%` escapes stay, and what the part cannot hold is encoded.
   `withPath` re-parses, so `.` and `..` resolve; a URL with an opaque
   path, such as `mailto:a@b`, refuses it.
6. `defaultPort(scheme) -> Port | null`: `Port(80)` for http and ws,
   `Port(443)` for https and wss, `Port(21)` for ftp. `p.number` is the
   port as an int.

## Refusals

A refusal is the built-in `ParseError(message, at)` (S1-01), with `at` a
byte offset into the text; the package had its own `UrlError(at, message)`
until the November 2026 stdlib merge, before any release carried it, and
the maintainers' ruling keeps it so (docs/reference.md, "Built-in
errors"). Each message says what to write instead:

1. no scheme: "`example.com/x` has no scheme: write a whole URL, as in
   `https://example.com/`, or resolve it against one with
   `base.resolve(text)`";
2. a special scheme with no host, a host missing before a port or after
   `@`, each with an example of the fix;
3. a port that is not a number, or is over 65535;
4. a host with a forbidden code point (a space, `/`, `^`, a control
   character), an invalid IPv4 or IPv6 address, or an international
   domain that UTS #46 refuses (a disallowed code point, a bidi or
   joiner rule, a bad `xn--` label), naming the code point as `U+00AD`.

`at` is the offset in the text as given. For a host, it is where the host
starts.

## Percent-encoding

1. `encodeComponent(text) -> String` encodes every byte of the UTF-8 but
   RFC 3986's unreserved characters, `A-Z a-z 0-9 - . _ ~`. It also
   encodes `! ' ( ) *`, which JavaScript's `encodeURIComponent` leaves
   alone, as OAuth 1.0 and AWS SigV4 need; every decoder reads both the
   same. `encodeBytes(b)` does it for bytes that need not be UTF-8.
2. `encodePath(text)` keeps `/` and the sub-delimiters a path segment may
   hold, and encodes `%`, `?`, `#` and `\`.
3. `decodeComponent(text) -> String | ParseError` is strict: a `%` without
   two hex digits, or escapes that are not UTF-8, are refused with the
   offset. A `+` stays a `+`.
4. `decodeBytes(text) -> Bytes` is the URL Standard's lenient
   percent-decode: it never fails, and a stray `%` stays as it is.

## Queries and forms

Pairs are `List<(String, String)>`: order and repeated names are kept.

1. `parseForm(body)` is the URL Standard's
   `application/x-www-form-urlencoded` parser: split on `&`, empty pieces
   skipped, split at the first `=`, `+` as a space, then percent-decoded,
   with U+FFFD for bytes that are not UTF-8. It never fails, as
   `URLSearchParams` never does.
2. `parseQuery(query)` is `parseForm` after one leading `?`.
3. `encodeForm(pairs)` is the URL Standard's serializer, as
   `URLSearchParams.toString()` writes: a space is `+`, and `* - . _`
   and alphanumerics stay.
4. `encodeQuery(pairs)` writes each name and value with
   `encodeComponent`: a space is `%20`. Use it for a URL's query, and
   `encodeForm` for a form body.
5. `firstValue(pairs, name) -> String | null` and
   `allValues(pairs, name) -> List<String>`.

## Hosts

1. An ASCII domain is lowercased and never refused by IDNA, even with an
   `xn--` label, as the URL Standard says for web compatibility (WPT
   commit `b63305b`, Jun 25 2026). A domain with other characters goes through UTS #46
   ToASCII with the URL Standard's flags: CheckHyphens,
   UseSTD3ASCIIRules, Transitional_Processing and VerifyDnsLength false,
   CheckBidi and CheckJoiners true; its `xn--` labels are decoded and
   checked.
2. The tables are Unicode 17.0.0, as `vendor/unicode` is.
   `tools/generate-idna.lsc` writes `lib/url/idnatables.lsc` from
   IdnaMappingTable.txt and four UCD files, whose sha256 it checks; its
   first comment says how. The tables add about 80 KB of source.
3. A host that ends in a number is an IPv4 address, with the URL
   Standard's forms: `0x7f.1` is `127.0.0.1`. IPv6 addresses are
   compressed as the standard writes them; `host` holds them without
   brackets, and `text()` and `authority()` add them.
4. A non-special scheme's host is opaque: percent-encoded, not lowercased.

## Not offered

1. Encodings other than UTF-8 for a query (the URL Standard's encoding
   override). A LightScript `String` is UTF-8.
2. The URL Standard's setters with state override (`protocol`, `host`,
   `port` and the rest on a parsed URL). `withQuery`, `withFragment` and
   `withPath` cover the HTTP uses; for the others, build the text and
   parse it.
3. A `URLSearchParams` object. The pairs are a plain list; sort it with
   `sortedBy` where an API needs sorted parameters.

## Tests

1. `lib/url/tests/main.lsc`: hand-written cases for the encoders and
   decoders, WPT's form parser and serializer cases, queries, accessors,
   RFC 3986 section 5.4's resolution examples, builders, refusals with
   their offsets and messages, and round trips.
2. `lib/url/tests/wpt/`: web-platform-tests' urltestdata.json (896
   cases), toascii.json (87) and IdnaTestV2.json (2,670), unmodified, at
   a pinned commit, under WPT's 3-clause BSD licence; its README.md has
   the provenance and how `wpt.lsc` reads each file.
3. `tests/lib_url.rs` copies the test package out of `lib/url`, locks it,
   and runs it with the WPT directory natively and on node, plain and
   under `tests/golden_node.rs`'s poisoned prelude; node's output must be
   native's, byte for byte. It also runs a script that imports the
   embedded `lsc/url` with no manifest.
4. `tests/programs/node-int-repr-coalesce-null.lsc`: `portOrDefault`
   (`self.port ?: defaultPort(self.scheme)`) found a node-target bug. A
   `?:` whose fallback may be `null` converted the combined value with
   `$BigInt`, which throws on `null`. jsgen and lsc2's node target now
   convert it with `$bigOrNull` or `$numberOrNull`, which keep `null`.
