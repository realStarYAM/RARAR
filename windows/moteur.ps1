# Compile le moteur Rust pour l'app Windows. Appelé par RARAR.csproj.
param([Parameter(Mandatory)][string]$Cible)
$ErrorActionPreference = 'Stop'
$cargo = "$env:USERPROFILE\.cargo\bin"
if (Test-Path "$cargo\cargo.exe") { $env:Path = "$cargo;$env:Path" }
# `remap-path-prefix` évite d'inscrire le nom de l'utilisateur du PC dans l'app distribuée. Cette
# variable remplace les options de engine/.cargo/config.toml : `crt-static` est donc répété ici.
$depot = Split-Path $PSScriptRoot
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=/build",
    "--remap-path-prefix=$depot=/rarar") -join [char]0x1f
Push-Location "$depot\engine"
cargo build --release --locked -p rarar-ffi -p rarar-shell -p rarar-cli --target $Cible
$code = $LASTEXITCODE; Pop-Location
exit $code
