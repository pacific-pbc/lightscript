# x509-limbo, vendored for lsc/tls

tests/l8_tls_x509.rs runs these cases through lib/tls's certificate
checks (docs/l8-tls.md, "Certificates (part 5)") and its signature
checks (part 6).

- limbo.json: from x509-limbo [1] at commit
  519f4bcf, `limbo.json`, Apache 2.0 (LICENSE, as upstream has it).
  - Upstream's file is 41.8 MB, 9,807 cases, sha256
    56799cefd65fc9e0bdb9cb0f97fce6734533b45df3de4fc17fdc7b7b79654fca.
  - This copy holds the 213 cases whose id starts with neither
    `bettertls::` (9,572 name constraint cases from BetterTLS, about
    39 MB) nor `crl::` (22 cases on CRLs, which lsc/tls does not read).
  - It is upstream's file with those cases dropped, written by
    `json.dump(suite, f, indent=2, ensure_ascii=False)` and a newline:
    sha256 a1352a8ef7bf1209bd553cbd581cf77130c1cdf624efc331e2e2a4b146024a8f.
- LICENSE: sha256
  aac73b3148f6d1d7111dbca32099f68d26c644c6813ae1e4f05f6579aa2663fe.
- skipped.txt: the cases the test does not hold to limbo's expected
  result, each with a kind (scope or deviation) and a reason. It may
  only shrink. Its part6 lines, whose verdicts waited for part 6's real
  signature checks, are judged since the integration (Nov 2026): three
  agree with limbo and two are deviations.

The test checks the hashes of limbo.json and LICENSE
(`vendored_limbo_files_are_as_recorded`).

## The whole upstream file

`whole_upstream_limbo` is ignored by default. It runs the cases of
upstream's limbo.json within this suite's scope, natively, with the same
skip list. It also leaves out unlisted cases that `out_of_scope` names;
those excluded cases are not passing results:

    LIMBO_JSON=/path/to/limbo.json \
        cargo test --test l8_tls_x509 whole_upstream_limbo -- --ignored

[1]: https://github.com/C2SP/x509-limbo
