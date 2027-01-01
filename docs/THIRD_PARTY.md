# Third-party data

JobHelm embeds two tables made from other people's work.
Both are changed from the originals, as described below.
The originals come without warranty, and their authors do not endorse JobHelm.

## Employer directory

Used for finding an employer's job board by name (`crates/sources/data/directory.tsv.gz`).

- **Credit:** Employer registry by the career-ops contributors, CC BY 4.0, https://github.com/career-ops-hq/career-ops
- **Licensor and database maker:** Santiago Fernández de Valderrama
- **License:** [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/), which also covers the database right
- **Source:** the folder `employers/boards/` at commit `05ec07d884fa93dc9d6280d7cec7d132c2729d69` (31 December 2026)
- **Changes:**
  - only active boards on Ashby, Greenhouse, Lever, SmartRecruiters, Teamtailor, and Workable are kept (25,339 of them);
  - only the service, the board's id, and the employer's name are kept;
  - hidden characters and stray quotation marks are removed from names, and letter case is settled in ids that ignore it;
  - the rows are sorted, written as one table, and compressed.

Some of those rows reached the registry from other lists, whose notices follow.
From each list only the addresses of boards were taken.

- ATS Company Directory by LastRound AI, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), https://lastroundai.com/blog/salary-transparency-study-2026
- ATS Career Page URLs by Latmay, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), https://latmay.com
- StoreSignal ATS job boards directory, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), https://github.com/storesignalhq/ats-job-boards
- open-jobs, CC0 1.0, https://github.com/elliottdehn/open-jobs
- ats-scrapers company lists, MIT License, https://github.com/kalil0321/ats-scrapers:

```
MIT License

Copyright (c) 2026 Kalil Bouzigues

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

An employer that asks the registry to remove it is marked there as retired.
Rebuild the table before each release, so that JobHelm follows.

## Places

Used for reading job locations (`crates/sources/data/places.tsv.gz`).

- **Credit:** GeoNames, https://www.geonames.org
- **License:** [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/)
- **Source:** `cities5000.zip`, `admin1CodesASCII.txt`, and `countryInfo.txt` from https://download.geonames.org/export/dump/ on 1 January 2027
- **Changes:**
  - cities with 15,000 people or more are kept, and with 5,000 or more in Australia, Canada, Germany, India, Ireland, New Zealand, the United Kingdom, and the United States;
  - former and abandoned places are left out, and so are smaller parts of cities in other countries;
  - of each city, its name, country, region, and rounded population are kept, with its Latin-script spellings in other languages when it has 50,000 people or more;
  - names are also stored without case, accents, and punctuation, and the whole is sorted and compressed.

Abbreviations such as `ON` and `NSW`, country names in other languages, the names of counties in the United Kingdom and Ireland, and areas such as "EMEA" are JobHelm's own additions, in `crates/sources/src/place/tables.rs`.

## Rebuilding the tables

The tool is an example, so it is never part of the program.
It writes the same file for the same source.

```sh
git clone --depth 1 https://github.com/career-ops-hq/career-ops /tmp/career-ops
cargo run --release -p jobhelm-sources --example build_data -- directory /tmp/career-ops/employers

mkdir -p /tmp/geonames && cd /tmp/geonames
curl -O https://download.geonames.org/export/dump/cities5000.zip && unzip cities5000.zip
curl -O https://download.geonames.org/export/dump/admin1CodesASCII.txt
curl -O https://download.geonames.org/export/dump/countryInfo.txt
cd - && cargo run --release -p jobhelm-sources --example build_data -- places /tmp/geonames
```

Afterwards update the commit, date, and count above, and run the tests.
