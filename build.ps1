$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
$priorFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$env:USERPROFILE=PROFILE"
        "--remap-path-prefix=$($env:USERPROFILE.Replace('\','/'))=PROFILE"
    ) -join [char]31
    npm.cmd ci
    if ($LASTEXITCODE) {throw 'npm ci'}
    npm.cmd test
    if ($LASTEXITCODE) {throw 'Tests TypeScript'}
    npm.cmd run build
    if ($LASTEXITCODE) {throw 'Vite'}
    cargo.exe test --locked --release --manifest-path src-tauri\Cargo.toml
    if ($LASTEXITCODE) {throw 'Tests Rust'}
    npm.cmd run release -- --ci
    if ($LASTEXITCODE) {throw 'Tauri'}
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $priorFlags
    Pop-Location
}
