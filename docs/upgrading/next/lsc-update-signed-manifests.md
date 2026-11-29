---
kind: new
fix: none
pr: 2480
---

# `lsc update` and `lsc pin upgrade` check a release's signature; an lsc built before the keys warns on an unsigned release

1. What changed. This entry describes an lsc built before the release
   keys went into lsc (on main since Nov 15): a keyless lsc. An lsc
   built since requires a signature and refuses a release without one:
   docs/upgrading/next/lsc-update-requires-a-signed-release.md.
   `lsc update` and `lsc pin upgrade` read
   the release's `<tag>.json.sig` file beside the release manifest
   on main and check it against the release keys built into lsc
   (`compiler/lsc2/release-keys`; docs/update.md, "Signed manifests"). In a
   keyless lsc that list is empty, so each update prints a warning on
   standard error and installs as before, and `lsc update --check`
   prints a `signature:` line. `LSC_UPDATE_RELEASE_KEYS` names a file of
   keys to trust instead, for a forge other than the default only.
2. What they see, with a keyless lsc and an unsigned release:
   ```
   warning: release lsc-a1a1a1a1 is not signed: main has no signature file for it, so lsc trusts it on the forge's access control alone (docs/update.md, "Signed manifests")
   ```
3. Who it hits. Anyone who runs `lsc update`, `lsc update --auto` or
   `lsc pin upgrade` with a keyless lsc: the warning only. A keyless lsc
   refuses nothing for want of a signature; an lsc that carries the keys
   does (the entry named above).
4. What to do. Nothing for a keyless lsc. Releases are signed since
   Nov 15 (lsc-3aaddfbd, sequence 1), and an lsc that carries the keys
   needs `/usr/bin/ssh-keygen` to check a signature (Ubuntu: `apt
   install openssh-client`).
