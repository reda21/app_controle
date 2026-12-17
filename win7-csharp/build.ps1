$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$distDir = Join-Path $scriptDir "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) {
    $csc = "C:\Windows\Microsoft.NET\Framework\v4.0.30319\csc.exe"
}
if (-not (Test-Path $csc)) {
    throw "Compilateur C# (.NET Framework 4.x csc.exe) introuvable."
}

$outExe = Join-Path $distDir "AppControleWin7.exe"
$iconPath = Join-Path (Split-Path -Parent $scriptDir) "assets\app_icon.ico"

$sources = @(
    (Join-Path $scriptDir "AssemblyInfo.cs"),
    (Join-Path $scriptDir "Validator.cs"),
    (Join-Path $scriptDir "Storage.cs"),
    (Join-Path $scriptDir "Exporter.cs"),
    (Join-Path $scriptDir "ExportDialog.cs"),
    (Join-Path $scriptDir "MainForm.cs"),
    (Join-Path $scriptDir "Program.cs")
)

$argsList = @(
    "/nologo",
    "/target:winexe",
    "/platform:anycpu",
    "/optimize+",
    "/utf8output",
    "/out:$outExe",
    "/reference:System.dll",
    "/reference:System.Drawing.dll",
    "/reference:System.Windows.Forms.dll",
    "/reference:System.IO.Compression.dll",
    "/reference:System.Web.Extensions.dll"
)

if (Test-Path $iconPath) {
    $argsList += "/win32icon:$iconPath"
}

$argsList += $sources

Write-Host "Compilation de AppControleWin7.exe (.NET Framework 4.8, AnyCPU — Windows 7 32/64 bits)..."
& $csc @argsList
if ($LASTEXITCODE -ne 0) {
    throw "Échec de la compilation C# (code $LASTEXITCODE)."
}

Copy-Item -Force (Join-Path $scriptDir "App.config") (Join-Path $distDir "AppControleWin7.exe.config")

$info = Get-Item $outExe
Write-Host "Succès ! Exécutable généré : $($info.FullName) ($([Math]::Round($info.Length / 1KB, 1)) Ko)"
