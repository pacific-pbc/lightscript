---
kind: behaviour
fix: none
pr: 1174
---

# lsc/tls decides some certificates differently: keyUsage in DER, RSA without parameters, crossed ECDSA hashes, exact copies

## Behaviour change

lsc/tls decides some certificates differently (next release,
lsc/tls-harden, the audits of Nov 5; N49). A keyUsage with trailing 0
bits, which is not DER, is refused as malformed (42) where it was
taken: the only ones found are two Trustwave ECC roots that macOS's
/etc/ssl/cert.pem still holds, which lib/tls/distrust.lsc already
left out. A certificate signed by RSA whose algorithm leaves out its
parameters (RFC 4055) is taken where it was refused, and so is one
signed by ECDSA with the other curve's hash, P-256 with SHA-384 or
P-384 with SHA-256, as Go and OpenSSL take it; a CertificateVerify
still may not. The path search leaves out exact copies of a
certificate, so a chain whose copies spent its 100 signature checks
before a good path now verifies. No consumer imports lsc/tls (N49,
item 3).

Not loud: ☑️ which certificates verify depends on the ones a peer
sends at run time, which no program's source names, and no consumer
imports lsc/tls (N49, item 3; Nov 6).
