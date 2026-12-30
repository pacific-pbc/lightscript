# Wide-table grouped-query benchmark

`main.lsc` builds 20,000 synthetic rows in memory, with two or 38 columns,
and times seven grouped count/min/max queries. Run the four combinations
of `narrow|wide` and `indexed|sort` in fresh processes. Build from the repo
root with `lsc build bench/sqlite-group/main.lsc`; the package manifest
resolves the local engine, rather than a globally installed library.

`heap_growth` is allocator growth across queries, not peak live heap.
`rss_peak` is process high-water RSS including setup, not that same quantity.
Use one compiler, one host and interleaved fresh processes for comparisons;
keep noisy and adverse results as well as improvements.

`disk/main.lsc` accepts a synthetic SQLite fixture path, followed by `sort`,
`cover`, `noncover`, `noncover-sort` or `noncover-auto`. Its `docs` table has
38 columns: `host TEXT`, `at INTEGER`, and `p0` through `p35` as TEXT.
Use 168,000 rows across 64 hosts, roughly 1.5 KiB of JSON in `p0` per row,
and indexes `docs_cover(host,at)` and `docs_host(host)`. Create the fixture
outside the measured process. Build with `--memory 256_mib` for a finite
runtime-heap acceptance check; this is not a total RSS limit or an
application-specific additional-heap measurement. The program prints
plans, validates group counts, and times queries separately from setup.
`noncover` forces the host-only index and aggregates `at`, requiring table
lookups. `noncover-sort` forces a table scan; `noncover-auto` leaves access
choice to the planner, which may pick the covering index. Compare these
in fresh processes with the same larger heap budget on both engines.

Neither finite-heap completion nor a covering-index speedup implies every
plan improves. Ordered grouping can change index and join choices even
when a compact sorter remains necessary. Compare noncovering scans too.
