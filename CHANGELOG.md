# Changelog

## v1.1.1 — 2026-12-28

Two dependencies whose versions were withdrawn, and maintenance of the project's own tests. No change in answers, and the index format is v0.16.0's: no rebuild.

### Changed

- **`serde` 1.0.230 and `pin-project-lite` 0.2.19.** The versions v1.1.0 was built with have since been withdrawn (yanked) from crates.io.
- **`flate2` is a dev-dependency of `addok-core` again,** for tests and examples that read gzipped data. It is not compiled into the library.

## v1.1.0 — 2026-12-27

Two options for clients that need `/search`'s answers in a file: another limit, and unrounded scores. Without them, answers are byte-identical, and the index format is unchanged: no rebuild. Contributed by Cédric Roux ([#1](https://github.com/WildBenji/addok-rs/pull/1)), the first contribution to addok-rs.

### Added

- **`limit` and `round_scores` on `/search/csv` and `/batch`, `--limit` and `--round-scores` on `addok-cli batch`.** `limit`, from 1 to 100, sets the results searched for each row, addok-csv's 3 by default. `round_scores=0` writes `result_score` and `result_score_next` as search gives them, where addok-csv rounds them to two decimals.
  - **Why:** a client that compares the score with its own thresholds sees a rounded score pass a bar it does not reach: 0.746 is written 0.75. And the best result can depend on the limit, as in addok, which gathers its candidates by it. addok-server, for one, searches 2 results per row and writes scores unrounded: its clients could not get its answers from addok-rs.
  - **What they change,** on 500,794 real address queries, scores under 0.90 oversampled: rounding puts 1.19% of the rows on the other side of a 0.60 or 0.75 threshold, always upwards; 2 results instead of 3 change the best result of 0.15% of the rows.
  - **Exact:** with `limit=2`, `round_scores=0` and `min_score=0`, every one of the 500,794 rows answers the result, score and next score of `/search?limit=2&autocomplete=0`.
  - **Decisions do not move:** `min_score`, the postcode fallback and the plain number still read the rounded score, so unrounded, only the scores written change.

## v1.0.0 — 2026-12-27

Faster geocoding, a request that could hold a core for good, and output files that survive a failed write. The index format is v0.16.0's: no rebuild. Answers change in two cases only: `nearest` past 80° of latitude (under Security), and a filter's column name that holds a space (under Fixed).

### Security

- **One `/reverse` request could hold a core for good.** With `nearest`, a position close to a pole (`lat=89.5`) was searched without end, past the client leaving and SIGTERM. Past 80° of latitude, `nearest` now answers nothing. The BAN's document nearest to a pole, La Terre-Adélie at −75.6°, is still found.
- **`serde_json` 1.0.157,** past RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659. addok-rs does not use the features they concern, so it was not exposed.

### Changed

- **Geocoding is faster, the answers byte-identical.** On a 14-core Mac, `addok-cli batch` gains 21% on one core and 41 to 45% on 14 (medians of 7 interleaved rounds). There are two causes:
  - **Less copying, on every system:** a query is copied only by the cleaning rules that match it, and the labels a candidate is compared with are made without a list for each. Alone, 8 to 12% on the same Mac.
  - **mimalloc in place of the system's allocator, on macOS only.** On 14 cores, peak memory goes from 370 to 575 MB. On Linux it gained 3 to 8% for up to twice the memory, so the image keeps glibc's.
- **`/search/csv` and `/reverse/csv` read a wide file without quoted fields sooner:** 276 ms instead of 900 for 5,000 rows of 100 columns, 158 instead of 290 for 20 columns. A file with quoted fields takes as long as before.
- **Rows filtered on several values keep the large unions in cache.** Batches filtered on two postcode columns and two types take 77 µs a row instead of 154 on one thread, 10 instead of 58 on 14.
- **`addok-core` loses the functions only a comparison with addok used:** `search_traced`, `search_filtered`, `search_autocomplete`, `geohash::parse` and what they returned.

### Fixed

