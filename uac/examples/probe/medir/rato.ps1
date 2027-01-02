# O rato que o agente injeta, com um pedido de administrador à frente, conta como mexer neste computador?
# Não precisa de administrador, não instala nada e só guarda números. Mexe o rato 1 ponto para cada lado. Não lê teclas nem imagens.
# Sem -AbrirPedido faz só o controlo de 5 s. Com ele, abre um pedido para «cmd /c exit», que não faz nada.
param([switch]$AbrirPedido, [string]$Saida = (Join-Path $PSScriptRoot 'rato.txt'))
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Rato {
  [StructLayout(LayoutKind.Sequential)] struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public MI mi; }
  [StructLayout(LayoutKind.Sequential)] struct LII { public uint size, time; }
  [StructLayout(LayoutKind.Sequential)] struct PT { public int x, y; }
  [DllImport("user32", SetLastError=true)] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32", SetLastError=true)] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32", SetLastError=true)] static extern bool GetCursorPos(out PT p);
  [DllImport("user32")] static extern bool GetLastInputInfo(ref LII i);
  [DllImport("user32", SetLastError=true)] static extern IntPtr OpenInputDesktop(uint f, bool i, uint a);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformationW(IntPtr o, int i, StringBuilder s, int n, out int need);
  [DllImport("kernel32")] static extern uint GetTickCount();
  static string Last() { var l = new LII(); l.size = 8; return GetLastInputInfo(ref l) ? l.time.ToString() : "falhou"; }
  static string Desk() { IntPtr d = OpenInputDesktop(0, false, 1); if (d == IntPtr.Zero) return "negada(" + Marshal.GetLastWin32Error() + ")";
    var s = new StringBuilder(64); int n; bool ok = GetUserObjectInformationW(d, 2, s, 128, out n); CloseDesktop(d); return ok ? s.ToString() : "?"; }
  static int turn = 1;
  // Uma linha: hora, secretária, e para cada maneira o resultado, o erro e a última entrada antes, logo depois e 40 ms depois.
  public static string Step() {
    var t = new StringBuilder(); t.Append(GetTickCount()).Append(" secretaria=").Append(Desk()); turn = -turn;
    var i = new INPUT[1]; i[0].mi.dx = turn; i[0].mi.flags = 1;
    string a = Last(); uint n = SendInput(1, i, Marshal.SizeOf(typeof(INPUT))); int e = n == 1 ? 0 : Marshal.GetLastWin32Error(); string b = Last();
    System.Threading.Thread.Sleep(40);
    t.Append(" | SendInput=").Append(n).Append(" erro=").Append(e).Append(" ultima=").Append(a).Append(">").Append(b).Append(">").Append(Last());
    System.Threading.Thread.Sleep(40);
    PT p; bool got = GetCursorPos(out p); int g = got ? 0 : Marshal.GetLastWin32Error();
    a = Last(); bool s = got && SetCursorPos(p.x + turn, p.y); e = !got ? g : s ? 0 : Marshal.GetLastWin32Error(); b = Last();
    System.Threading.Thread.Sleep(40);
    t.Append(got ? " | SetCursorPos=" : " | GetCursorPos=").Append(s ? 1 : 0).Append(" erro=").Append(e).Append(" ultima=").Append(a).Append(">").Append(b).Append(">").Append(Last());
    return t.ToString();
  }
}
'@
$linhas = New-Object System.Collections.Generic.List[string]
function Step-Mouse([string]$Fase, [scriptblock]$Continua, [int]$Segundos) {
    $fim = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $fim -and (& $Continua)) { $linhas.Add("$Fase " + [Rato]::Step()); Start-Sleep -Milliseconds 80 }
}
try {
    Write-Host 'Largue o rato e o teclado. Começa daqui a 3 segundos.'
    Start-Sleep -Seconds 3
    Step-Mouse 'controlo' { $true } 5
    if ($AbrirPedido) {
        # Noutro processo, para este continuar a medir enquanto o pedido está aberto.
        $cmd = Join-Path ([Environment]::SystemDirectory) 'cmd.exe'
        $abrir = "try { Start-Process -FilePath '$cmd' -ArgumentList '/c exit' -Verb RunAs -WindowStyle Hidden } catch { }"
        $codigo = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($abrir))
        $p = Start-Process (Join-Path $PSHOME 'powershell.exe') -ArgumentList "-NoProfile -EncodedCommand $codigo" -WindowStyle Hidden -PassThru
        Step-Mouse 'pedido' { -not $p.HasExited } 60
        $linhas.Add($(if ($p.HasExited) { 'FIM: o pedido fechou' } else { 'FIM: passaram 60 s com o pedido aberto' }))
    } else { $linhas.Add('FIM: só o controlo') }
} finally {
    [IO.File]::WriteAllLines($Saida, $linhas)
    Write-Host "Acabou. Resultado em $Saida"
}
