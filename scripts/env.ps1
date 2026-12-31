# Dot-source for every shell/agent working in this worktree:
#   . .\scripts\env.ps1
# Worktree on C: (E: USB drive disconnected 2026-12-31). Caches under the same parent folder.
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:USERPROFILE\.cargo\bin;$env:Path"
$cache = 'C:\Users\ravip\River Pilot\.scarpa-cache'
$env:CARGO_TARGET_DIR = Join-Path $cache 'cargo-target'
$env:BLOOD_DB = Join-Path $cache 'blood-db'
$env:TEMP = Join-Path $cache 'tmp'
$env:TMP = Join-Path $cache 'tmp'
New-Item -ItemType Directory -Force $cache, $env:CARGO_TARGET_DIR, $env:BLOOD_DB, $env:TEMP | Out-Null