- **`addok-cli batch`, `reverse` and `export` keep the previous output when a write fails.** They wrote over it in place, so a full disk left it cut short. They now write beside it, then rename, as `build` does. An output that is not a file, such as `/dev/stdout`, is written directly.
- **A filter's column name may hold a space over HTTP.** `/batch`, `/reverse/batch`, `/search/csv` and `/reverse/csv` split `postcode=code postal` into two columns. **If you named two columns in one field** (`postcode=cp1 cp2`), repeat the field instead (`postcode=cp1`, `postcode=cp2`), as the guide says.
- **The test v0.17.0 describes for `export` exists:** each exported row is compared with batch's answer to its address, column by column. The release had shipped without it.

### Documentation

- **The README and the guide no longer give match rates with addok.** They came from a comparison that is no longer trusted and is not in this repository. The README now says which rules addok-rs follows, and where answers may differ.

## v0.17.0 — 2026-11-26

Every house number of an index, exported as batch answers it. No change in answers, and the index format is v0.16.0's.

### Added

- **`addok-cli export <index> <output.parquet>`** writes one row per house number of the index, sorted by `result_id`. Each row carries the result columns `addok-cli batch` writes for that number, under the same names and types, with the same values, case included: `result_id`, `result_housenumber`, `result_num`, `result_num_complement`, `result_num_complement_short`, `result_name`, `result_postcode`, `result_citycode`, `result_city`, `result_oldcitycode`, `result_oldcity`, `result_context`, `result_district`, `latitude` and `longitude`. One more column, `result_ban_id`, holds the number's `banId`, which batch does not write.
  - **Why:** for addresses that need no geocoding, but must read exactly as a geocoded address would.
  - **Exact by construction:** the export builds each row with the code batch builds its answers with, from the document search and reverse answer with. A test checks every row against batch's answer to its address, column by column. On the national index, a sample of 200,000 rows geocoded by `batch` gave the same values on every column for every row that came back as the same number (199,676).
  - **The numbers are those the index keeps,** every one search or reverse can answer: of two numbers of a street written alike (`2B`, `2bis`), the one search answers.
  - **On the BAN of 2026-11-24:** 26,079,295 rows, each id once, in 62 s on one core of an M1 Pro, a 952 MB file.

## v0.16.1 — 2026-11-24

A dependency past its advisory. No change in answers, and the index format is v0.16.0's.

### Security

- **`parquet` 60.2.0,** past RUSTSEC-2026-0595 (CVE-2026-125651): `parquet` 60.1.0 wrote a column's Bloom filter in plaintext inside an encrypted Parquet file. addok-rs never encrypts the Parquet it writes, so its files were not exposed.

## v0.16.0 — 2026-11-24

Each house number can answer its own former commune. **The index format changes: rebuild required.**

### Added

- **`addok-cli build … --numbers adresses-france.csv.gz`** reads the BAN's per-address CSV beside the NDJSON. A house-number answer then carries the number's own former commune, in `oldcitycode` and `oldcity`, wherever it differs from its street's. This applies to `/search`, `/search/csv`, `/batch`, the plain number and reverse.
  - **Why:** the NDJSON gives every number of a street the street's former commune, which is its first address's. On the BAN of 2026-11-24, that is wrong for 19,178 numbers in 3,064 streets. Where a number's position lies within a former commune's official boundary (COG 2026), that boundary is the CSV's former commune 94% of the time, and the NDJSON's 4%.
  - **Answers only.** Scores, ranking, filters, labels and every other field stay as before. On 88,811 real address queries, 27 answers change, in those two fields only.
  - **The postcode stays the street's, on purpose.** The CSV also gives each number a postcode, but compared with the postcodes businesses declare at the same addresses (SIRENE), it is right only about half the time where the two exports disagree, and wrong across whole communes. Its source has not been updated since 2023, and the State's geocoder answers the street's postcode too.
  - **The build takes longer:** about 75 s more (64 s of it reading the CSV), and 3.4 GB of memory instead of 3.0. The index grows by 0.26 MB.
  - **Without `--numbers`,** the index answers as before, as addok does.

### Changed

- **The index format is version 2.** An index built by an earlier version is refused with ``ban.addok: index format version 1; this build reads version 2; rebuild it with `addok-cli build` ``, and an earlier version refuses a new index the same way. Rebuild with `addok-cli build`.

## v0.15.0 — 2026-11-17

