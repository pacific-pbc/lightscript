# lsc/push: Web Push for servers

Tells a user's browsers and installed web apps that something happened
while the app is closed, as Note tells a user's phone about a new agent
reply. Lifted out of Note's push code and its web-app server,
with every rule Note learned kept; the
app's own policy (what a notice says, when a read clears it, when a push
is held back) stays in the app.

## How a push travels

1. Something happens. The app records its own notice and asks for a push:
   `await p.wantOwner(owner, topic, urgency)` for one user's devices, or
   `await p.want(device_id_or_empty, topic, urgency)` for one device (or
   every device, ""). The newest topic and urgency asked for a device
   win.
2. The app's sender task calls `deliver(p, vapid, poster, ttl_s, now_ms)`
   every few seconds. Each device asked for gets at most one push per
   spacing window (`setup`'s `spacing`; Note's is 8 s); notices meanwhile
   ride along with the next. A push is an **empty** POST to the browser's
   push service with `TTL` (the app's, never a default here; Note's is
   21600), `Urgency`, `Topic` and `Authorization: vapid t=<JWT>, k=<public
   key>`. No message text goes to Apple, Google or Mozilla, so there is no
   payload to encrypt.
3. The service worker wakes and GETs `/push/pending` with the device
   cookie. `answer`'s block answers it: it gets this browser's device,
   the caller's, and gives the app's own notices, each its own JSON.
   Each must be one JSON value with no repeated object key, nested no deeper than about 510 levels; one that is
   not makes the whole reply a 500 problem (`invalid_notice`), and
   whitespace around a notice is dropped. It
   may wait and move the app's cursor. Only the worker's own fetch
   (`ownRead`: Fetch Metadata a page cannot set) runs the block: another
   site's link or image, which the Lax cookie would follow, and a read
   with no Fetch Metadata get `{"notices":[]}` and never run it, so they
   take no notice and move no cursor. An own read whose browser has no
   device of the caller's (none, an unknown one, another owner's) gets
   `{"notices":[]}` too, and the block does not run, unless the app's
   mount opts in with `Mount(unbound_pending: true)`: then the block runs
   with null, for an app that shows something then (Note sets it for its
   latest shared notice, previews off).
4. A push service's 404 or 410 means the subscription is gone: the device
   is removed (`Gone`), if it still has the endpoint that was posted to.
   An answer for a subscription no longer on file (the device subscribed
   again, or was removed, while the push was out) is `Ignored(status)`:
   it changes nothing, and its log line says "for a subscription no
   longer on file; ignored". Any other status, or none, is `Failed(status)`: counted on the
   device (`failures`, `status`, `status_at`) for the settings page, and
   kept. `logLines` gives one line per failure naming
   the push service's host and status, never an endpoint, a browser key or
   a token.

## Endpoints

Only https endpoints on the browsers' push services are accepted, by exact
lowercase host (`fcm.googleapis.com`, `android.googleapis.com`,
`web.push.apple.com`, `updates.push.services.mozilla.com`), with a plain
path and no credentials, port, query or fragment, since the server posts
to that URL. A plain path has no empty, `.` or `..` segment and no `%`
escape at all. (Edge's Windows endpoints carry a `?token=` query, so Edge
cannot subscribe yet.)

## The device file

`loadDevices(file)` at start and `persist(p)` after each sender pass.

1. Mode 0600, written with `fs.writeAtomic` (a new file synced and renamed
   over the old), only by the sender task: requests change memory only, so
   two requests never write it out of order.
2. Fail closed: a file that is not a private regular file (lstat: a link
   is refused), or does not read back as valid devices (a `devices` that
   is an object, null or a string included), is a `PushError`,
   and the app keeps push off rather than overwrite it.
