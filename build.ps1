param([switch]$Test,[string]$FixtureDir,[string]$CompilerDir)
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
if (!$CompilerDir) { $CompilerDir=Join-Path $root 'tools/Microsoft.Net.Compilers.Toolset/tasks/net472' }
$CompilerDir=(Resolve-Path -LiteralPath $CompilerDir).Path
$fixture=if($FixtureDir){(Resolve-Path -LiteralPath $FixtureDir).Path}
Push-Location $root
try {
    $target='x86_64-pc-windows-gnu'
    $native=[IO.Directory]::CreateDirectory("$root/target/native").FullName
    dlltool -d mscoree.def -l "$native/libmscoree.a"
    if($LASTEXITCODE){throw 'CLR import library failed'}
    windres -i icon.rc -O coff -o "$native/icon.o"
    if($LASTEXITCODE){throw 'Icon build failed'}
    $env:SHRINKER_ICON_OBJECT="$native/icon.o"
    $env:LIBRARY_PATH=$native
    cargo build --release --locked --target $target
    if($LASTEXITCODE){throw 'Rust build failed'}
    $framework="$env:windir/Microsoft.NET/Framework64/v4.0.30319"
    & "$framework/MSBuild.exe" app/ShrinkerV.csproj /nologo /v:minimal /p:Configuration=Release "/p:CscToolPath=$CompilerDir" "/p:FrameworkPathOverride=$framework"
    if($LASTEXITCODE){throw 'Format adapter build failed'}
    Copy-Item "target/$target/release/shrinker-v.exe" "dist/Shrinker V by akiooo.exe" -Force
    if ($Test) {
        cargo test --release --locked --target $target
        if($LASTEXITCODE){throw 'Rust tests failed'}
        $suite=[IO.Directory]::CreateDirectory("$root/target/suite").FullName
        Copy-Item dist/ShrinkerV.Formats.dll $suite -Force
        cargo build --release --locked --features test-host --target $target
        if($LASTEXITCODE){throw 'Native test host failed'}
        Copy-Item "target/$target/release/shrinker-v.exe" "$suite/Shrinker V by akiooo.exe" -Force
        & "$CompilerDir/csc.exe" /nologo /optimize+ /unsafe /platform:x64 /target:library "/out:$suite/ShrinkerV.Tests.dll" "/r:$suite/ShrinkerV.Formats.dll" app/tests/StudioTests.cs app/tests/ReferenceCodec.cs app/tests/ReferenceLookup.cs
        if($LASTEXITCODE){throw 'Regression tests failed to compile'}
        $saved=$env:SHRINKER_V_TEST_INPUT
        try {
            if($fixture){$env:SHRINKER_V_TEST_INPUT=$fixture}
            & "$suite/Shrinker V by akiooo.exe" | Write-Output
            if($LASTEXITCODE){throw 'Regression tests failed'}
        } finally {$env:SHRINKER_V_TEST_INPUT=$saved}
    }
} finally {Pop-Location}