A faster binary, built with link-time optimization. No change in answers, and the index format is unchanged: no rebuild.

### Changed

- **Release builds use thin link-time optimization and a single codegen unit.** Geocoding on one core is 3.6% faster (median of 7 interleaved rounds on 100,000 real addresses), and 4.0% on a recheck. The server answers each request on one core, so each request gains as much; on 8 cores the gain is within run-to-run spread. Answers are byte-identical, `postcode_fallback` and `plain_number` included.
- **Building takes longer:** a first `cargo build --release` takes a few minutes, a release rebuild after a change about 45 s instead of 6, and the image's build stage about twice as long. The guide says so.

## v0.14.0 — 2026-11-17

Security and robustness: patched dependencies, a smaller image pinned by digest, and inputs that were silently mishandled now refused. The index format is unchanged: no rebuild.

### Security

- **Dependencies past their advisories:** `zstd` 0.14.4, `zstd-safe` 8.3.0, `zstd-sys` 2.1.3, `arrow` and `parquet` 60.1.0, `tokio` 1.54.1. They close RUSTSEC-2026-0391, -0398, -0403 and -0410, and the unsound warnings in `zstd-safe`, `arrow-data` (RUSTSEC-2026-0442) and `tokio` (RUSTSEC-2026-0386). The zstd chain decodes the Parquet files `/batch` and `/reverse/batch` receive.
- **The image runs on `gcr.io/distroless/cc-debian13`** instead of `debian:trixie-slim`: 14 packages instead of 78, no shell, no package manager. Against the Debian security tracker, its open CVEs drop from 67 to 32, those of the glibc and libgcc the binary needs, and none with a fix left uninstalled. It runs as distroless's `nonroot` user (uid 65532): a mounted index must be readable by others, as the usual 644 permissions allow.
- **One request could change another's filtered answers.** The cache of filter unions keyed on the values joined with `|`, so `type=locality|municipality&type=street` and `type=locality municipality street` shared an entry, for every client of the server. The key is now the values themselves.

### Changed

