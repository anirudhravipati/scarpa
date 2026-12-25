# Building and running scarpa-core

## Blood: installed and pinned

Validated with the official **Blood v0.0.23 Windows release**. Blood itself is installed on the current machine by its official, checksum-verifying, user-level installer. The binary is `%LOCALAPPDATA%\Programs\Blood\bin\blood.exe`; the installer also adds that directory to the user PATH. New terminals have it on PATH; an existing PowerShell can use:

```powershell
$env:Path = "$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
blood --version
# blood 0.0.23 (0dc457755795b591095068f248a33000b53bf955 2026-06-30)
```

To install that exact release in PowerShell, download and inspect the official pinned installer before running it:

```powershell
$installer = "$env:TEMP\blood-install-v0.0.23.ps1"
Invoke-WebRequest `
  -Uri "https://raw.githubusercontent.com/anomalyco/blood/v0.0.23/tools/install/install.ps1" `
  -OutFile $installer
powershell.exe -NoProfile -ExecutionPolicy Bypass -File $installer -Version v0.0.23
```

The script validates the archive's SHA-256 against the official `manifest.json` in each release. No Rust toolchain or external Blood packages are needed by `scarpa-core`.

Official installation instructions: [Blood README](https://github.com/anomalyco/blood/tree/v0.0.23#install). Windows native prerequisites: [windows-bootstrap.md](https://github.com/anomalyco/blood/blob/v0.0.23/docs/windows-bootstrap.md).

## Native Windows prerequisites

Native builds (`blood test`, `blood build`, `blood run`) also require **clang/lld-link and the Windows/MSVC SDK import libraries**. Blood and these native prerequisites were initially absent; they are not runtime dependencies of an already-built Scarpa executable.

The official LLVM `winget` package installed LLVM 23.1.7 successfully:

```powershell
winget install --exact --id LLVM.LLVM --source winget `
  --accept-package-agreements --accept-source-agreements --silent
```

The Windows SDK `Microsoft.WindowsSDK.10.0.26100` also installed successfully. This machine has `C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0` and Microsoft Build Tools under `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools`. Set up LLVM in the active terminal after installation:

```powershell
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
```

The compiler auto-discovers standard MSVC and SDK locations. A fresh native setup should be validated with `blood test`; `blood check` alone does **not** link or execute the program.

## Commands

Run commands from the repository root:

```powershell
# Type and ownership checking of the complete package.
blood check

# Execute the nine unit/integration tests using the native test engine.
blood test

# Optional explicit lint paths.
blood lint src/model.blood src/quantities.blood src/agent.blood src/controller.blood src/main.blood tests/core_tests.blood

# Build a native CLI executable (the output directory must exist).
New-Item -ItemType Directory -Force build
blood build -o build/scarpa.exe

# Print quantities for the supplied example (the default input).
blood run -- examples/insulated-wall.scarpa.json

# Or use the built executable.
.\build\scarpa.exe help
.\build\scarpa.exe load examples\insulated-wall.scarpa.json build\building.scarpa.json
.\build\scarpa.exe run examples\insulated-wall.scarpa.json build\journal.scarpa.json build\after.scarpa.json
.\build\scarpa.exe replay build\building.scarpa.json build\journal.scarpa.json build\replayed-journal.scarpa.json build\replayed-building.scarpa.json
```

`run` executes a fixed, scripted six-tick inspection round: Sense, Move one metre on X, Wait one simulated tick, EmitMetric (the sensed opaque U-value), ModifyBoundary (add thickness to the wall insulation layer), then Sense again. Replay starts with the saved original building, not the modified one. It reconstructs the world and compares every effect, event sequence, tick and reading against the input journal. Diverging, truncated, or empty journals are rejected. Saving **replaces** the named output file; use fresh output paths for a new run.

The CLI returns `0` on success and `2` for invalid commands or argument counts, whose diagnostics go to stderr. With no command, a single argument is a building-file path (`help` is the exception). File I/O, invalid saved data, and simulation errors use Blood's standard native failure status (`1` on this machine); the contained model's `ModelError` remains typed in the library API.

## Data and numerical conventions

- Stable string IDs; schema versions `building.scarpa/v1` and `journal.scarpa/v1`.
- Positions, profile vertices, extrusion, thickness, opening width/height and sill all use integer micrometres (`_um`). 1,000,000 µm = 1 m. +Z points up.
- Materials store conductivity in W/(m·K), cost per m2 in an explicitly example-chosen cost unit, and embodied carbon per m2 in kg CO2e. The JSON field names carry those units.
- Each boundary identifies a profile edge used for its planar gross face area: `host_length × extrusion / 10^12` m2. For v0 this edge must be axis-aligned. Openings supply width, height and sill, and subtract `width × height` from that gross area. No separate derived geometry is serialized.
- Opaque planar resistance is `Rsi + Σ(thickness_m / conductivity) + Rse`, and `U = 1/R`. This is a steady-state one-dimensional envelope calculation, not thermal mass, bridge, airflow or whole-building analysis.
- Glazing resistance uses the same formula with the boundary's surface resistances. The report includes an area-weighted opaque-plus-opening transmission value; the primary opaque U-value remains explicit.
- Layer volumes use their corresponding opaque or opening area. Cost/carbon are area-normalized material inputs and include no waste factor or currency conversion.
- The example has gross area `15.0 m2`, opening area `2.1 m2`, opaque area `12.9 m2`, opaque resistance approximately `4.635584415584416 m2.K/W`, opaque U-value approximately `0.21572253039726566 W/(m2.K)`, and area-weighted U-value approximately `0.90347009 W/(m2.K)`. Its initial total cost is `520.35` example-cost units and carbon is `133.95 kg CO2e`.
- JSON floating-point values are the primitive material inputs and pure derived reports; costs are not financial-grade fixed-point accounting.

## Deliberate v0 limits

One scripted inspection behavior is implemented, with sequential ticks (no parallelism or nondeterministic sources). The inspection Sense reads the boundary's opaque U-value; arbitrary sensors, meshes/specs and general laws are future work. Geometry validation covers the rectangular example, not general polygon tessellation, intersection, opening placement or collision. `position` is the primitive's site positioning but is not transformed into a site-wide distance solver. The window's sill is persisted but not used for a cut or daylight calculation.

No viewer, mesh renderer, UI, structural kernel, daylight kernel, network service or IFC support is introduced.

## Validation status

Validated on this Windows machine with Blood v0.0.23, LLVM 23.1.7, and the Windows 10.0.26100 SDK:

- `blood check`: **ok** for the complete package.
- `blood test`: **9 executed, 9 passed, 0 failed, 0 refused** using the default native engine.
- `blood lint src/model.blood src/quantities.blood src/agent.blood src/controller.blood src/main.blood tests/core_tests.blood`: **0 findings**.
- `blood build -o build/scarpa.exe`: **ok**, producing a native CLI executable.
- Native CLI load → run → replay completed successfully. The saved journal and modified building each matched their replayed counterparts byte-for-byte.
- The example's opaque U-value changed to `0.16490341371482417 W/(m2.K)` after 50 mm of insulation was added; its area-weighted U-value became `0.8597656537434669 W/(m2.K)`.
- JSON round-trip, U-value/resistance, each layer's volume/cost/carbon, all five effects in order, repeat-run determinism, full replay, rejection of a changed Wait effect, CLI rejection status/output, unknown-command dispatch, and no-op ticks are covered by the nine tests.

The VM engine is not presented as a substitute for these tests: in v0.0.23, tests using host-backed shared state require native execution. A separate generated-project VM smoke test passed one test, but did not execute Scarpa's code. Cross-platform execution and other toolchains were not tested.
