---
kind: new
fix: none
pr: 40482
---

# An lsc/web connection can read a request's head and its body in two calls, from two tasks

1. What's new.
   1. `web.Connection` has three methods that split `next` in two.
      `nextHead()` reads and parses the next request's head, reads none
      of its body and sends no `100 Continue`, and gives the
      `http.RequestHead`, or null once the connection is closed (a
      refused head, a failed read and `request_timeout_ms` are answered
      and close the connection as in `next`). The head then waits on the
      connection for exactly one of `readBody(admit)`, which reads its
      body and gives the `web.Request` as `next` does (null when the read
      fails, after it is answered), or `answerHead(answer)`, which
      answers it from the head as a `HeadGate`'s `HeadAnswer` is
      answered: no body byte read, `Connection: close`, a lingering close
      when `answer.linger`. `readBody` takes a `web.HeadAdmit` or null:
      the admit's `body_bytes` and `body_timeout_ms` replace the
      connection's for that request. `100 Continue` goes out only in
      `readBody`, after a declared length within the limit.
   2. Called out of turn (`nextHead` while a head waits, `readBody` or
      `answerHead` with none waiting, or either a second time), each
      gives a `web.OutOfTurn` error value with a `message` and changes
      nothing; nothing waits or hangs.
   3. The second phase may run in another task than the first: hand that
      task the connection after `nextHead` and use only its copy from
      then on (docs/l10-web.md, "The connection loop", item 4). Time
      between the phases counts towards `request_timeout_ms`, and towards
      `body_timeout_ms`, which runs from the end of the head.
   4. `web.Connection` has a field `pending`, a `web.PendingHead` or
      null: the head waiting for its second phase. It is the connection's
      own record; leave it to these methods.
2. What stays. `next` is now `nextHead`, the `head_gate`'s check, then
   `answerHead` or `readBody`, and writes the same bytes and sets the
   same `ended` as before for every request, refusal, deadline and gate
   answer (lib/web/deadline/test_next_bytes.lsc and
   test_head_gate_null.lsc pass on the code before this change and after
   it). `head_gate` still runs in `next` and only there. One thing moves:
   `next` now reads every head itself, also with `request_timeout_ms`
   null, where lsc/http read it before, so `web.ReadFailure.started` is
   always true or false, never null
   (docs/upgrading/next/lsc-web-read-failure-started-is-always-known.md).
3. What to do. Nothing. A server that must decide on a request from its
   head with capabilities a `HeadGate` can't hold (files, config, load
   state), or from another task, can call `nextHead`, decide, and then
   `readBody` or `answerHead`.
