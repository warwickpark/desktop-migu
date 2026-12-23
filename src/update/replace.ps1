# The app passes absolute paths via the environment, never as script text.
$ErrorActionPreference = 'Stop'
$target = $env:MIGU_TARGET
$source = $env:MIGU_SOURCE
$folder = [IO.Path]::GetDirectoryName($source)
$backup = [IO.Path]::Combine($folder, 'previous.exe')
$parent = Get-Process -Id ([int]$env:MIGU_PARENT) -ErrorAction SilentlyContinue
if ($parent -and -not $parent.WaitForExit(60000)) { exit 1 }
$launch = New-Object System.Diagnostics.ProcessStartInfo
$launch.FileName = $target
$launch.UseShellExecute = $false
if ($env:MIGU_WINDOWED -eq '1') { $launch.Arguments = '--windowed' }
try {
    [IO.File]::Replace($source, $target, $backup)
    [void][Diagnostics.Process]::Start($launch)
} catch {
    if ([IO.File]::Exists($backup)) {
        if ([IO.File]::Exists($target)) {
            [IO.File]::Replace($backup, $target, $source)
        } else {
            [IO.File]::Move($backup, $target)
        }
    }
    [void][Diagnostics.Process]::Start($launch)
}
try {
    [IO.File]::Delete($backup)
    [IO.File]::Delete($source)
    [IO.File]::Delete([IO.Path]::Combine($folder, 'release.sig'))
    [IO.File]::Delete([IO.Path]::Combine($folder, 'allowed_signers'))
    [IO.Directory]::Delete($folder)
} catch {
    # Neither a cleanup error nor a locked file should launch the app twice.
    Write-Warning $_
}
