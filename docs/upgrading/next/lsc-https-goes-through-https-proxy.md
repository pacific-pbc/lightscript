---
kind: behaviour
fix: none
pr: 8623
---

# lsc/https sends an https URL through the CONNECT proxy `https_proxy` or `HTTPS_PROXY` names

From the https-proxy change. It is for a planned network mode of
a sandboxed box, not built yet, in which a program in the box reaches
only a proxy outside it (the project lead).

1. What changed. `https.fetch` and `https.connect` read `https_proxy`,
   then `HTTPS_PROXY`: the first that is set and not empty, lowercase
   first, as curl and Python read them. With one set, an https URL's
   connection goes to that proxy, which is asked for a tunnel with
   `CONNECT <host>:<port>`, the host unresolved (the proxy resolves it);
   on a 2xx answer, the TLS handshake runs through it for the URL's
   host, as on a direct connection. Each redirect tunnels again.
   - `no_proxy`, then `NO_PROXY` (the first that is set and not empty),
     lists the hosts that go straight: comma-separated, spaces trimmed.
     `*` sends every host straight. A name matches itself and every
     host under it, on a label boundary (`example.com` and
     `.example.com` both match `api.example.com`, not
     `badexample.com`), ignoring case and a trailing dot. An IP address
     matches only itself. There are no CIDR ranges or other wildcards,
     and an entry with a port, as `example.com:443`, is ignored. Each
     redirect's host is checked again.
   - `HTTP_PROXY` and `ALL_PROXY` are not read. An `http:` URL goes
     straight, and `fetch` reads none of the four variables until a hop
     is https (a redirect from http to https reads them then).
   - The proxy's value is checked only for a connection that would go
     through it. HTTP hops do not read proxy variables. An HTTPS host
     matched by the selected bypass list skips proxy URL parsing,
     including malformed URLs. Errors from env.get propagate before
     bypass matching. Native reads reject non-UTF-8 values; Node may
     return replacement characters when raw environment bytes are
     unavailable.
   - With neither `https_proxy` nor `HTTPS_PROXY` set, nothing changes.
2. What they see.
   - A proxy that answers CONNECT with an HTTP/1.x status other than 2xx
     fails the request with a `RefusedError` naming the proxy, its
     variable and its status line, whatever body follows; for 407, it
     adds that lsc/https sends no credentials.
   - An error connecting to the proxy, or writing CONNECT or reading its
     answer, keeps its `IoError` member, and its message starts "the
     proxy at <host>:<port> (<variable>): ", the port always written (80
     for `http://proxy.example`). A time-out is a `TimedOutError`, as
     without a proxy; once connected to the proxy, its message is "timed
     out".
   - An answer cut short is a `ClosedError`; an answer whose head is
     past 8 KiB, that has no HTTP/1.x status line, or that is a 2xx with
     bytes after its head is an `InvalidDataError`.
   - A value that is not `http://<host>[:<port>]` (a user name or
     password, a path, a query, a fragment, an `https:` or `socks5:`
     proxy, or no URL at all) fails a request that would go through it
     with an `InvalidError` that names the variable, before any
     connection. A value with a user name or password is never echoed;
     another is, escaped. It never falls back to a direct connection.
   - A host that is not a DNS name fails before any connection, with the
     `tls.TlsError` lsc/tls gives it without a proxy.
3. What to do. Nothing for a program that should use the proxy its
   environment names, as curl and most clients do. A program that must
   not, run where one is set, lists its hosts in `no_proxy` (or sets it
   to `*`), or unsets `https_proxy` and `HTTPS_PROXY` for it, or gives
   the call `env.with(["https_proxy=", "HTTPS_PROXY="])`.

## Behaviour change

`https.fetch` and `https.connect` go through the CONNECT proxy that
`https_proxy` (else `HTTPS_PROXY`) names, for https URLs whose host
`no_proxy` (else `NO_PROXY`) does not list (next release). Before, they
ignored all four and connected straight. A program run with a proxy
variable set, and not empty, now reaches its https servers through that
proxy, or fails with a `RefusedError` when the proxy refuses the tunnel,
or with an `InvalidError` when the value is not
`http://<host>[:<port>]`. `HTTP_PROXY` and `ALL_PROXY` are still
ignored, and `http:` URLs, and https hosts `no_proxy` lists, still go
straight. HTTP hops do not read proxy variables. An HTTPS host matched
by the selected bypass list skips proxy URL parsing, including
malformed URLs. Errors from env.get propagate before bypass matching.
Native reads reject non-UTF-8 values; Node may return replacement
characters when raw environment bytes are unavailable. List the hosts in
`no_proxy`, or unset or empty both proxy variables, for a program that
must connect straight.

Not loud: ☑️ whether a proxy is used depends on the environment the
program runs in, which no compile error can see, and with neither
variable set nothing changes (the project lead's
route 1 to a network mode for a sandboxed box, planned, Nov 15).
