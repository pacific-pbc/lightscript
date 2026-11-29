# Vendored Unicode 17.0.0 data

LightScript embeds these tables into its string runtime. Compilation and
program execution need neither network access nor an installed Unicode library.

1. `runtime/unicode-tables.lsc` contains grapheme and Indic conjunct break
   properties, extended pictographic, Cased, Case_Ignorable, White_Space,
   canonical combining classes, full default case mappings, canonical
   decompositions, and composition pairs, as LightScript tables that the
   strings runtime unit reads and build.rs encodes for the node target.
   Since stdlib S2-07 the property ranges also hold General_Category L and
   Nd, Uppercase and Lowercase, for the character classes such as
   `c.isLetter()` (bits 19 to 22, above the combining class's 11 to 18).
   `tools/generate-unicode.lsc` extracts them from the Unicode 17.0.0
   Unicode Character Database (UCD) files (item 4). It replaced the C tool
   `tools/generate-unicode.c`, which extracted them from ICU 78.3; both
   wrote the same tables, byte for byte, before S2-07's bits, which the C
   tool never had. Hangul decomposition and
   composition use the Unicode algorithm. Until Oct 11 2026 the same data
   was the C header `vendor/unicode/tables.h`.
2. `GraphemeBreakTest-17.0.0.txt` is the unmodified Unicode conformance data,
   byte-identical to
   https://www.unicode.org/Public/17.0.0/ucd/auxiliary/GraphemeBreakTest.txt
   (checked with `cmp` on Sep 28 2026).
3. `LICENSE` is ICU 78.3's licence, including Unicode License V3 and the
   third-party notices distributed with ICU. It covers the derived data and
   the Unicode test data.
4. Regeneration is a maintainer operation. It reads seven files of the
   Unicode 17.0.0 UCD, from https://www.unicode.org/Public/17.0.0/ucd/:
   `emoji-data.txt` is in its `emoji/` folder, `GraphemeBreakProperty.txt`
   in `auxiliary/`, and the others at the top. Their sha256 values:

   ```
   2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c  UnicodeData.txt
   efc25faf19de21b92c1194c111c932e03d2a5eaf18194e33f1156e96de4c9588  SpecialCasing.txt
   24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08  DerivedCoreProperties.txt
   130dcddcaadaf071008bdfce1e7743e04fdfbc910886f017d9f9ac931d8c64dd  PropList.txt
   71fd6a206a2c0cdd41feb6b7f656aa31091db45e9cedc926985d718397f9e488  DerivedNormalizationProps.txt
   2cb2bb9455cda83e8481541ecf5b6dfda66a3bb89efa3fa7c5297eccf607b72b  emoji-data.txt
   d6b51d1d2ae5c33b451b7ed994b48f1f4dc62b2272a5831e7fd418514a6bae89  GraphemeBreakProperty.txt
   ```

   The directory holds the seven files at its top, or as an unpacked
   UCD.zip keeps them, with `emoji-data.txt` in `emoji/` and
   `GraphemeBreakProperty.txt` in `auxiliary/`. From the repository root,
   write the tables to a scratch file and compare it with the checked-in
   one. Don't redirect to `runtime/unicode-tables.lsc` itself: a redirect
   empties its file even when the extractor refuses.

   ```sh
   lsc run tools/generate-unicode.lsc -- <ucd directory> > /tmp/unicode-tables.lsc
   cmp /tmp/unicode-tables.lsc runtime/unicode-tables.lsc
   ```

   `cmp` prints nothing when the tables are unchanged. After a deliberate
   change, copy the scratch file over the checked-in one.

   The extractor checks each file's sha256 before it writes any tables,
   and refuses any other file. It writes the tables in `lsc fmt`'s layout.
   Normal Cargo builds use only the checked-in file and never run the
   extractor.
