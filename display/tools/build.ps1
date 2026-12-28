# Compila o controlador e mostra os erros. Não assina nem instala nada: SignMode=Off evita
# que o WDK crie certificados de ensaio neste computador.
param([ValidateSet('Release', 'Debug')][string]$Config = 'Release')
. (Join-Path $PSScriptRoot 'common.ps1')

$root = Split-Path $PSScriptRoot -Parent
$project = Join-Path $root 'bindnet-display.vcxproj'
# O Visual Studio e o kit têm de ser da mesma linha que o setup-env.ps1 instala.
$line = Get-Line
$range = "[$($line.Major).0,$($line.Major + 1).0)"
$find = @('-latest', '-version', $range, '-find', 'MSBuild\**\Bin\amd64\MSBuild.exe', '-requiresAny', '-requires') + $WdkVsIds
$msbuild = Invoke-VsWhere $find | Select-Object -First 1
$kit = @(Get-KitVersions 'um\iddcx') | Where-Object { $_ -eq "10.0.$($line.Kit).0" }
if (-not $msbuild -or -not $kit) { Write-Host 'Faltam ferramentas: corra setup-env.ps1.'; exit 1 }

$log = Join-Path $env:TEMP 'bn-build.log'
$errors = Join-Path $env:TEMP 'bn-build-errors.log'
$warnings = Join-Path $env:TEMP 'bn-build-warnings.log'
Remove-Item $log, $errors, $warnings -ErrorAction SilentlyContinue

Write-Host "A compilar ($Config x64, kit $kit)..."
& $msbuild $project /nologo /m /t:Rebuild /v:quiet /noconsolelogger `
    "/p:Configuration=$Config" /p:Platform=x64 "/p:WindowsTargetPlatformVersion=$kit" /p:SignMode=Off `
    "/flp:logfile=$log;verbosity=normal;encoding=utf-8" `
    "/flp1:logfile=$errors;errorsonly;encoding=utf-8" `
    "/flp2:logfile=$warnings;warningsonly;encoding=utf-8"
$code = $LASTEXITCODE

# Caminhos curtos, para as linhas caberem no ecrã.
function Show-Lines([string]$File, [int]$Count) {
    Get-Content $File -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_.Trim() } |
        Select-Object -First $Count |
        ForEach-Object { Write-Host (($_ -replace [regex]::Escape("$root\"), '') -replace ' \[[^\]]*proj\]$', '') }
}

$total = @(Get-Content $warnings -ErrorAction SilentlyContinue | Where-Object { $_.Trim() }).Count
if ($code -eq 0) {
    Write-Host "COMPILOU. Avisos: $total"
    Get-ChildItem (Join-Path $root "x64\$Config") -Recurse -Include *.dll, *.inf, *.cat -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host " $($_.FullName.Substring($root.Length + 1))" }
} else {
    Write-Host "FALHOU (código $code). Primeiros erros:"
    Show-Lines $errors 15
    if ($total) { Write-Host "Avisos: $total (primeiros):"; Show-Lines $warnings 5 }
}
Write-Host "Registo completo: $log"
exit $code
