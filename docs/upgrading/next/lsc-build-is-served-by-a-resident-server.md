---
kind: behaviour
fix: none
pr: 27228
---

# `lsc build` is served by a resident server on Linux, which keeps the last build for the next

1. What changed. On Linux, `lsc build` in a git checkout asks a resident
   build server, `lsc server run <name>`, to build. The server is started
   by the first build and keeps that build in memory, so the next build
   in the same checkout, working folder and environment links only the
   module the edit changed where the link patch can. After each build it gives back its
   freed blocks' pages and starts the next build on new memory
   (`mem.freshStart()`), so a served build is as fast as a fresh
   child's, and faster where it patches: on a 20-save mix of edits to the CI tool
   edits, median 20.76 s against a child's 21.45 s, p90 21.23 s against
   22.51 s (a benchmark host, Nov 26).
   - It is on by default (an earlier change shipped it off, then
     on with `LSC_SERVER=on`).
   - The server exits after 10 minutes with no build, and after 5 builds
     (`LSC_SERVER_RECYCLE_BUILDS`): each build leaves it more resident, about 1 GB for a large tool and about 2 to 3 GB for clip (1.9 GiB on a December snapshot, 2.8 GiB on clip of Dec 10). A build that arrives while the server resets after a build waits for it, up to `LSC_SERVER_RESET_WAIT_MS` (default 10000 ms; 0 builds in a child at once, as before), with at most one waiter claiming the server while concurrent arrivals build in parallel children; a build that arrives while it exits waits up to 5 s for it to go, then starts a new server, which serves it cold. 0 turns the recycle bound off.
   - A server starts only where the host's free memory (MemAvailable) is
     at least twice its expected peak (the largest a server of its name has
     reached, never under 7 GiB, so 14 GiB free), once the fewest of this
     user's idle servers that make room have exited, else the
     build runs in a child and `budget.log` says why. Where even all of
     them exiting would leave too little, none is asked to exit.
   - All of a user's servers together hold at most a quarter of the
     host's memory (`LSC_SERVER_MEMORY`, bytes, or a number with `M` or
     `G`, sets another budget), but a user's only server is never held
     to it (`serverBudgetFits`, on both paths below). A second server
     starts only where its expected peak (as above, never under 7 GiB)
     fits beside what the others hold, once the servers idle longest
     have exited, each within 5 s; none is asked where the busy servers
     alone leave too little room. Past it after a build, the others idle
     longest exit until it fits, and this server exits where that is not
     enough, unless it is the only one; where the busy servers alone
     leave too little room, it asks none and exits at once.
   - Its files (a socket, its output, `shadow.log`, `churn.log` and
     `budget.log`) are in `$XDG_RUNTIME_DIR/lsc`, else `$TMPDIR/lsc-<uid>`,
     else `/tmp/lsc-<uid>`. `lsc server status` lists the running
     servers and says why a build here would not be served.
2. Before, each `lsc build` ran in a child lsc2 that exited with the build.
3. It never starts in CI (`CI`, `JENKINS_URL`, `TF_BUILD`,
   `TEAMCITY_VERSION`), on our sandboxed PR runners, Mac CI hosts or
   reserved build-host jobs (users `pr-run` and `pr-gate`, `MAC_CI_SANDBOX`,
   `PICK_HOST`, a host with a PR-runner state folder under /etc), under `LSC_SERVER=off` (which CI's,
   the release tool's, the nightly bench's and Bazel's builds set beside
   `LSC_FIX=off`), on macOS, or for a build in no git checkout. Only `LSC_SERVER=on` or `verify`, given explicitly, starts
   one in CI or on a runner, as the server's own tests do.
4. Every 20th served build is built again in a child with no server and
   its program compared. A difference is logged in `shadow.log`, and the
   server exits. Under `LSC_SERVER=verify`, every build is checked this
   way, and a difference fails the build.
5. A build that wanted a server and builds in a child says why in one
   line on standard error ("lsc: this build is not served (...)") only
   where standard error is a terminal or `LSC_SERVER_LOG` is set and not
   `0`. A program that captures standard error through a pipe or a file
   gets it only under `LSC_SERVER_LOG`. Only the client reads
   `LSC_SERVER_LOG` and `LSC_SERVER_RESET_WAIT_MS`, so neither changes
   the server's name.

## Behaviour change

A resident `lsc` process runs for up to 10 minutes after a build on
Linux, holding the last build's memory, about 6 to 8.5 GB for a program
of a large application's size and 5 to 7 GB for the CI tool, up to about
14 GiB at a build's peak before it recycles. The default budget (a quarter of RAM)
bounds what a user's servers hold together, but never a user's only
server (`serverBudgetFits`), so one server for one program is bounded
by the free-memory check and the recycle, not by the budget. That check
needs twice the server's expected peak free when it starts: 14 GiB for
a first server, and about 28 GiB once a server has recorded that
program's 13.7 GiB peak. A second server, for another checkout, working
folder or environment, must also fit the budget beside the first. To serve
on a host with less free memory, set `LSC_SERVER=on`, which skips the
free-memory check, and
`LSC_SERVER_MEMORY` (for example `24G`), which sets the budget for
more than one server.

#### What to do

Nothing, for the speed. To turn it off for a command or a shell, set
`LSC_SERVER=off` (a value it does not take, as `0`, is refused by
name), then `lsc server stop --all` to end any running server.

A batch or CI job that sets `LSC_FIX=off` but none of the CI variables
above: set `LSC_SERVER=off` beside it, or it may start a server that
stays after the job.

Not loud: ☑️ a build served by the server writes the same program as one
built in a child, which every 20th served build checks (and each under
`LSC_SERVER=verify`), so no source changes meaning and none needs an
edit; what changes is a process that stays after the build, which
`lsc server status` shows and `LSC_SERVER=off` turns off
(the language team, Nov 26).
