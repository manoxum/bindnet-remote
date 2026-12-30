Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object Windows.Forms.Form -Property @{ Text = 'Bindnet: ATENÇÃO'; ClientSize = '560,320'; StartPosition = 'CenterScreen'; TopMost = $true; FormBorderStyle = 'FixedDialog'; MaximizeBox = $false; MinimizeBox = $false }
$head = New-Object Windows.Forms.Label -Property @{ Text = $env:BINDNET_HEADLINE; Dock = 'Top'; Height = 80; BackColor = [Drawing.Color]::FromArgb(224, 27, 36); ForeColor = 'White'; Font = (New-Object Drawing.Font 'Segoe UI', 14, ([Drawing.FontStyle]::Bold)); TextAlign = 'MiddleCenter' }
$body = New-Object Windows.Forms.Label -Property @{ Text = $env:BINDNET_BODY; Location = '16,96'; Size = '528,160'; Font = (New-Object Drawing.Font 'Segoe UI', 11) }
$no = New-Object Windows.Forms.Button -Property @{ Text = 'Recusar'; Location = '424,270'; Size = '120,34'; DialogResult = 'Cancel' }
$yes = New-Object Windows.Forms.Button -Property @{ Text = 'Aceitar'; Location = '296,270'; Size = '120,34'; DialogResult = 'Yes'; TabStop = $false }
$form.Controls.AddRange(@($head, $body, $no, $yes))
$form.AcceptButton = $no
$form.CancelButton = $no
$form.ActiveControl = $no
$timer = New-Object Windows.Forms.Timer -Property @{ Interval = [int]$env:BINDNET_SECONDS * 1000 }
$timer.Add_Tick({ $form.DialogResult = 'Cancel' })
$timer.Start()
if ($form.ShowDialog() -eq 'Yes') { exit 0 }
exit 1
