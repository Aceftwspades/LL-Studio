# Fixtures

Every subfolder has a README naming its **source**, **owner** and **how to regenerate** it. Files stay under 1 MB. Fixtures are stored with `-text` (`.gitattributes`), so their bytes never change with the OS.

| Folder | Contents |
|---|---|
| `corpus/` | determinism corpus hashed by `cargo xtask corpus-hash` on Linux and Windows; CI compares the two |
| `golden/` | (from M1) one folder per case with `input.*` and `expected.*`. Changing an existing `expected.*` without changing its input needs a `STAGE_VERSION` bump (`cargo xtask check-stage-versions`) and a Cut output changelog line |