3. At most 12 devices per owner (`maxDevices`): without a cap the list,
   the file and each send pass grow without bound, as every browser,
   profile and reinstall subscribes anew and a dead one leaves only when
   its push service answers 404 or 410. An owner's 13th device drops that
   owner's oldest, never another owner's (Note has one owner, so it drops
   its oldest as it always has), and `Subscribed.evicted` names it (id, label, host;
   `logLine()`) for the app to log or show. The same endpoint under a new
   device id replaces the old record, keeping its `created_at` and
   `cursor` when the owner is the same. Under another owner it is the same
   browser, now used by them: the old owner's device goes, and
   `Subscribed.evicted` names it too (`cause: .same_browser`).
4. A 404 or 410 removes a device only while it still has the endpoint
   that was posted to: a browser that subscribed again while the push was
   out keeps its new subscription. A device that goes, by any route,
   takes its asked-for push and spacing window with it, so its id comes
   back clean.
5. Note's format, version 1, member for member: Note's
   `messages-push.json` reads as it is, and what lsc/push writes for a
   Note device is the same bytes Note writes, so moving Note onto lsc/push
   and back keeps every device, id, cursor and preference. The `previews`
   preference is Note's `previews` bool; any other preference goes in a
   `prefs` object, which Note's reader skips. The field Note calls
   `created` is `Device.created_at`. A device's `owner` is written only
   when it isn't the default owner the app names (`loadDevices(file,
   default_owner)`, `Push.setup`); a device with no `owner` reads as that
   default. Note names its one owner, so its file, which has no owners,
   reads and writes back byte for byte, and Note's older code reads what
   lsc/push writes.
6. Endpoints and browser keys never leave this file and the server's
   memory.

## The VAPID key

`KeyFile(path).load()` reads the key once at start: one line of base64
DER, the SEC 1 EC private key `openssl ecparam -name prime256v1 -genkey
-noout -outform DER` writes. The private scalar is a `Secret<Bytes>` from
then on, and signs ES256 in this process (`crypto.p256Sign`, RFC 6979
nonces): no openssl, no Keychain, no child. The package holds no `proc`,
so the checker proves no key reaches a child's argv, environment or
stdin. lsc/push never makes, writes or rotates a key: every device's
subscription is bound to the key it subscribed with.

1. The file must be a regular file with no world bit, and either
   read-only, whoever owns it (Note's `credentialKeys` rule: systemd's
   credential copy, root's 0440 or 0400 with an ACL for the unit's user,
   or the server's own 0440), or the server's own and owner-only (0600).
   A writable file with a group bit (0640, 0660) is refused.
2. A file that is missing, not private, unreadable, systemd's `absent`
   placeholder or not a P-256 key is a `KeyProblem`: a code (`missing`,
   `mode`, `unreadable`, `invalid`, `public_key`) and the path, and
   `message()` is one line naming them, never anything read from the
   file. The app decides: Note serves without push; another app may refuse
   to start.
3. **Delivery is the deployment's job.** lsc/push reads no secret store,
   no environment variable and no argv for the key. A systemd unit loads
   it with `LoadCredentialEncrypted=`, sealed from the key's copy in
   1Password, and the app reads `$CREDENTIALS_DIRECTORY/<name>`:
   `credentialKeyFile(credentials_dir, "vapid-app")` for an app named `app`,
   `vapid-prod` by default.
4. The JWT: `aud` the endpoint's origin, `exp` 12 hours ahead
   (`Vapid.lifetime_s`), `sub` the app's contact (`https:` or `mailto:`,
   not a person's address). It is kept per audience and reused until an
   hour before it ends; a 401 or 403 drops it, so the next push signs a
   fresh one.
5. `keys.keyId()` is the first 16 hex of sha256 over the public point:
   two hosts print it to show they hold the same key without anyone
   reading it.

## Routes

Each route is declared once on its request struct (`@route`), and
`mount(mut app, hook)` adds them to an lsc/web app. The app's auth step
and its Origin and CSRF checks run before `answer(p, mount, routed,
owner): device => notices`. A
route takes JSON or a form (`application/x-www-form-urlencoded`), as a
page's own form posts one: `web.decodeRoute` reads either into the
route's struct (docs/l10-web.md, "Typed server"), a form's fields by the
struct's field names. A form's `previews` is the `previews` preference
(a form can't send the `prefs` map); a field given twice is a 400, and a
field no route struct has, as the app's CSRF token, is ignored. The
device is named by an HttpOnly `__Host-` cookie (`Mount.cookie`), 32
random hex: which subscription is this browser's, read with
`web.cookie` (the first cookie of the mount's name).

**Owners.** Each device has an `owner`: the caller the app's auth step
named, which the app passes to `answer(p, mount, routed, owner)`; never
anything from the request. Every route acts on the caller's own devices
alone:

1. a subscription is the caller's; a cookie naming another owner's device
   gets a new id, and that device stays unless it has the same endpoint
   (the same browser, now used by the caller): then it goes, and
   `Subscribed.evicted` names it;
2. `GET /push/devices` lists only the caller's;
3. `POST /push/devices/remove` and `POST /push/unsubscribe` remove only
   the caller's: another owner's device id answers as an unknown one
   does (204 or 303), and the device stays;
4. `POST /push/test` reaches only the caller's (409 otherwise);
5. `GET /push/pending` runs the app's block with this browser's device
   only when it is the caller's; otherwise it answers `{"notices":[]}`
   without running it (or, under `unbound_pending`, runs it with null),
   so no other owner's device or cursor reaches the block;
6. `thisDevice`, `deviceOf` and `deviceRows` take the owner too:
   another owner's device is `.off`, none, and not listed.

So the app must authenticate every push route with its own auth step and
pass who it found (Note: its Tailscale identity, one owner). The device
id is not a credential: the owner check is what keeps one user's devices
from another.

`Mount(...)` and `Vapid(...)` check what they are given and refuse a bad
value with a `PushError` at setup: a cookie name without `__Host-` or with
a character outside a token, a settings path that is not a path on this
site (`//x`, a backslash, a URL, a space), a test topic a push service refuses, a VAPID subject that is not an
`https:` or `mailto:` URL.

