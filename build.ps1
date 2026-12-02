param([switch]$Test)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    cargo build --locked --release --target x86_64-pc-windows-gnu
    if($LASTEXITCODE){throw 'Build failed'}
    if($Test){cargo test --locked --release --target x86_64-pc-windows-gnu
        if($LASTEXITCODE){throw 'Tests failed'}}
    [IO.Directory]::CreateDirectory("$PSScriptRoot/dist")|Out-Null
    Copy-Item 'target/x86_64-pc-windows-gnu/release/shrinker-v-native.exe' 'dist/Shrinker V by akiooo.exe' -Force
} finally {Pop-Location}
