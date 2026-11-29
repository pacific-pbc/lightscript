# web-platform-tests URL vectors

lsc/url's conformance data, run by `../wpt.lsc` when the test program gets
this directory as its argument (`lsc run --dev . -- wpt` from
`lib/url/tests`; tests/lib_url.rs does it on native and node).

1. The JSON files are unmodified copies of web-platform-tests files at
   commit `c48d58747e1f211527fb695fd60548a997fae617` (Sep 19 2026), from
   https://github.com/web-platform-tests/wpt/tree/c48d58747e1f211527fb695fd60548a997fae617/url/resources:

   ```
   81e85fd3c199c08ef9c34cf651b3580eeedd080316493bfaf277a6b5ff8cf652  urltestdata.json
   644eba9d5b593df8095cfa307222f3014542ff9cc02d555f8e5660059d80470f  toascii.json
   338192b9815dbdace6c035cb1acd50cd737070cd67d6e3f620d2543f63eb0cbb  IdnaTestV2.json
   ```

   `IdnaTestV2.json` is WPT's subset of Unicode 17.0.0's IdnaTestV2.txt
   for the URL Standard's domain to ASCII. WPT moved it to Unicode 18.0.0
   on Oct 4 2026 (commit `3748c36fdf9dd77cd0b34dd6b244256b365ea60`); this
   copy stays on 17.0.0, the version of `lib/url/idnatables.lsc` and of
   `vendor/unicode`. Update the two together.
2. `LICENSE.md` is web-platform-tests' licence (3-clause BSD), which
   covers the JSON files.
3. The runner reads each file as WPT's own runners do
   (`url/url-constructor.any.js`, `url/toascii.window.js`,
   `url/IdnaTestV2.any.js`): a `urltestdata.json` case parses `input`
   against `base` and compares every field WPT compares, and a
   `toascii.json` or `IdnaTestV2.json` case parses `https://<input>/x`
   and compares its host and href, skipping an empty input. A browser
   turns a lone surrogate into U+FFFD before parsing, and a LightScript
   `String` cannot hold one, so the runner writes the two lone `\ud900`
   escapes of `IdnaTestV2.json` as `�`.
4. `lib/url/idnatables.lsc` is derived from Unicode 17.0.0 data
   (IdnaMappingTable.txt and four files of the UCD) by
   `tools/generate-idna.lsc`, whose first comment lists the sources and
   says how to regenerate it. Unicode data and derived tables are under
   Unicode License V3, as `vendor/unicode/LICENSE` gives it.
