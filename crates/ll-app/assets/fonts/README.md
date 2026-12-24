# The app's fonts

| File | What | From | Licence |
|---|---|---|---|
| `InterVariable.ttf` | Inter 4, variable (`opsz`, `wght`): all the app's text | [google/fonts](https://github.com/google/fonts) `ofl/inter/Inter[opsz,wght].ttf` at `ba5b6e57`, SHA-256 `29160a80…dc559031` | SIL OFL 1.1, `Inter-OFL.txt` (no reserved font name) |
| `Phosphor.ttf` | Phosphor 2 regular: the icons (`src/icon.rs`) | [phosphor-icons/web](https://github.com/phosphor-icons/web) `src/regular/Phosphor.ttf` at `3d40a3ea`, SHA-256 `06b91e02…0d173a10`, unchanged | MIT, `Phosphor-LICENSE.txt` |

**Changed in Inter:** its digits are the fixed-width ones of its own `tnum`
feature, so a value doesn't wobble as it's dragged (egui can't turn font
features on). To make it again from the original:

    python3 -I packaging/fonts/tabular_digits.py Inter.ttf InterVariable.ttf

Both licences go out with the app (`packaging/macos/bundle.sh`, `release.yml`).
