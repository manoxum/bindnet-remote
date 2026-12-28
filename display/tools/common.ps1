# O que os três guiões partilham: onde estão as ferramentas e que versões servem este Windows.
# Só para quem desenvolve o controlador: nada disto vai para os computadores dos utilizadores.

$VsDir = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer"
$VsWhere = Join-Path $VsDir 'vswhere.exe'
$KitRoot = "${env:ProgramFiles(x86)}\Windows Kits\10"
# Componentes do Visual Studio. O primeiro do WDK é o das Build Tools, o segundo o do ambiente completo.
$SpectreId = 'Microsoft.VisualStudio.Component.VC.Runtimes.x86.x64.Spectre'
$WdkVsIds = @('Component.Microsoft.Windows.DriverKit.BuildTools', 'Component.Microsoft.Windows.DriverKit')
$VsParts = @(
    'Microsoft.VisualStudio.Workload.VCTools'
    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
    $SpectreId
    $WdkVsIds[0]
)

function Get-WinInfo {
    Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
}

# O Visual Studio 2026 não suporta o Windows 10: aí usa-se o 2022 com o kit 26100.
# Os tamanhos são os dos componentes, somados do manifesto oficial em 2026-12-28.
function Get-Line {
    if ([int](Get-WinInfo).CurrentBuild -ge 22000) {
        return @{ Major = 18; Year = '2026'; Kit = '28000'; VsId = 'Microsoft.VisualStudio.BuildTools'
            Size = 'cerca de 3,2 GB a descarregar e 11 GB no disco' }
    }
    return @{ Major = 17; Year = '2022'; Kit = '26100'; VsId = 'Microsoft.VisualStudio.2022.BuildTools'
        Size = 'cerca de 1,8 GB a descarregar e 6 GB no disco' }
}

# Devolve as linhas do vswhere, ou nada se o Visual Studio nunca foi instalado.
function Invoke-VsWhere([string[]]$Options) {
    if (-not (Test-Path $VsWhere)) { return }
    & $VsWhere -products * -utf8 @Options
}

# Pastas do Visual Studio da versão pedida que têm o componente.
function Get-VsPath([int]$Major, [string[]]$Ids) {
    if (-not (Test-Path $VsWhere)) { return }
    $range = "[$Major.0,$($Major + 1).0)"
    & $VsWhere -products * -utf8 -version $range -requiresAny -requires @Ids -property installationPath
}

# As Build Tools da versão pedida, mesmo que a instalação tenha ficado a meio.
function Get-BuildToolsPath([int]$Major) {
    if (-not (Test-Path $VsWhere)) { return }
    $range = "[$Major.0,$($Major + 1).0)"
    & $VsWhere -all -products Microsoft.VisualStudio.Product.BuildTools -utf8 -version $range -property installationPath |
        Select-Object -First 1
}

# Versões do kit (10.0.x.0) cuja pasta Include tem o caminho pedido.
function Get-KitVersions([string]$Marker) {
    $include = Join-Path $KitRoot 'Include'
    if (-not (Test-Path $include)) { return }
    Get-ChildItem $include -Directory |
        Where-Object { Test-Path (Join-Path $_.FullName $Marker) } |
        ForEach-Object { $_.Name }
}

# Bibliotecas Spectre x64 e compilador, vistos no disco.
function Test-Msvc([string]$VsPath) {
    Test-Path (Join-Path $VsPath 'VC\Tools\MSVC\*\bin\Hostx64\x64\cl.exe')
}

function Test-Spectre([string]$VsPath) {
    Test-Path (Join-Path $VsPath 'VC\Tools\MSVC\*\lib\spectre\x64')
}

function Test-Admin {
    $who = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    $who.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}
