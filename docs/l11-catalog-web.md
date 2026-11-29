# L11: the `lsc/catalog_web` package

Catalog's versions, deprecation and cost-based rate limits, as `lsc/web`
middleware (docs/l10-web.md, "Middleware"), in `lib/catalog_web/`. The
package holds no capability. The calls are ☑️ in
a web-framework design decision (C5 and C6), from
the Catalog standard's sections 6 and 7.

## Takeaways

1. `catalog_web.versioning(version, doc_prefix, deprecated)` sends
   `Catalog-Version` on every reply, marks each call to a deprecated
   operation (RFC 9745 `Deprecation`, RFC 8594 `Sunset`, a `Link`, and an
   MCP notice), and answers 410 `gone` from its sunset on.
2. `catalog_web.rateLimiter(costs, policies, most_buckets)` charges each
   operation call its cost in token buckets, answers 429 when a call does
   not fit, and reports the caller's own bucket in `RateLimit-Policy` and
   `RateLimit` (draft-ietf-httpapi-ratelimit-headers-11).
3. `catalog_web.releaseCheck(old, new, old_version, new_version,
   release_ms)` compares two `lsc catalog --dump` documents and refuses a
   version too small for the changes, and a new deprecation whose sunset
   is less than 90 days away.
4. Metering is design only: `catalog_web.meterEvent(req, costs)` gives the
   event of a charged call, and `catalog_web.Meter` is the interface a
   deployment implements. Nothing prices, bills or sends events.

## Use

```lsc
import lsc/web
import lsc/catalog_web

fn serve(mut app: web.App) -> null | catalog_web.VersioningError | catalog_web.RateLimitError:
  deprecated = [
    catalog_web.Deprecated(
      path: "notes.old"
      replacement: "notes.create"
      since_ms: 1793836800000
      sunset_ms: 1806451200000
    )
  ]
  versions = catalog_web.versioning("1.4.0", "https://notes.example/api/v1/catalog/", deprecated)!
  costs = [catalog_web.Cost(path: "notes.import", units: 5)]
  policies = [
    catalog_web.Policy(name: "per-caller", kind: "principal", quota: 600, window_s: 60)
    catalog_web.Policy(name: "each-op", kind: "global", quota: 5000, window_s: 1)
  ]
  limiter = catalog_web.rateLimiter(costs, policies, 100000)!
  now app.use(versions as web.Middleware)
  now app.use(limiter as web.Middleware)
  null
```

Put authentication first, so the limiter sees the caller's principal and
tenant, then versions, so a call past its sunset is not charged, then the
limiter.

## Versions and deprecation

1. `version` is the release's Catalog version, `major.minor.patch` with no
   leading zeros and no pre-release; anything else is a
   `VersioningError`. Every reply that reaches the middleware carries it
   as `Catalog-Version`. A request refused before the middleware runs, for
   a foreign `Origin`, does not.
2. `Deprecated(path, replacement, since_ms, sunset_ms)`: `replacement` is
   "" for none; the times are Unix milliseconds. A sunset before its
   deprecation, and an operation listed twice, are refused.
3. Before the sunset, a call to a deprecated operation, on either surface,
   carries `Deprecation: @<since in Unix seconds>`, `Sunset: <IMF-fixdate>`
   (`catalog_web.httpDate(ms)` writes one) and, when `doc_prefix` is not
   "", `Link: <doc_prefix + path>; rel="deprecation"`. With no prefix no
   `Link` is sent, so it never names a page the server does not serve.
   Its MCP result starts with a text block of its own: `Deprecated:
   notes.old is removed on 2027-03-31; use notes.create.`
4. From the sunset on, the call is 410 `gone`, with the replacement in
   `use`; the handler does not run. On MCP it is a tool execution error.
5. `catalog_web.parseVersion(text)` gives a `Version` (`major`, `minor`,
   `patch`) or null.

## Rate limits

1. `Cost(path, units)`: an operation's cost, as the Catalog dump's
   `cost`, from 1 to 1,000,000. An operation that `costs` does not list
   costs 1.
2. `Policy(name, kind, quota, window_s)`: a token bucket of `quota` units,
   up to 1,000,000, that refills evenly over `window_s` seconds, up to
   366 days. `name` is letters, digits,
   `-`, `_` and `.`, and goes in the headers. `kind` says whose bucket a
   call takes:
   1. `principal`: the caller's, over all operations;
   2. `principal_op`: the caller's, for each operation;
   3. `tenant`: the caller's tenant's, over its principals; a caller with
      no tenant takes none;
   4. `global`: each operation's, over all callers.
3. Only `/api` and `/mcp` operation calls are charged. MCP `initialize`,
   `ping` and `tools/list`, the OpenAPI document and the app's routes are
   not.
4. A call must fit every bucket that applies, and is charged in all of
   them or none. Units are counted in thousandths and the refill keeps
   its remainder, so a bucket refills exactly.
5. A call that does not fit is 429 `rate_limited`, with `retry_after_s`,
   the longest wait of the buckets it does not fit, and `policy`, that
   bucket's policy when it is the caller's own (a global one is not
   named). On `/api` the reply carries `Retry-After`. On MCP it is a tool
   execution error in a 200, so the model sees it, with no `Retry-After`.
6. A call whose cost is more than a bucket's quota can never fit: 429
   `over_quota`, with no `Retry-After`.