| Route | Answer |
| --- | --- |
| `POST /push/subscribe` `{endpoint, p256dh, auth, prefs}` (a form: `previews` for `prefs`) | 204 with the device cookie (`Subscribed`), 400 |
| `POST /push/unsubscribe` `{endpoint}` or `{device}` | 204, or for `device` 303 to `Mount.settings_path`; 400 |
| `GET /push/pending` | 200 `{"notices":[...]}`, from `answer`'s block, for the app's own read of a device of the caller's alone (or with null under `unbound_pending`); else `{"notices":[]}` |
| `POST /push/test` | 204 and a `normal` push with `Mount.test_topic` (`Tested`: the app adds its own test notice), or 409 with no subscription |
| `GET /push/devices` | 200 `{"devices": [{id, label, host, created_at, status, status_at, failures, mine}]}` |
| `POST /push/devices/remove` `{device}` | 204, or 303 for a form; 400 |

With no key loaded, every route answers 503. Problems are plain RFC 9457
problems with a `code`; none names an endpoint or a key.

What a page reads around them: `pageSetup(p)` (the public key, base64url,
and the routes' paths; null when push is not set up), `thisDevice(p,
mount, headers, owner)` (`.on`, `.off` or `.none`, and whether previews
are on), `deviceOf(p, mount, headers, owner)`, `deviceRows(p, mount,
headers, owner)`, and
`manifest(name, start_url, theme_color, background_color, icons)`, the web
app manifest an installed app needs (`manifestReply` serves it).

## Tests

`lsc test lib/push/tests`, natively and on node, apart from
`tests/links`, which is native only (`fs.symlink` is not on node yet)
(`lsc test lib` runs them): the key file and its forms, the JWT and its signature, endpoint
validation, the device file (Note's bytes, fail-closed reads, 0600
writes), the state's dedupe, cap and spacing, delivery and its 404/410
prune, every route, the manifest, and a test that the key never shows.
They sit in a package of their own, which imports lsc/push, as a node
test build of a folder takes no `pub fn` beside its tests.
`FakePushService` and
`FakePoster` are a push service in memory that keeps each request (method,
host, path, headers with the JWT's signature masked, body) for an app's
own tests too.
