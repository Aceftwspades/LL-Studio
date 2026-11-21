# Reference machine (owner's PC)

Status: partial, 2026-11-21 (round 16). Completed in M0 T10.

**Performance budgets** (ENGINEERING §7.1) are measured on this machine. CI gates use instruction counts instead and don't depend on it.

| Item | Value |
|---|---|
| CPU | Intel Core i7-9750H @ 2.60 GHz (Coffee Lake, 6 cores / 12 threads, 45 W laptop part) |
| GPU | **hybrid**: Intel UHD Graphics 630 (integrated) + NVIDIA GeForce RTX 2070 (laptop, discrete) |
| RAM | _to record (T10)_ |
| OS | _to record (T10)_ Windows edition and version |
| Display | _to record (T10)_ resolution and Windows scale % |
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
- **Memory:** the default cache budget (1.5 GB, ARCHITECTURE §8) is checked against the installed RAM once it's recorded.

## Benchmarks (M0 T10)
| Bench | Kind | What | Result |
|---|---|---|---|
| `ll-core/benches/gate.rs` `inset_lace_100` | gungraun gate (CI, > 10% fails) | integer inset of a 260 mm layer with 100 hexagonal holes | 3,308,955 instructions (Linux, valgrind; cloud container) |
| `ll-core/benches/budget.rs` `inset_lace_2000_holes` | criterion budget | the same with 2,000 holes | 9.1 ms median on the **cloud container** (indicative only; re-measure on this machine at M1 exit) |

## Collecting the rest
Run this in PowerShell and paste the output:

```
Get-CimInstance Win32_ComputerSystem | Select @{n="RAM_GB";e={[math]::Round($_.TotalPhysicalMemory/1GB)}}; Get-CimInstance Win32_OperatingSystem | Select Caption,Version
```

Then add the display resolution and the "Scale" value from Settings → Display.
