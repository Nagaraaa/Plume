# Contributing to Plume

Open a pull request with a short description and a test for the change. Use sample data and remove personal information from screenshots and reports. Report sensitive issues through the [security policy](SECURITY.md).

## Windows x64

Install Node.js 24, rustup with the MSVC toolchain, Visual C++ Build Tools, the Windows SDK, WebView2 and Windows PowerShell 5.1. `rust-toolchain.toml` sets the Rust version. Run these checks from the repository root.

```powershell
.\build.ps1
cargo.exe fmt --manifest-path src-tauri\Cargo.toml -- --check
cargo.exe clippy --locked --release --all-targets --manifest-path src-tauri\Cargo.toml -- -D warnings
```

## Interface tests

Use both languages and themes. The preview uses simulated apps. Run it after building the frontend.

```powershell
npm.cmd ci --prefix qa
.\qa\node_modules\.bin\playwright.cmd install chromium
node.exe qa\preview.cjs
```

Use a disposable Windows environment for real uninstalls. For changes to file or registry operations, include cancellation, denied access, shared data and recovery in the tests.
