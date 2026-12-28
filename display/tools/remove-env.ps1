# Retira só o que o setup-env.ps1 pôs (chamado por "setup-env.ps1 -Uninstall").
# O que já cá estava fica; o instalador do Visual Studio e o WebView2 também ficam.
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not (Test-Admin)) { Write-Host 'Abra o PowerShell como administrador e repita.'; exit 1 }
$stateFile = Join-Path $env:ProgramData 'BindnetDev\setup-state.txt'
# Só se aceitam estas formas; qualquer outra linha do ficheiro é ignorada.
$known = '^(sdk|wdk):(26100|28000)$|^vsnew:(17|18)$|^vsadd:(17|18):[A-Za-z0-9._]+$'
$entries = @(Get-Content $stateFile -ErrorAction SilentlyContinue | Where-Object { $_ -match $known } | Sort-Object -Unique)
if (-not $entries) { Write-Host 'Este guião não tem nada registado para retirar.'; exit 0 }

Write-Host 'Vai retirar-se:'
$entries | ForEach-Object { Write-Host " - $_" }
if ((Read-Host 'Feche tudo (pode pedir reinício). Desinstalar? (escreva SIM)') -ne 'SIM') { Write-Host 'Nada foi feito.'; exit 0 }

# Primeiro o WDK, depois o SDK e por fim o Visual Studio.
$order = @{ wdk = 0; sdk = 1; vsadd = 2; vsnew = 3 }
$left = New-Object System.Collections.Generic.List[string]
foreach ($entry in ($entries | Sort-Object { $order[($_ -split ':')[0]] })) {
    $type, $version, $id = $entry -split ':'
    Write-Host "A retirar $entry..."
    if ($type -eq 'sdk' -or $type -eq 'wdk') {
        $name = $type.ToUpper()
        $marker = @{ sdk = 'um\windows.h'; wdk = 'um\iddcx' }[$type]
        if (@(Get-KitVersions $marker) -notcontains "10.0.$version.0") { continue }
        & winget uninstall -e --id "Microsoft.Windows$name.10.0.$version" --silent
        if ($LASTEXITCODE -ne 0) { $left.Add($entry) }
        continue
    }
    $path = Get-BuildToolsPath ([int]$version)
    if (-not $path) { continue }
    if ($type -eq 'vsnew') { $options = @('uninstall', '--installPath', "`"$path`"") }
    elseif ($VsParts -contains $id) { $options = @('modify', '--installPath', "`"$path`"", '--remove', $id) }
    else { continue }
    $options += @('--quiet', '--norestart')
    $done = Start-Process (Join-Path $VsDir 'setup.exe') -ArgumentList $options -Wait -PassThru
    if ($done.ExitCode -ne 0 -and $done.ExitCode -ne 3010) { $left.Add($entry) }
}

# O que falhou fica registado, para se poder repetir.
if ($left.Count) {
    $left | Set-Content $stateFile
    Write-Host "Ficou por retirar: $($left -join ', '). Reinicie e repita."
    exit 1
}
Remove-Item $stateFile
Write-Host 'Retirado. Reinicie o computador.'
