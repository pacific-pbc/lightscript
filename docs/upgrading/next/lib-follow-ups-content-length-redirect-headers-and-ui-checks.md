---
kind: behaviour
fix: none
pr: 23115
---

# lsc/http checks a caller's Content-Length as a number; lsc/https drops credential headers on a cross-origin redirect; lsc/ui refuses NUL and misnamed hand-made attributes

From the review follow-ups of four library changes.

1. What changed.
   1. `http.encodeResponse` and `http.encodeAnswer` read a caller's
      `Content-Length` as a number: `02` agrees with a 2-byte body, where
      it was refused. A value that is not ASCII digits is refused, "the
      Content-Length header is not a number of bytes", with a body or
      without one (an answer to HEAD, a 304), except where `encodeAnswer`
      drops it (a 1xx or 204) or sends a 205's `Content-Length: 0` in its
      place: `nonsense` went out unchecked.
   2. lsc/web's `conn.send`, when its write fails and the reply went
      without something (`Sent.dropped`, as why a 500 went in its place),
      gives an `OtherIoError` whose message says both, not the write's
      own `IoError` member.
   3. `https.fetch`, on a redirect to another origin, drops every header
      whose name holds `key`, `token`, `secret`, `auth`, `session`,
      `password` or `credential`, as `X-Api-Key` or `Private-Token`, as
      well as `Authorization`, `Cookie`, `Proxy-Authorization` and
      `Host`.
   4. `ui.check`, `ui.html` and the diff refuse a NUL character in a text
      node or in an attribute's, a style's or a value's text, a
      hand-made key binding whose name is not `keydown`, and a hand-made
      value whose name is not `value`.
   5. An `input` with no `type`, made by hand, is a text field to the
      diff: its value goes as a controlled value, not as an attribute.
2. What they see. `http.encodeResponse(304, "Not Modified",
   [http.Header(name: "Content-Length", value: "nonsense")], null)` is an
   `HttpError`. A view with `"a\u{0}b"` as text is a `RenderError`.
3. Who it hits. A server that sends a Content-Length that is not digits,
   or one with leading zeros that was refused; a program that matched
   the member of `conn.send`'s write error; a program that relied on a
   custom credential header crossing an origin on a redirect; a view
   with NUL in its text, or a hand-made `ui.Attr` of kind key binding or
   value under another name.
4. What to do. Send `Content-Length` as digits, or leave it to lib/http.
   Set a credential header again for the new origin where it is meant to
   go there. Take NUL out of text before the view holds it.

## Behaviour change

lib/http reads a caller's Content-Length as a number and refuses one that
is not digits, with or without a body; lsc/web's `conn.send` folds what a
reply went without into a failed write's message, as an `OtherIoError`;
`https.fetch` drops credential-named headers on a cross-origin redirect;
lsc/ui refuses NUL
in text and attribute values, a hand-made key binding not on keydown and
a hand-made value not named value, and diffs an untyped input's value as a
text field's (next release).

Not loud: ☑️ each is a run-time answer to a header, a URL, a redirect or a
view's text, which no compile error can see.
