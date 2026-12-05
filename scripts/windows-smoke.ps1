# Runs against a private document and profile. SendKeys is gated on the owned foreground window.
param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class MardiqSmokeWindow {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
}
"@
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ("Mardiq-smoke-" + [guid]::NewGuid())
New-Item $testRoot -ItemType Directory | Out-Null
$env:MARDIQ_DATA_DIR = Join-Path $testRoot "profile"
$env:MARDIQ_UPDATE='off'
$file = Join-Path $testRoot "A guide.md"
$baseline = "# Guide" + [char]13 + [char]10 + [char]13 + [char]10 + "Open [orchard](./fruit.md) today." + [char]13 + [char]10
$encoding = New-Object Text.UTF8Encoding($true)
[IO.File]::WriteAllText($file, $baseline, $encoding)
$p = Start-Process $Executable -ArgumentList @('--edit','--line','3','--column','7','--',('"' + $file + '"')) -PassThru
function Key([string]$keys) {
    $p.Refresh()
    if ($p.HasExited) { throw "Mardiq exited early" }
    if ([MardiqSmokeWindow]::GetForegroundWindow() -ne $p.MainWindowHandle) {
        (New-Object -ComObject WScript.Shell).AppActivate($p.Id) | Out-Null
        Start-Sleep -Milliseconds 120
    }
    if ([MardiqSmokeWindow]::GetForegroundWindow() -ne $p.MainWindowHandle) { throw "Test window does not own keyboard focus" }
    [Windows.Forms.SendKeys]::SendWait($keys)
    Start-Sleep -Milliseconds 150
}
function ExpectFile([string]$expected) {
    for ($i=0;$i -lt 25;$i++) {
        $content=[IO.File]::ReadAllText($file)
        if ($content -ceq $expected) {
            $bytes=[IO.File]::ReadAllBytes($file)
            if ($bytes[0] -ne 239 -or $bytes[1] -ne 187 -or $bytes[2] -ne 191) { throw "UTF-8 BOM changed" }
            return
        }
        Start-Sleep -Milliseconds 80
    }
    throw "File content mismatch: $content"
}
try {
    for ($i=0;$i -lt 80;$i++){ $p.Refresh(); if ($p.MainWindowTitle -like "*Mardiq*"){break};Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 400
    Key 'X'
    Key '^s'
    ExpectFile ($baseline.Replace('orchard','Xorchard'))
    Key '^+m'
    Key '^z'
    Key '^s'
    ExpectFile $baseline
    Key '^y'
    Key '^s'
    ExpectFile ($baseline.Replace('orchard','Xorchard'))
    Key '^+m'
    Key '^b'
    Key '^s'
    ExpectFile ($baseline.Replace('orchard','**Xorchard**'))
    Key '^z'
    Key '^s'
    ExpectFile ($baseline.Replace('orchard','Xorchard'))
    Key '{F10}' 
    if (!$p.WaitForExit(5000) -or $p.ExitCode -ne 0) {throw "F10 did not close the editor"}
    Write-Output 'PASS Windows formatted link edit, UTF-8 BOM/CRLF, source switch, bold command, shared undo/redo, save, F10'
} finally {
    if (!$p.HasExited) {$p.Kill();$p.WaitForExit()}
    Remove-Item -Recurse -Force -LiteralPath $testRoot
}
