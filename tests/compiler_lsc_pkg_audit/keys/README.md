# Test fixture keys: not secrets

Every private key in this folder is a throwaway Ed25519 key, made with
`ssh-keygen -t ed25519 -N ""` for these tests alone and never used for
anything else. The tests check byte-exact output (signed checkpoints,
registry entries, fingerprints), so the keys are fixed fixtures rather than
generated at test time. They sign nothing outside this repository's tests.
