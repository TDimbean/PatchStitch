param(
    [Parameter(Mandatory = $true)][string]$QtRoot,
    [string]$CMakeExe = 'cmake',
    [string]$SourceRoot = '',
    [string]$PortableWindowsSdkRoot = ''
)

$ErrorActionPreference = 'Stop'
$workspace = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (-not $SourceRoot) { $SourceRoot = Join-Path $workspace '.research\AwesomeBump' }
$SourceRoot = [IO.Path]::GetFullPath($SourceRoot)
if (-not $SourceRoot.StartsWith($workspace + [IO.Path]::DirectorySeparatorChar,
        [StringComparison]::OrdinalIgnoreCase)) {
    throw 'SourceRoot must be inside this workspace.'
}
$QtRoot = [IO.Path]::GetFullPath($QtRoot)
if (-not (Test-Path -LiteralPath (Join-Path $QtRoot 'bin\Qt5Core.dll'))) {
    throw 'QtRoot must point to a complete Qt 5.15.2 MSVC x64 installation.'
}

$revision = 'f9fad16e066e366636dad05cb4c53c9e0aa2d729'
if (-not (Test-Path -LiteralPath (Join-Path $SourceRoot '.git'))) {
    git clone --no-checkout https://github.com/kmkolasinski/AwesomeBump $SourceRoot
    if ($LASTEXITCODE -ne 0) { throw 'Could not clone AwesomeBump.' }
    git -C $SourceRoot checkout --detach $revision
    if ($LASTEXITCODE -ne 0) { throw 'Could not check out pinned AwesomeBump revision.' }
}
if ((git -C $SourceRoot rev-parse HEAD) -ne $revision) {
    throw 'AwesomeBump is not at the pinned revision.'
}
$qtn = Join-Path $SourceRoot 'Sources\utils\QtnProperty'
$qtnCmake = $qtn.Replace('\', '/')
$qtCmake = $QtRoot.Replace('\', '/')
if (-not (Test-Path -LiteralPath (Join-Path $qtn 'QtnPropertyUnity.cpp'))) {
    git -C $SourceRoot submodule update --init --recursive
    if ($LASTEXITCODE -ne 0) { throw 'Could not fetch the pinned QtnProperty submodule.' }
}
if (-not (Test-Path -LiteralPath (Join-Path $qtn 'QtnPropertyUnity.cpp'))) {
    throw 'QtnProperty submodule is incomplete.'
}

$patch = Join-Path $PSScriptRoot 'awesomebump-worker.patch'
git -C $SourceRoot apply --reverse --check $patch 2>$null
if ($LASTEXITCODE -ne 0) {
    git -C $SourceRoot apply --check $patch
    if ($LASTEXITCODE -ne 0) { throw 'AwesomeBump source differs from the pinned unpatched revision.' }
    git -C $SourceRoot apply $patch
    if ($LASTEXITCODE -ne 0) { throw 'Could not apply the worker patch.' }
}

$vswhere = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) { throw 'Visual Studio Build Tools are required.' }
$vsInstall = & $vswhere -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsInstall) { throw 'MSVC C++ tools were not found.' }
$vsDevCmd = Join-Path $vsInstall 'Common7\Tools\VsDevCmd.bat'
$environmentLines = & cmd.exe /d /c ('call "' + $vsDevCmd + '" -arch=x64 -host_arch=x64 >nul && set')
if ($LASTEXITCODE -ne 0) { throw 'Visual Studio environment setup failed.' }
foreach ($line in $environmentLines) {
    if ($line -match '^([^=]+)=(.*)$') {
        [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
    }
}
$env:PATH = (Join-Path $QtRoot 'bin') + ';' + $env:PATH
if ($PortableWindowsSdkRoot) {
    $PortableWindowsSdkRoot = [IO.Path]::GetFullPath($PortableWindowsSdkRoot)
    $sdkBase = Join-Path $PortableWindowsSdkRoot 'base\c'
    $sdkArch = Join-Path $PortableWindowsSdkRoot 'x64\c'
    $sdkBin = Join-Path $sdkBase 'bin\10.0.26100.0\x64'
    $sdkInclude = Join-Path $sdkBase 'Include\10.0.26100.0'
    if (-not (Test-Path -LiteralPath (Join-Path $sdkBin 'rc.exe')) -or
        -not (Test-Path -LiteralPath (Join-Path $sdkArch 'um\x64\kernel32.Lib'))) {
        throw 'PortableWindowsSdkRoot needs extracted Microsoft.Windows.SDK.CPP and CPP.x64 10.0.26100.9457 packages.'
    }
    $env:PATH = $sdkBin + ';' + $env:PATH
    $env:INCLUDE = (Join-Path $sdkInclude 'um') + ';' + (Join-Path $sdkInclude 'shared') + ';' +
        (Join-Path $sdkInclude 'ucrt') + ';' + (Join-Path $sdkInclude 'winrt') + ';' + $env:INCLUDE
    $env:LIB = (Join-Path $sdkArch 'um\x64') + ';' + (Join-Path $sdkArch 'ucrt\x64') + ';' + $env:LIB
}
$buildRoot = Join-Path $workspace '.research\helper-build'
$pegBuild = Join-Path $buildRoot 'qtnpeg'
$appBuild = Join-Path $buildRoot 'awesomebump'

& $CMakeExe -S (Join-Path $PSScriptRoot 'qtnpeg') -B $pegBuild -G 'NMake Makefiles' `
    "-DQTN_PROPERTY_SOURCE=$qtnCmake" "-DCMAKE_PREFIX_PATH=$qtCmake" '-DCMAKE_BUILD_TYPE=Release' `
    '-DCMAKE_AUTOGEN_PARALLEL=1'
if ($LASTEXITCODE -ne 0) { throw 'QtnPEG configuration failed.' }
& $CMakeExe --build $pegBuild --config Release
if ($LASTEXITCODE -ne 0) { throw 'QtnPEG build failed.' }
$pegExe = Join-Path $pegBuild 'QtnPEG.exe'
$pegCmake = $pegExe.Replace('\', '/')

$properties = Join-Path $SourceRoot 'Sources\properties'
foreach ($file in Get-ChildItem -LiteralPath $properties -Filter '*.pef' -File) {
    $generatedCpp = [IO.Path]::ChangeExtension($file.FullName, '.peg.cpp')
    $generatedHeader = [IO.Path]::ChangeExtension($file.FullName, '.peg.h')
    if ((Test-Path -LiteralPath $generatedCpp) -and (Test-Path -LiteralPath $generatedHeader) -and
        (Get-Item -LiteralPath $generatedCpp).LastWriteTimeUtc -ge $file.LastWriteTimeUtc -and
        (Get-Item -LiteralPath $generatedHeader).LastWriteTimeUtc -ge $file.LastWriteTimeUtc) {
        continue
    }
    & $pegExe $file.FullName
    if ($LASTEXITCODE -ne 0) { throw "QtnPEG failed on $($file.Name)." }
}

& $CMakeExe -S $SourceRoot -B $appBuild -G 'NMake Makefiles' `
    "-DCMAKE_PREFIX_PATH=$qtCmake" "-DQTNPEG=$pegCmake" '-DCMAKE_BUILD_TYPE=Release' `
    '-DCMAKE_AUTOGEN_PARALLEL=1' '-DRESOURCE_BASE=.'
if ($LASTEXITCODE -ne 0) { throw 'AwesomeBump configuration failed.' }
& $CMakeExe --build $appBuild --config Release
if ($LASTEXITCODE -ne 0) { throw 'AwesomeBump helper build failed.' }
$helperExe = Join-Path $appBuild 'awesomebump.exe'
foreach ($resource in @('Configs', 'Core')) {
    $target = Join-Path $appBuild $resource
    if (-not (Test-Path -LiteralPath $target)) {
        Copy-Item -LiteralPath (Join-Path $SourceRoot "Bin\$resource") -Destination $target -Recurse
    }
}
$deploy = Join-Path $QtRoot 'bin\windeployqt.exe'
if (-not (Test-Path -LiteralPath $deploy)) { throw 'Qt windeployqt.exe is missing.' }
& $deploy --release --no-translations $helperExe
if ($LASTEXITCODE -ne 0) { throw 'Qt runtime deployment failed.' }
Copy-Item -LiteralPath (Join-Path $SourceRoot 'LICENSE.txt') -Destination (Join-Path $appBuild 'AWESOMEBUMP-LICENSE.txt') -Force
Copy-Item -LiteralPath (Join-Path $qtn 'LICENSE') -Destination (Join-Path $appBuild 'QTNPROPERTY-LICENSE.txt') -Force
Write-Output "Helper: $helperExe"
Write-Output "SHA-256: $((Get-FileHash -LiteralPath $helperExe -Algorithm SHA256).Hash)"
