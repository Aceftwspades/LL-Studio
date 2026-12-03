# Fixtures

Every subfolder has a README naming its **source**, **owner** and **how to regenerate** it. Files stay under 1 MB. Fixtures are stored with `-text` (`.gitattributes`), so their bytes never change with the OS.

| Folder | Contents |
|---|---|
| `corpus/` | determinism corpus hashed by `cargo xtask corpus-hash` on Linux and Windows; CI compares the two |
| `golden/` | (from M1) one folder per case with `input.*` and `expected.*`. Changing an existing `expected.*` without changing its input needs a `STAGE_VERSION` bump (`cargo xtask check-stage-versions`) and a Cut output changelog line |
| `offset/` | inputs that once tripped the offset library, which `ll-core`'s tests replay (see its README) |

## audio/

`memo.m4a` (AAC, 32 kb/s), `memo.opus` (Opus in Ogg, 24 kb/s) and `memo.mp3` (32 kb/s): the same 10 s, 48 kHz mono test tone, made with ffmpeg:

```
ffmpeg -f lavfi -i "aevalsrc=exprs=0.8*abs(sin(2*PI*1.25*t))*sin(2*PI*220*t)*between(t\,0.5\,9):s=48000:d=10" -ac 1 -c:a pcm_s16le tone.wav
ffmpeg -i tone.wav -c:a aac -b:a 32k memo.m4a
ffmpeg -i tone.wav -c:a libopus -b:a 24k memo.opus
ffmpeg -i tone.wav -c:a libmp3lame -b:a 32k memo.mp3
```

A 220 Hz tone pulsing 2.5 times a second, like syllables, silent before 0.5 s and after 9 s. `ll-io`'s audio tests check each decode's loudness against the formula.
