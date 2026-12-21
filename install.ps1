# Instalira (ili ažurira) Dvopanel na Windows-u, za trenutnog korisnika, bez administratorskih prava.
#   PowerShell:  irm https://raw.githubusercontent.com/laza80/dvopanel/main/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$repo = 'laza80/dvopanel'
$dir  = Join-Path $env:LOCALAPPDATA 'Programs\Dvopanel'
$exe  = Join-Path $dir 'dvopanel.exe'
$url  = "https://github.com/$repo/releases/latest/download/dvopanel-x86_64-windows.exe"

New-Item -ItemType Directory -Force -Path $dir | Out-Null
Write-Host 'Downloading the latest Dvopanel...'
$tmp = Join-Path $dir 'dvopanel.download'
Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing

# provera SHA-256
$sum = (Invoke-WebRequest -Uri "$url.sha256" -UseBasicParsing).Content
if ($sum -is [byte[]]) { $sum = [System.Text.Encoding]::ASCII.GetString($sum) }
$expected = ($sum.Trim() -split '\s+')[0].ToLower()
$actual = (Get-FileHash -Algorithm SHA256 -Path $tmp).Hash.ToLower()
if ($expected -ne $actual) {
    Remove-Item $tmp -Force
    throw 'The downloaded file is corrupt (SHA-256 mismatch).'
}

# ako je program pokrenut, stari fajl se preimenuje (Windows dozvoljava preimenovanje, ne i brisanje)
if (Test-Path $exe) {
    $old = Join-Path $dir 'dvopanel.old.exe'
    Remove-Item $old -Force -ErrorAction SilentlyContinue
    Move-Item -Force $exe $old
}
Move-Item -Force $tmp $exe

# prečica u Start meniju
$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Dvopanel.lnk'
$ws = New-Object -ComObject WScript.Shell
$s = $ws.CreateShortcut($lnk)
$s.TargetPath = $exe
$s.WorkingDirectory = $env:USERPROFILE
$s.Description = 'Dvopanel - two-panel file manager'
$s.Save()

Write-Host "Done. Dvopanel is in the Start menu ($exe)."
Write-Host 'New versions are offered by the program itself (button in the title bar).'
