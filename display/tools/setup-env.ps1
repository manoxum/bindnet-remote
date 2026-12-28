# Instala o mínimo para compilar o controlador: Build Tools, SDK e WDK, pelo winget, sem janelas.
# Pode correr-se outra vez: só instala o que falta. -Uninstall retira o que este guião pôs.
# NAO mexe no Secure Boot, no TESTSIGNING, no BitLocker nem em certificados.
param([switch]$Uninstall)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not (Test-Admin)) { Write-Host 'Abra o PowerShell como administrador e repita.'; exit 1 }
if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    Write-Host 'Falta o winget: instale "App Installer" pela Microsoft Store.'; exit 1
}
# O registo do que foi posto guarda só palavras conhecidas, nunca caminhos nem comandos.
$stateDir = Join-Path $env:ProgramData 'BindnetDev'
$stateFile = Join-Path $stateDir 'setup-state.txt'
function Add-State([string]$Entry) {
    New-Item $stateDir -ItemType Directory -Force | Out-Null
    Add-Content $stateFile $Entry
}
function Confirm-Yes([string]$Question) { (Read-Host "$Question (escreva SIM)") -eq 'SIM' }
function Invoke-VsSetup([string[]]$Options) {
    $setup = Join-Path $VsDir 'setup.exe'
    $done = Start-Process $setup -ArgumentList ($Options + @('--quiet', '--norestart')) -Wait -PassThru
    Write-Host "Instalador do Visual Studio terminou com $($done.ExitCode) (3010 = reiniciar)."
}

if ($Uninstall) { & (Join-Path $PSScriptRoot 'remove-env.ps1'); exit $LASTEXITCODE }

$line = Get-Line
$major = $line.Major
$kit = "10.0.$($line.Kit).0"
$ready = @(Get-VsPath $major $WdkVsIds) | Where-Object { (Test-Msvc $_) -and (Test-Spectre $_) }
$buildTools = Get-BuildToolsPath $major
$needSdk = @(Get-KitVersions 'um\windows.h') -notcontains $kit
$needWdk = @(Get-KitVersions 'um\iddcx') -notcontains $kit

if ($ready -and -not $needSdk -and -not $needWdk) { Write-Host 'Já está tudo. Corra build.ps1.'; exit 0 }

$free = (New-Object System.IO.DriveInfo $env:SystemDrive).AvailableFreeSpace / 1GB
Write-Host ('Disco livre: {0:N0} GB. Falta instalar:' -f $free)
if (-not $ready) { Write-Host " - Build Tools $($line.Year), C++, Spectre e peça WDK: $($line.Size)" }
if ($needSdk) { Write-Host " - SDK $($line.Kit): pede 4 GB de disco; descarga não publicada pela Microsoft" }
if ($needWdk) { Write-Host " - WDK $($line.Kit): tamanho não publicado pela Microsoft (contar alguns GB)" }
if ($line.Major -eq 17) { Write-Host 'Aviso: Build Tools 2022 com WDK não está confirmado pela Microsoft.' }
if ($free -lt 20) { Write-Host 'Menos de 20 GB livres: liberte espaço primeiro.'; exit 1 }
Write-Host 'Termos: https://visualstudio.microsoft.com/license-terms/ (SDK e WDK trazem os seus).'
if (-not (Confirm-Yes 'Aceitar os termos de licença, descarregar e instalar?')) { Write-Host 'Nada foi feito.'; exit 0 }

$agree = @('-e', '--source', 'winget', '--accept-package-agreements', '--accept-source-agreements')

if (-not $ready) {
    Write-Host 'A instalar o Visual Studio; demora e não mostra janela.'
    if ($buildTools) {
        $missing = @($VsParts | Where-Object { @(Get-VsPath $major @($_)) -notcontains $buildTools })
        $options = @('modify', '--installPath', "`"$buildTools`"")
        foreach ($id in $missing) { $options += @('--add', $id) }
        Invoke-VsSetup $options
        foreach ($id in $missing) { Add-State "vsadd:${major}:$id" }
    } else {
        $override = '--quiet --wait --norestart ' + (($VsParts | ForEach-Object { "--add $_" }) -join ' ')
        & winget install --id $line.VsId @agree --override $override
        # Só se regista o que ficou mesmo cá, para a desinstalação não apagar o que é de outros.
        if (Get-BuildToolsPath $major) { Add-State "vsnew:$major" }
    }
    if (-not (@(Get-VsPath $major $WdkVsIds) | Where-Object { Test-Spectre $_ })) {
        Write-Host "O Visual Studio não ficou completo (código $LASTEXITCODE). Reinicie e repita."; exit 1
    }
}

# O SDK vai primeiro: o WDK assenta nele e os dois têm o mesmo número.
foreach ($pack in @(@{ Name = 'SDK'; Need = $needSdk; Marker = 'um\windows.h' }, @{ Name = 'WDK'; Need = $needWdk; Marker = 'um\iddcx' })) {
    if (-not $pack.Need) { continue }
    $name = $pack.Name
    Write-Host "A instalar o $name $($line.Kit)..."
    & winget install --id "Microsoft.Windows$name.10.0.$($line.Kit)" @agree --silent --custom '/norestart'
    $code = $LASTEXITCODE
    if (@(Get-KitVersions $pack.Marker) -notcontains $kit) {
        Write-Host "O $name não ficou instalado (código $code). Reinicie e repita."; exit 1
    }
    Add-State "$($name.ToLower()):$($line.Kit)"
}

Write-Host 'Feito. Reinicie o computador e corra build.ps1.'
Write-Host ''
Write-Host 'Para ENSAIAR o controlador (não para compilar), decisões suas, que este guião não toma:'
Write-Host ' - TESTSIGNING: o Windows passa a aceitar código de núcleo com qualquer assinatura;'
Write-Host '   mostra "Test Mode" e alguns jogos e bancos recusam. Voltar: bcdedit /set testsigning off.'
Write-Host ' - Secure Boot: o TESTSIGNING exige desligá-lo (na BIOS); perde-se a proteção do arranque.'
Write-Host ' - BitLocker: mudar BIOS ou arranque pode pedir a chave de recuperação. Guarde-a ANTES.'
Write-Host ' - Talvez um certificado próprio de confiança chegue sem nada disto (por confirmar).'
