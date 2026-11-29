---
kind: behaviour
fix: none
pr: 8825
---

# `lsc update` and `lsc pin upgrade` read the release asset from S3 first

1. What changed. For the default forge, the release binary comes from the
   release bucket first, through the aws CLI and
   the `lsc-release-reader` profile's `credential_process`, and from the
   forge when S3 misses (docs/update.md, "Release assets on S3"). The
   promoted pointer, the manifest, its signature and
   the release hash list are still read from the forge, and every
   check runs on the bytes from either place. `LSC_UPDATE_S3` (`off`, or
   a bucket name) and `LSC_UPDATE_AWS` (the aws CLI's path) are new.
2. What they see. On standard error, one line for a hit:
   ```
   lsc update: read s3://example-release-bucket/releases/lsc-1a2b3c4d/lsc-x86_64-unknown-linux-gnu from S3 (57544544 bytes); checking it as the forge's
   ```
   or, on a host with no reader profile, one loud line before the forge
   download, as before:
   ```
   lsc update: S3 MISS (no-profile) for s3://example-release-bucket/releases/lsc-1a2b3c4d/lsc-x86_64-unknown-linux-gnu: this host has no aws profile lsc-release-reader (the release reader); falling back to the forge
   ```
3. Who it hits. Scripts that read the whole standard error of `lsc update`
   or `lsc pin upgrade`. Standard output is unchanged. A forge other than
   the default reads no S3 unless `LSC_UPDATE_S3` names a bucket.
4. What to do. Nothing. `LSC_UPDATE_S3=off` reads the forge only.

## Behaviour change

Existing `lsc update` and `lsc pin upgrade` downloads now try S3 first
for the default forge and print an additional hit or miss diagnostic on
standard error. When aws is installed, lsc tries to read its config and
check the reader profile; a missing or rejected profile causes a miss
before aws runs. If preflight passes, lsc attempts to start aws; aws may
run the profile’s credential helper or fail during configuration or
helper startup. `LSC_UPDATE_S3=off`
retains forge-only downloads.

Not loud: ☑️ this is a change in what two commands do at run time and
print on standard error, not in any program's source, so no compile
error can find the scripts that depend on that output (the download team, Nov 16).
