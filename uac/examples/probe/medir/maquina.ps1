# O que tem de ser igual nos computadores para o resultado de um valer no outro. Só lê; nada diz quem é a pessoa.
function Show-Machine {
  $windows = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
  "Windows $($windows.EditionID) $($windows.DisplayVersion) $($windows.CurrentBuild).$($windows.UBR)"
  $path = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
  $all = Get-ItemProperty "HKLM:\$path"
  foreach ($name in 'EnableLUA', 'PromptOnSecureDesktop', 'ConsentPromptBehaviorAdmin', 'TypeOfAdminApprovalMode', 'FilterAdministratorToken', 'DisableCAD', 'SoftwareSASGeneration') {
    $value = $all.$name
    "${name}: $(if ($null -eq $value) { 'sem valor' } else { $value })"
  }
  $own = (Get-ItemProperty "HKCU:\$path" -ErrorAction SilentlyContinue).DisableLockWorkstation
  "DisableLockWorkstation: $(if ($null -eq $own) { 'sem valor' } else { $own })"
  Add-Type -Namespace Bindnet -Name Metrics -MemberDefinition '[DllImport("user32.dll")] public static extern int GetSystemMetrics(int what); [DllImport("user32.dll")] public static extern uint GetDpiForSystem();'
  "sessão remota: $([Bindnet.Metrics]::GetSystemMetrics(0x1000) -ne 0); escala: $([Bindnet.Metrics]::GetDpiForSystem()) ppp"
  Add-Type -AssemblyName System.Windows.Forms
  'ecrãs: ' + (([Windows.Forms.Screen]::AllScreens | ForEach-Object { "$($_.Bounds.Width)x$($_.Bounds.Height)" }) -join ', ')
  "administrador: $([bool]((& (Join-Path ([Environment]::SystemDirectory) 'whoami.exe') /groups) -match 'S-1-5-32-544'))"
  'serviços do Bindnet: ' + ((Get-Service Bindnet* | ForEach-Object { "$($_.Name) $($_.Status)" }) -join ', ')
  "AnyDesk a correr: $(@(Get-Process AnyDesk -ErrorAction SilentlyContinue).Count)"
}
