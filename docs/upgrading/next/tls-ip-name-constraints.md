---
kind: behaviour
fix: none
pr: 28385
---

# TLS checks IP address name constraints

1. **What changed.** `lsc/tls` parses and enforces permitted and excluded
   iPAddress name constraints, alongside dNSName constraints. IPv4 uses
   four address bytes plus four mask bytes; IPv6 uses sixteen of each.
   Other lengths and non-prefix masks fail certificate parsing. An
   iPAddress SAN that is not 4 or 16 bytes now fails certificate parsing
   in every chain, constrained or not.
2. **What you see.** A DNS-only chain can now pass through a CA that
   excludes all IP addresses. Every IP SAN below a constrained CA must
   meet its permitted IP subtrees, when present, and no excluded subtree,
   even when connecting by a DNS hostname. Self-issued intermediates
   retain RFC 5280's exemption; the leaf does not.
3. **Who is affected.** TLS users whose CA chains constrain IP addresses,
   or whose peers send a certificate with an iPAddress SAN of other than
   4 or 16 bytes.
   IP peer-hostname verification is not added. Constraints on URI, email,
   directoryName and other unsupported forms still refuse the chain.
4. **What to do.** No source migration is needed. If an IP SAN violates a
   CA constraint, obtain a certificate and chain that meet the constraint;
   do not remove verification.

## Behaviour change

DNS-only certificate paths through IP-constrained CAs can succeed where
previous releases refused every path. Paths containing IP SANs are checked
against every applicable ancestor's IP constraints. A certificate whose
iPAddress SAN is not 4 or 16 bytes is now refused as malformed (42) in
every chain.

Not loud: the constraints and SANs come from peer certificates at runtime,
so a compile error cannot identify affected callers. ☑️ The language lead's
Nov 26, 2026 TLS follow-up explicitly requests this RFC 5280 behaviour;
this entry records the runtime change without adding a source migration.
