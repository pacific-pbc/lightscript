# P5: witnesses, log-key rotation, and reproducible builds

The design is the witness and log-key rotation decisions and the plan's P5
in the packages design (the lock file and the registry).
Status: plan approved by the maintainers and a reviewer, with their conditions folded in; P5a and P5b built; P5c fork reports and the stale-witness alert built.

## Takeaways

1. A witness cosigns each checkpoint after it checks that the checkpoint
   extends the last one it cosigned, so a log cannot show two histories to
   two clients without a signed proof of it.
2. `lsc` pins witness keys and a quorum per registry, beside the log key: a
   checkpoint counts only when the log and at least the quorum of pinned
   witnesses signed it.
3. A log-key rotation entry, signed by the old key, lets a client that
   predates a key change follow it. a reviewer asked for it before
   the registry's first outside user.
4. `lsc pkg report-fork` prints the two signed checkpoints that prove a
   fork, for the operator and the witnesses.
5. Reproducible builds: a CI job builds each `lsc` release twice, on two
   runners, and compares the bytes.

## Witnesses (built in P5a)

1. `lsc pkg witness --sign <witness key> --log-key <log.pub> --state <dir>
   [--first] --out <file> <registry>`:
   1. The log key is given pinned, never taken from the log.
   2. It reads the log's signed checkpoint and verifies it with that key,
      then reads the log's hashes and checks that the checkpoint extends the
      last one this witness cosigned (P3a's `extends`).
   3. With no last checkpoint in `<state>`, it refuses unless `--first` is
      given, so a witness whose state was lost never cosigns a forked
      history on first use (the maintainers). `--first` is for a new
      witness only, never to recover a lost state.
   4. It signs a cosignature statement in the namespace
      `lightscript-witness`: `lightscript-cosignature v1`, the witness's
      fingerprint, the witness's Unix time, and the checkpoint's lines
      (the maintainers' freshness condition). It writes the file to
      `--out` and records the checkpoint in `<state>`.
   5. A checkpoint that does not extend the last one is a fork: the witness
      refuses, keeps both checkpoints in `<state>/fork`, and exits non-zero.
2. The operator publishes each cosignature at `log/witness/<name>`, where
   the name is the first 32 hex digits of the SHA-256 of the witness's
   fingerprint. A publish runs the witnesses, then pushes the checkpoint
   and every cosignature in one `pages` push, so a client never reads a new
   checkpoint beside an old cosignature (the maintainers' race note).
3. Format departure from C2SP tlog-witness: SSHSIG, not a signed-note
   cosignature, as the log's own checkpoint does (both reviewers accept it
   for now). The format sits behind `witness::statement`, `parse` and
   `verify` alone, so signed notes can join it later instead of replacing
   it.

## Which witnesses count

1. A witness counts toward the quorum only on a machine outside the log
   key's trust domain (both reviewers). The Mac mini holds the log key, and
   every agent session there runs as one user, so a witness there proves nothing
   against a stolen log key; it may run for monitoring only.
2. The infrastructure lead (Sep 28 2026): no Pacific machine is both independent
   and always on. The worker box and the cloud instances are run from the
   mini; the operator's laptop is independent but sleeps.
3. So `pkg.lightscript.org` starts with no pinned witness and quorum 0: its
   checkpoints are not witnessed, and a stolen log key can fork them. The
   laptop can join as the counted witness (quorum 1 of 1), in P5c.
4. The quorum is strict: a publish waits until the counted witnesses
   cosign, and fails if they cannot. That is the price of the quorum, and
   the right default.
5. Binding the laptop's key to the laptop needs no person
   (Oct 3 2026). The earlier plan had a person confirm
   the key's fingerprint on the laptop once. Instead:
   1. The agent session on the laptop reads the fingerprint there. No
      session on the Mac mini reaches it over ssh to read it, or "two
      machines" would mean one controller.
   2. the reviewer reads the pinned witness key from GitHub's
      `main` (`gh api .../contents/<path>?ref=main`), and records the
      commit sha with the fingerprint.
   3. The witness counts only if the two readings match. Both are logged.
   4. The laptop checks the pin itself: its agent session fetches the pinned key
      from GitHub over its own network, and compares it with the key it
      holds. It does this at setup, at every wake before the laptop signs
      anything, and then daily while it is awake, and logs each result on
      the laptop. A mismatch mails the reviewer and the COO, and the
      laptop stops signing.
   5. Why the daily check does the real work: the two session reports meet
      through internal mail, whose signatures are same-user and soft. So a
      compromised Mac mini session could swap the pinned key through a PR,
      then forge the laptop's report. It cannot fake the laptop's own view
      of GitHub.
   6. The remaining risk: a swapped key can live until the laptop's next
      check. That is up to a day while the laptop is in use, and as long as
      it stays closed otherwise.
   7. The laptop is often asleep and off the tailnet (the infrastructure lead,
      Oct 3 2026). Setup and the first check run when it is next opened, so
      the witness's start date follows that.

## The client (built in P5a)

1. `trust_root::Root` gains `witnesses` (key lines), `quorum` and `max_age`
   (seconds; 7 days for `pkg.lightscript.org`).
2. For a pinned registry with a quorum, `verify_release` reads
   `log/witness/<name>` for each pinned witness and counts the ones that
   parse, name that witness, verify, cosign exactly the log's checkpoint,
   and are no older than `max_age`. Fewer than the quorum is an error that
   names each missing or failing witness.
3. The P3 rule still holds: a client never accepts a checkpoint that does
   not extend the last one it verified.
4. A registry pinned with quorum 0 behaves as in P3c.
5. From the maintainers' review (built in P5b): a cosignature
   dated more than 300 seconds in the future is refused, since it would
   read as fresh for longer than `max_age`; a witness pinned twice counts
   once; and `lsc pkg witness` holds `<state>/lock`, so two runs of one
   witness never overlap.

## Log-key rotation (built in P5b)

1. A `lightscript-log-key v1` entry: `origin`, `after` (the previous
   log-key entry, or the start), the new key; signed by the old key and by
   the new key (proof of possession, as a key owner's updates), in its own
   namespace, `lightscript-log-key`, so it can never be read as a
   checkpoint signature.
2. A checkpoint after the entry is signed by the new key. A client that
   pinned the old key follows the chain of entries, only inside a
   checkpoint that meets the quorum; the witnesses cosign the rotation like
   any entry, so it cannot be shown to one client only.
3. What it does not do: a thief who holds the old key can also sign a
   rotation to their own key, and old clients follow it. The entry is for a
   planned rotation. A stolen key still needs a new `lsc` release that pins
   a new key and drops the old one; with quorum 0, a stolen old key can
   rotate to any key.

4. `lsc pkg registry rotate-key <reg> --log-key <old> --new-key <new>`
   writes the entry, signs the checkpoint that holds it with the new key,
   and sets `log/key.pub` to the new key; the old key no longer writes.
   The client reads the log against the checkpoint's root, follows each
   rotation from its pinned key, and verifies the checkpoint with the key
   the chain ends at; a witness does the same. A rotation that is not
   signed by the key it replaces and by the new key, or that does not
   follow the rotation before it, is log misbehavior.
5. From the maintainers' review:
   1. For a compiled root, the served `key.pub` is only a hint: the client
      starts from the compiled key and follows the rotations, so a shipped
      `lsc` keeps trusting its registry after a rotation.
   2. A client that pinned a later key, such as a first-use client after
      two rotations, starts after the rotation that installed that key.
   3. The writer takes the current key from the newest rotation, not from
      `key.pub`, and repairs a `key.pub` that a crash left behind, so the
      retired key never writes again.
   4. The planned-rotation rule: after a rotation, the old key still
      convinces a fresh client pinned to it, through a fork before the
      rotation. So every rotation also ships an `lsc` that pins the new
      key.
   5. The witness's `<state>/lock` is the registry's write lock: it names
      the holder's pid and start time, and a lock left by a killed run says
      so, so an operator can remove it.

## Fork reports (built in P5c)

1. `lsc pkg report-fork` prints both checkpoints and both signatures
   exactly as received, so anyone can verify them without `lsc`.
2. The witness keeps what it received. Each cosign writes
   `<state>/received`: the key that verified the checkpoint, then the
   `log/checkpoint` file byte for byte. A checkpoint file must be in its
   one canonical form, so the quoted bytes are the signed bytes.
3. On a checkpoint that does not extend the last one, the witness writes a
   `lightscript-fork-report v1` to `<state>/fork`, or to `fork.2`, `fork.3`
   and so on. A later run never replaces the first report, which is the
   evidence (the maintainers). The report holds:
   1. both signed checkpoints as received, each with the key that verified
      it (after a rotation the two keys differ);
   2. if the new checkpoint is larger, the new log's leaf hashes.
4. What a report proves:
   1. Two checkpoints of one size with two roots: a fork, by the two
      signatures alone.
   2. A larger new checkpoint: its leaves give its root, and the first
      `old.size` leaves give a root other than the old one. That is a fork.
   3. A smaller new checkpoint: a rollback. The witness refuses it, but it
      proves nothing, since an old checkpoint can be replayed.
   4. A state from before P5c kept no signature, so its report is not a
      proof.
5. `lsc pkg report-fork [--log-key <pub>]... <report>` checks the report
   and prints it to stdout exactly as stored. It prints on stderr what the
   report proves, and the `ssh-keygen -Y verify` steps to check it by hand.
   It exits 0 only for a proven fork.
6. A key named inside the report proves nothing, since anyone can sign two
   checkpoints with a key of their own (both reviewers). Each
   checkpoint must be signed by a key from outside the report: the key that
   `lsc` compiles in for the report's origin, or one given with
   `--log-key`. The report does not carry the log's rotation entries, so a
   key the log rotated to must be given with `--log-key`.
7. The same fork seen again reuses its report instead of writing a new
   `fork.N`. A new report is linked into place only if its name is free, so
   no run can overwrite one (the maintainers).
8. Size: each leaf is 32 bytes, so a 10,000-entry log gives a 320 KB
   report. If reports grow past a few MB, an RFC 6962 consistency proof
   replaces the leaves (the maintainers).
9. The client keeps what it received too (the maintainers): each
   newer verified checkpoint goes to `received` in the registry's cache
   directory, in the witness's format (the verifying key, then the file's
   bytes), beside `checkpoint`. Many clients and few witnesses means a
   client is the most likely one to see a fork. There is no client report
   command yet.
10. Later, if needed: the rotation entries from the pinned key to each
    checkpoint's key, carried in the report, so a rotated key needs no
    `--log-key` (both reviewers: once a counted witness exists).

## The stale-witness alert (built in P5c)

1. `lsc pkg witness-status [--witness <pub>]... [--max-age <seconds>]
   <registry>` prints one line per witness: its fingerprint, then `ok` with
   the size and age of its cosignature, or `STALE` and the reason.
2. By default it checks the witnesses that `lsc` pins for the registry, and
   a maximum age of one day (a reviewer).
3. It exits 1 if any witness has no cosignature, fails to verify, did not
   cosign the current checkpoint, or is too old. With no witness it exits
   2, since a check of nothing reads as healthy (the maintainers).
   `pkg.lightscript.org` pins no witness yet, so it exits 2 today.
4. The operator runs it on a schedule as the alert. That job starts with
   the counted witness, before its key is pinned.

## Reproducible builds (P5d)

1. A CI job, on each tag: build `lsc` on two runners and compare the
   binaries' SHA-256. A difference fails the job and uploads both binaries
   for `diffoscope`.
2. The job pins the toolchain and sets `SOURCE_DATE_EPOCH` and
   `--remap-path-prefix`, or the two builds differ on paths and times
   (both reviewers). Two runners of one image prove less than two
   environments; a second environment, such as the Mac mini, comes later.
3. The workflow change goes through the guarded review, as an earlier change did.

## Order

1. P5a: the witness command, the cosignature files, the client quorum. Tested
   with `file://` registries and two local witness keys.
2. P5b: log-key rotation.
3. P5c: `report-fork`, and the second machine running a witness (with
   the infrastructure lead).
4. P5d: the reproducible-build CI job.