- **A coordinate is a finite number.** `nan` and `inf`, which Python's `float()` reads and float Parquet columns carry, were taken as positions: reverse answered an address on the Greenwich meridian at distance 0, and `/search` answered nothing. They are now refused on `/search` and `/reverse` (400) and in named position columns (400 naming the row), and leave a row without a result on `/reverse/csv` and in reverse batches, like any value that is not a number.
- **With `nearest`, `/reverse` takes a `limit` from 1 to 100,** as `/search` does. Unbounded, one request explored every ring to the radius: 240 ms and 9.3 MB in central Paris. Without `nearest`, the limit stays unchecked, as in addok.
- **A CSV row with more cells than its header is refused,** by its number, on `/batch`, `/reverse/batch`, `addok-cli batch` and `addok-cli reverse`. Its extra cells were dropped without a word, and an unquoted delimiter in an address shifted the row. An empty extra cell, from a trailing delimiter, is still read.
- **`addok-cli build` refuses a document without `lon` and `lat`,** naming its line, rather than building an index whose searches around a point would fail on it. The current BAN has none.
- **`/batch` names its answer as `/search/csv` does** (Python's `splitext`): a file named `.hidden` gives `.hidden.geocoded.parquet`.
- **The minimum Rust version is declared: 1.88.**

### Fixed

- **The server stops gracefully on SIGTERM** as well as Ctrl-C: under systemd, a supervisor or `kill`, requests in flight were cut. `docker stop` needs no special stop signal any more.
- **The built index is synced to disk before it replaces the old one,** so a power loss cannot leave a short index in its place, and the partial file is removed when the final rename fails.
- **`/batch` and `/reverse/batch` keep their phonetics cache from one request to the next,** as `/search/csv` does: 135 ms instead of 158 for a request of 1,000 addresses on one core. An uploaded file is no longer copied once more in memory.
- **The image's tests run on its own platform,** linux/amd64 and linux/arm64, before it is built. Both base images and every action of the publishing workflow are pinned, by digest and by commit.

### Documentation

- **The memory `addok-cli batch` needs:** at most 1.6 KB a row beyond the index, about 12 GB for 7.7 million rows; split a larger file.
- **Replacing a served index:** copy it beside the old one and rename it; copying over the file a server has open brings it down.
- **Determinism across systems:** a score around a point can differ in its last digit between macOS and Linux, as addok's does.

## v0.13.0 — 2026-10-12

The plain number when the BAN lacks the suffix, a third improvement, off by default. The index is unchanged: no rebuild.

### Features

- **`plain_number`** on `/search/csv` and `/batch`, `--plain-number on` on `addok-cli batch`. A query whose suffixed number the BAN lacks (`12 BIS` where the street has 12) gets the plain number rather than the street alone, at a median 20 m from the suffixed one where the street's point lies 90 m away. Only on a street of rounded score at least 0.62: below that it is mostly the wrong street. The score stays the street's, so no answer crosses a threshold because of it. On 7,680,737 real addresses it gives 40,131 street answers their number, 89% of them on the typed street, number and postcode by an approximate check. It costs about 5% of throughput. addok ignores the field: a client can send it to either engine.

## v0.12.1 — 2026-10-09

The documentation brought up to date with everything ported since v0.9.0. No change in behaviour, and no index rebuild.

### Changed

- **The guides** describe addok-rs as it now is: it answers one address at a time as well as whole files, builds its index in about 90 s, and offers `addok-cli reverse`, positions and the nearest address. The index-upgrade example shows the error an index from before v0.11.0 gives (`GeohashCells`), the migration steps cover `/reverse`, `/reverse/csv` and `nearest`, and the troubleshooting table lists the errors reverse geocoding added.
- **The distance around a position** is stated as at least a hundred metres, not 150: a geohash cell is about 150 m high but only 105 m wide in France.
- **Crate and image descriptions, the module headers, and the usage text of `addok-cli`** list reverse geocoding.
- **The Dockerfile** points to the right section of the guide.

## v0.12.0 — 2026-10-09

addok's reverse geocoding, at parity with addok 1.3.2, on every interface. With it every addok feature used for geocoding is ported: search, autocomplete, filters, search around a point and reverse. The index is unchanged: no rebuild.

### Features

- **Reverse geocoding:** the address nearest a position, as addok finds it.
  - **`GET /reverse`** is addok's endpoint, in the GeoJSON of `/search`: `lat`, `lon` (with `latitude`, `lng`, `long`, `longitude`), `limit`, the filters `type`, `citycode` and `postcode`. Each result has its `distance` in metres; a street answers as whichever of its house numbers is closest to the position, or as its own point if that is closer.
  - **`POST /reverse/csv`** is addok-csv's: each row's position is read from its `latitude` or `lat` and `longitude`, `lon`, `lng` or `long` columns, and the 15 result columns follow. A row whose position is not made of numbers stays without a result. Filters name columns here as elsewhere; addok-csv 1.1.0 fails on them. A latitude outside [-90, 90) is refused with a 400 naming its row, where addok-csv fails the whole request.
  - **`POST /reverse/batch` and `addok-cli reverse`** bring it to whole files, Parquet or CSV in and out, as `/batch` does for search: the position in addok-csv's columns or in the ones named (`lat`, `lon`; `--lat`, `--lon`), the results typed, `--filters`, `--cores`.
  - **Measured:** on 43,094 `/reverse` requests and 20 files of 1,000 rows over positions of the BAN, offset by 0 to 2 km, and random ones, every answer is identical to addok's but for addresses at exactly the same distance, which addok's sets order as they please.
- **The nearest address, asked for:** `nearest=1` (`--nearest on`) on `/reverse`, `/reverse/csv`, `/reverse/batch` and `addok-cli reverse`. addok looks no further than about 150 m around the position: past that it answers nothing, and an address just outside its cells loses to a farther one inside. `nearest` finds the nearest address within a `radius` in metres (5,000 by default, 10,000 at most). Where addok's cells hold the nearest address it gives addok's answer; elsewhere the nearest. At 1 km from an address addok answers 78% of positions and not with the nearest in 4% of them; `nearest` answers all, and was checked against a scan of all 28.5 million positions of the BAN. Near an address it answers as fast as addok's search; where none lies within the radius it explores it whole, 0.5 ms a position for 5 km.
- **`addok_core::reverse`:** `reverse` and `reverse_nearest`; `addok_core::geohash::ring`.

### Changed

- **The index size in the guides** is corrected to 1.94 GB, as of v0.11.0.

## v0.11.0 — 2026-10-09

addok's search around a point, at parity with addok 1.3.2, on every interface. **The index must be rebuilt** (`addok-cli build`): it gains the geohash sections search around a point reads.

### Features

- **Search around a point** (`lat`, `lon`), as addok does: addresses near the point rank higher, with a distance score up to 0.1 within 100 km, and the addresses right around it (about 150 m) are searched too, so that a house number alone (`12`) finds the nearest ones.
  - **`/search`** reads `lat` and `lon` as addok does, `latitude`, `lng`, `long` and `longitude` included, and answers each result's `distance` in metres and the `center`.
  - **`/search/csv`, `/batch` and `addok-cli batch`** (`--lat COL --lon COL`): two columns give each row its own position, as in addok-csv; a row with an empty cell is searched without one. One column without the other, a column the file lacks, or a value that is not a number or not a latitude is refused with a 400 naming the row, where addok-csv ignores the first two and fails the whole request on the third.
  - **Scores change scale with a position:** the distance's ceiling joins the sum the score is divided by. A confidence threshold set without a position does not hold with one.
  - **Search:** `addok_core::search::search_with` and `Options` (limit, autocomplete, filters, `Center`); `addok_core::geohash`, python-geohash's cells.
  - **Measured:** every geohash cell of addok's index holds as many documents in addok-rs's. On 90,128 requests over real addresses, half around a position near or far, every result both answers hold at the same rank is identical, distance included; the 2,131 requests where search itself diverges are all explained by the orders addok leaves to chance.
- **The index file** grows from 1.86 to 1.94 GB, built in about 90 s as before.

### Changed

- **An index built by an earlier addok-rs is refused,** with the message that says to rebuild it.
- **`addok_core::search::search_traced`** takes `Options`.
- **`/search`, `/search/csv` and `/batch` no longer refuse `lat` and `lon`.**

## v0.10.0 — 2026-10-09

addok's autocomplete, at parity with addok 1.3.2: `/search` now answers as addok's does by default.

### Features

- **Autocomplete on `/search`, on by default as in addok:** the query's last word is taken as the start of one, as someone typing sends it (`8 rue de la paix par`). `autocomplete=0` turns it off, for a complete address and the scores `/search/csv` gives; a blank value turns it on, as in addok. A client written for addok no longer needs `autocomplete=0`.
  - **Search:** `addok_core::search::search_autocomplete`, addok's `search(q, autocomplete=True)`, beside `search_filtered`. Labels are scored by the query they hold: 1 for a label that is the query, 0.9 for one that begins with it, 0.7 for one that contains it.
  - **Measured:** on 90,108 requests over real addresses, autocomplete off, on, and on addresses cut short as typed, under limits 1 to 100 and several filters, every result both answers hold at the same rank is identical. The 2,134 requests where search itself diverges somewhere are all explained by the orders addok leaves to chance, among them the order addok tries autocomplete's words of equal frequency in.
  - **Autocomplete off is unchanged:** the same answers as before on `/search/csv`, `/batch` and `addok-cli batch`, at the same throughput.

### Changed

- **`addok_core::search::search_traced`** takes the autocomplete switch.
- **`addok_core::search::Order`** gains `candidates`, the order to try autocomplete's words of equal score in.
- **`/search` no longer refuses requests without `autocomplete=0`;** `lat` and `lon` still are.

## v0.9.0 — 2026-10-09

addok's JSON `/search`, at parity with addok 1.3.2.

### Features

- **`GET /search`:** addok's JSON endpoint. One query in, its results out as addok's GeoJSON `FeatureCollection`, equal to addok's answer as JSON (its keys in another order). `limit` from 1 to 100, 5 by default; the filters `type`, `citycode` and `postcode` take values, several separated by spaces or with the parameter repeated.
  - **Parameters are read as addok's HTTP layer reads them,** quirks included, and refused with its errors: 400 for a missing `q` or a `limit` out of range, 413 for a query over 200 characters.
  - **Autocomplete must be turned off.** addok autocompletes by default, and autocomplete is not ported yet: a request without `autocomplete=0` is refused with a 400 that says so, rather than answered otherwise than addok would. `lat` and `lon`, and their aliases, are refused too.
  - **A refused request is answered at once,** without waiting for a core busy geocoding.
  - **Measured:** on 90,102 requests over real addresses, under limits 1, 5, 10, 50 and 100 and several filters, every result both answers hold at the same rank is identical, property by property. The 2,675 requests where search itself diverges, at any rank up to the 100th, are all explained by the orders addok leaves to chance.
- **`addok_core::document::Text::first`:** a field's value as addok reads it, a list's first.

### Fixed

- **`/search/csv` reads a blank `with_bom` as true,** as addok-csv does, instead of refusing it.

### Changed

- **The Docker image workflow** uses the Node 24 releases of its actions.

## v0.8.0 — 2026-10-08

addok's filters, at parity with addok 1.3.2, on every interface.

### Features

- **addok's filters:** `type`, `citycode` and `postcode`, several values of one filter meaning any of them, several filters all of them.
  - **Search:** `addok_core::search::search_filtered`, and `Filters`. Under filters, search answers as addok 1.3.2 does, quirks included: a filter scores 1 in intersections, as a Redis set does, and once set it keeps fuzzy matching from suggesting words.
  - **`type` decides the house number:** `housenumber` alone keeps only results with the query's number; other types alone leave the number aside.
  - **`/search/csv`, `/batch` and `addok-cli batch`:** a filter names a column, whose value filters each row (`-F postcode=zip_code`, `--filters postcode=zip_code`), as addok-csv means it. addok-csv 1.1.0 fails on filters with addok 1.3.2. An empty cell filters nothing; a column the file lacks is refused.
  - **The postcode fallback keeps the filters** in its second search.
  - **Measured:** 99.87% of 540,226 filtered searches on real addresses answer as addok's, score included; every other one ties or is explained by the orders addok leaves to chance. Throughput stays within 10% of unfiltered search.

### Changed

- **`addok_core::search::search_traced`** takes the filters.
- **`/search/csv` no longer refuses `type`, `citycode` and `postcode`;** `lat` and `lon` still are.

## v0.7.0 — 2026-10-08

The first public release.

### Features

- **`addok-cli build`** builds the index from the BAN's national Addok export (`adresses-addok-france.ndjson.gz`): one 1.86 GB file, in about 85 s on one core. The new index is written beside the old one, then renamed over it.
- **`addok-cli batch`** geocodes a whole Parquet or CSV file on every core, without a server: about 45,000 addresses/s on an 8-core M1 Pro, reading and writing included.
- **`addok-cli serve`** serves the index over HTTP, on port 7878 as addok does:
  - **`POST /search/csv`:** addok-csv 1.1.0's endpoint, byte for byte, with three of its defects fixed: a CSV delimiter guessed wrong, an always-empty `result_street` column, and a whole file refused for one row over 200 characters.
  - **`POST /batch`:** Parquet or CSV in, Parquet or CSV out, input columns keeping their type and results typed.
  - **`GET /health`:** the index loaded, the cores in use and the version, answered at once even under load.
  - **`X-Addok-Warning`:** a header naming the rows left without a result for a reason other than an address not found.
- **Answers as addok 1.3.2 gives them,** scores included, with addok-fr 1.1.0 and addok-france 1.2.0: identical on 99.86% of 88,811 real address queries, every other answer tied with addok's or explained by the order addok leaves to chance.
- **Deterministic ties:** score, then importance, then BAN id.
- **Two improvements, off by default:**
  - **`postcode_fallback`:** a wrong postcode no longer loses an address in a commune the query names.
  - **`result_columns`:** the house number split into `result_num`, `result_num_complement` and `result_num_complement_short`.
- **Docker image** `ghcr.io/wildbenji/addok-rs`, for linux/amd64 and linux/arm64, the index mounted from outside.

### Not yet supported

- addok's filters (`type`, `citycode`, `postcode`), refused with a 400 rather than ignored.
- Search around a point (`lat`, `lon`), reverse geocoding, the JSON `/search` endpoint and autocomplete.
