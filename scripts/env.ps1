# Dot-source for every shell/agent working in this worktree:
#   . .\scripts\env.ps1
# Toolchain on C:, worktree + all caches on the USB drive E:.
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:USERPROFILE\.cargo\bin;$env:Path"
$env:CARGO_TARGET_DIR = 'E:\Projects\.scarpa-cache\cargo-target'
# CARGO_HOME stays on C: for now (registry cache is read-only); target dir is on E:.
# Once the E: registry copy completes, set $env:CARGO_HOME = 'E:\Projects\.scarpa-cache\cargo-home'.
$env:TEMP = 'E:\Projects\.scarpa-cache\tmp'
$env:TMP = 'E:\Projects\.scarpa-cache\tmp'
$env:BLOOD_DB = 'E:\Projects\.scarpa-cache\blood-db'
