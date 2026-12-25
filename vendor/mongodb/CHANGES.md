# Changes to the driver

This is the official MongoDB driver, version 3.11.0 from crates.io, licensed under
the Apache License 2.0 (`LICENSE`). Cargohold changed it so that it needs no C:

- HTTPS uses the cryptography that the application installed as the default of
  `rustls`, instead of always AWS-LC.
- The parts for encrypted fields, which link the C library `libmongocrypt`, are removed.
- Files of features that are off, and tests, are removed.

`../mongodb.patch` has every changed line. `.github/scripts/vendored.sh` checks that
this folder is the release from crates.io with that patch and nothing else.
