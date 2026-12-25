# Reference machine (owner's PC)

Status: complete, 2026-11-22 (owner-reported specs; M0 T10).

**Performance budgets** (ENGINEERING §7.1) are measured on this machine. CI gates use instruction counts instead and don't depend on it.

| Item | Value |
|---|---|
| CPU | Intel Core i7-9750H @ 2.60 GHz (Coffee Lake, 6 cores / 12 threads, 45 W laptop part) |
| GPU | **hybrid**: Intel UHD Graphics 630 (integrated) + NVIDIA GeForce RTX 2070 (laptop, discrete) |
| RAM | 16 GB |
| OS | Windows 11 |
| Display | 1920 × 1080 at 100% scale (1920 × 1080 pt: the full three-column layout, UI_DESIGN §3.2) |
| LightBurn | latest release; exact version recorded at T5 |
| Laser | Atomstack A20 Pro, 20 W diode, air assist |

## Consequences
- **Thread pools:** 12 logical threads give an interactive pool of 10 (N − 2) and a background pool of 2 (ARCHITECTURE §5).
- **Laptop timing:** a laptop CPU throttles with heat and battery state. Wall-clock budgets are measured **on AC power, with the Windows "Best performance" power mode, after a warm-up run, as the median of 5 runs**. Each result is logged with the date and the git hash.
- **Two GPUs:**
  - Windows and wgpu normally pick the **integrated UHD 630** for an app that asks for low power.
  - The UHD 630 is the "integrated GPU" that the preview budget (30+ fps, coarse LOD allowed; PLAN §13.7) is checked on, which keeps the app fast on ordinary laptops.
  - The RTX 2070 is a second test target for full detail.
  - Preferences get **GPU: Auto / Power saving (integrated) / High performance (discrete)**, mapped to wgpu's power preference (UI_DESIGN §9). The Windows per-app graphics setting can still override it.
  - About and `--diag` report the adapter that was actually chosen.
- **Memory:** the default 1.5 GB cache is 9% of 16 GB, well under the 25%-of-RAM cap (ARCHITECTURE §8).

## Benchmarks (M0 T10)
| Bench | Kind | What | Result |
|---|---|---|---|
| `ll-core/benches/gate.rs` `inset_lace_100` | gungraun gate (CI, > 10% fails) | `ll_core::ops::offset` of a 260 mm layer with 100 hexagonal holes, −1 mm, tidied (until M12 the library's bare outline: 3,308,955 instructions) | the perf job of the next pull request records it |
| `ll-core/benches/budget.rs` `inset_lace_2000_holes` | criterion budget | the same with 2,000 holes | 22 ms median on the **cloud container** (25 Dec 2026; best 17 ms, where M11's `offset` took 30. Indicative only; re-measure on this machine) |