7. Every `/api` and `/mcp` reply carries `RateLimit-Policy:
   "per-caller";q=600;w=60` and `RateLimit: "per-caller";r=599;t=1` for
   the caller's own bucket closest to its limit, by the share it has
   left. `r` is rounded down; `t`, the seconds until the bucket is full,
   up. A global bucket is never reported; a caller with no bucket of its
   own gets neither header. The quota is in cost units, not requests.
8. The buckets live in memory, in the middleware, at most
   `most_buckets`. When a new one would pass that, the full ones are
   dropped (a full bucket is the same as none), at most once a second,
   since it looks at every bucket; when none can go, the call is 503
   `rate_limiter_full` with `Retry-After: 1`.
9. Not built yet: the per-item charge and refund (`per_item`), a bucket
   per IP address before authentication, the trusted-proxy list, and a
   store shared by several processes.

## Metering

1. `catalog_web.meterEvent(req, costs)` gives the `MeterEvent` of an
   operation call (`request_id`, `principal`, `tenant`, `operation`,
   `units`, `at_ms`), or null for a request that is not one. Give it the
   `costs` the limiter charges, and the `call.request` of a `web.Call`,
   which passed the limiter.
2. `catalog_web.Meter` is the interface a deployment implements:
   `fn record(mut self, e: MeterEvent)`. The app calls it in sight, with
   the capabilities its meter needs.
3. The repo holds no price, no invoice, no payment and no meter that sends
   events anywhere. A billing integration waits for review of the
   metering design.

## The release check

```lsc
import lsc/catalog_web

fn check[fs.read, log](release_ms: int) -> null | IoError | catalog_web.ReleaseError:
  old <= fs.readText("catalog-1.4.0.json")
  new <= fs.readText("catalog.json")
  r = catalog_web.releaseCheck(old!, new!, "1.4.0", "1.5.0", release_ms)!
  for line in r.lines():
    _ <= log.out(line)
  null
```

1. `releaseCheck` gives a `Release`: `level`, what the changes need
   ("major", "minor", "patch" or "none"); `changes`, each a `Change`
   (`level`, `at`, `what`); and `refusals`. `r.ok()` is true when there
   are none; `r.lines()` writes one line for each change and refusal.
2. A dump that is not JSON, or a version that is not
   `major.minor.patch`, is a `ReleaseError`.
3. The new version must be greater than the old, by at least the level
   the changes need. The levels, by the standard's section 6.2:
   1. major: an operation removed; a parameter or a field removed; a
      required input field added; an input that no longer takes null, or
      an output that may now give it; an input range narrowed or an
      output range widened; a union member removed, or one added to an
      output union that is not marked `@open` in both releases; a type
      changed to another form; a result removed, or added where there was
      none; a generic type's parameters changed, by name or position;
      `effects` raised (`read`, `sensitive`, `write`, `destructive`); a
      scope the call newly needs;
   2. minor: an operation, an optional input field or an output field
      added; an input range widened; a member added to an input union or
      to an `@open` output union; an output that no longer gives null; a
      deprecation added or dropped; a cost changed; `effects` lowered; a
      scope no longer needed;
   3. patch: an operation's or a field's documentation changed.
4. A deprecation this release adds, or whose sunset it moves earlier, on
   an operation, a parameter or any item's field, must have a sunset at
   least 90 days after `release_ms`; a later sunset is minor. One an
   earlier release added is not checked again, so a release near an old
   sunset ships.
5. A struct that several operations reach is compared once, and its
   changes are named where the first operation reaches it. Another
   declared type in the same place is a major change even with the same
   fields, since generated clients name it. A union's members are
   matched each at most once: a declared type by its name, another shape
   by its form when only one member on each side has it, else by the
   whole shape. A generic type is compared by its arguments and its
   definition, a struct's fields or an alias's body. An alias is
   compared by what it stands for, and an added input field takes null
   when its alias does. A struct in both Catalogs that no operation
   reaches is compared too, as an output; an alias only where it is
   used. Each pair of shapes is compared once, so recursive types end, and
   structs are compared from a queue, so a long chain of them is no
   deeper a call; one type's shape nested more than 256 deep is refused,
   to review by hand. Range bounds are compared as the numbers the dump
   writes, so a `uint64` bound past an int's range is compared too.
6. The release records its `catalog.json` beside its binaries, so the
   next release has an old Catalog to compare. Until the release tooling
   does that, a test or a program names both files, as above.
7. Known gaps (follow-ups): when a union has two members of one form,
   such as `List<int in 0..9> | List<String>`, they are matched by their
   whole shapes, so a widened range inside one reads as a member removed
   and added (major, never too low); a union of aliases that take null
   does not make an added input field optional.
8. Not yet shared with `lsc pkg publish`'s public-surface check (the
   packages design): the two compare different inputs, a Catalog dump and a
   package's checked types, by the same table.

## Tests

`tests/catalog_web.rs` runs `lib/catalog_web/tests/main.lsc`'s 80 cases,
natively and on node: refused setups, `Catalog-Version`, the deprecation
headers with and without a prefix, the MCP notice, 410 on both surfaces;
refill, 429 with `Retry-After`, the MCP tool error, `over_quota`, the
headers for the closest own bucket, global, per-operation and tenant
buckets, the bucket bound; the meter's events; and the release check,
a case for each row of the standard's table.
