# Só lê: diz o que este Windows já tem para compilar o controlador. Não pede administrador
# e não muda nada; o único ficheiro que escreve é o relatório em %TEMP%.
. (Join-Path $PSScriptRoot 'common.ps1')

$report = New-Object System.Collections.Generic.List[string]
function Add-Line([string]$Name, $Value) {
    $text = '{0,-9}: {1}' -f $Name, $Value
    $report.Add($text)
    Write-Host $text
}
function Format-Yes($Value) { if ($Value) { 'sim' } else { 'NAO' } }

$win = Get-WinInfo
$os = (Get-CimInstance Win32_OperatingSystem).Caption
Add-Line 'Windows' "$os $($win.DisplayVersion), $($win.CurrentBuild).$($win.UBR), $($win.EditionID), $env:PROCESSOR_ARCHITECTURE"

$drive = New-Object System.IO.DriveInfo $env:SystemDrive
Add-Line 'Disco' ('{0} {1:N0} GB livres de {2:N0}' -f $env:SystemDrive, ($drive.AvailableFreeSpace / 1GB), ($drive.TotalSize / 1GB))
Add-Line 'Admin' (Format-Yes (Test-Admin))

if (Get-Command winget -ErrorAction SilentlyContinue) { Add-Line 'winget' (& winget --version) }
else { Add-Line 'winget' 'NAO (instalar "App Installer" da Microsoft Store)' }

# Visual Studio e Build Tools, com as peças que o controlador pede.
$found = Invoke-VsWhere @('-all', '-format', 'json') | Out-String
$instances = if ($found.Trim()) { $found | ConvertFrom-Json }
$withWdk = Invoke-VsWhere (@('-all', '-property', 'installationPath', '-requiresAny', '-requires') + $WdkVsIds)
foreach ($vs in @($instances)) {
    if (-not $vs) { continue }
    Add-Line 'VS' "$($vs.displayName) $($vs.installationVersion)"
    $path = $vs.installationPath
    Add-Line '  peças' ('MSVC x64 {0}, Spectre {1}, WDK no VS {2}' -f
        (Format-Yes (Test-Msvc $path)), (Format-Yes (Test-Spectre $path)), (Format-Yes ($withWdk -contains $path)))
}
if (-not $instances) { Add-Line 'VS' 'nenhum' }

# SDK e WDK: as pastas dizem o número; a lista de programas diz a revisão.
$keys = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
$apps = Get-ItemProperty $keys -ErrorAction SilentlyContinue
function Get-AppVersions([string]$Pattern) {
    ($apps | Where-Object { $_.DisplayName -like $Pattern } |
        ForEach-Object { $_.DisplayName -replace '^.* - Windows ', '' } | Sort-Object -Unique) -join ', '
}
$sdk = @(Get-KitVersions 'um\windows.h') -join ', '
$wdk = @(Get-KitVersions 'km\ntddk.h') -join ', '
$iddcx = @(Get-KitVersions 'um\iddcx') -join ', '
if (-not $sdk) { $sdk = 'nenhum' }
if (-not $wdk) { $wdk = 'nenhum' }
if (-not $iddcx) { $iddcx = 'nenhum' }
Add-Line 'SDK' "$sdk [$(Get-AppVersions 'Windows Software Development Kit*')]"
Add-Line 'WDK' "$wdk [$(Get-AppVersions 'Windows Driver Kit*')]"
Add-Line 'IddCx' $iddcx

# Segurança do arranque: só o estado, lido sem administrador.
$boot = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' -ErrorAction SilentlyContinue
if ($null -eq $boot) { Add-Line 'SecBoot' 'sem UEFI ou desconhecido' }
elseif ($boot.UEFISecureBootEnabled -eq 1) { Add-Line 'SecBoot' 'ligado' }
else { Add-Line 'SecBoot' 'desligado' }

$start = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control').SystemStartOptions
if ($start -match 'TESTSIGNING') { Add-Line 'TestSign' 'ligado' } else { Add-Line 'TestSign' 'desligado' }

$states = @{ 1 = 'ligado'; 2 = 'desligado'; 3 = 'a cifrar'; 4 = 'a decifrar'; 5 = 'suspenso'; 6 = 'ligado (bloqueado)' }
$volume = (New-Object -ComObject Shell.Application).NameSpace("$env:SystemDrive\")
$code = $volume.Self.ExtendedProperty('System.Volume.BitLockerProtection')
$locker = if ($code -and $states.ContainsKey([int]$code)) { $states[[int]$code] } else { 'desconhecido' }
Add-Line 'BitLock' "$locker ($env:SystemDrive)"

$line = Get-Line
Add-Line 'A usar' "Visual Studio $($line.Year) + SDK e WDK $($line.Kit)"

$file = Join-Path $env:TEMP 'bn-check.txt'
$report | Set-Content -Path $file -Encoding UTF8
Write-Host "Gravado em $file"
