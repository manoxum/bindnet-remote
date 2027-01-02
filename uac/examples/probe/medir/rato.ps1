# O rato que o agente injeta, com um pedido de administrador à frente, conta como mexer neste computador?
# Mexe-o 1 ponto para cada lado, das duas maneiras que o agente usa, e guarda só números. Não lê teclas nem imagens.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
namespace Bindnet { public static class Mouse {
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
  static string Last() { var l = new LII(); l.size = 8; return GetLastInputInfo(ref l) ? l.time.ToString() : "falhou"; }
  public static string Desk() { IntPtr d = OpenInputDesktop(0, false, 1); if (d == IntPtr.Zero) return "negada(" + Marshal.GetLastWin32Error() + ")";
    var s = new StringBuilder(64); int n; bool ok = GetUserObjectInformationW(d, 2, s, 128, out n); CloseDesktop(d); return ok ? s.ToString() : "?"; }
  static int turn = 1;
  // Uma linha: hora, secretária, e para cada maneira o resultado, o erro e a última entrada antes, logo depois e 40 ms depois.
  public static string Step() {
    var t = new StringBuilder(); t.Append((long)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds).Append(" secretaria=").Append(Desk()); turn = -turn;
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
} }
'@

# Quantas vezes a última entrada do Windows mudou depois de cada maneira de mexer.
function Show-Mouse($title, $lines) {
  foreach ($way in 'SendInput', 'SetCursorPos') {
    # Sem licença para ler onde está o cursor, a segunda maneira nem chega a mexer: conta como recusada.
    $name = $way.Replace('Set', '[SG]et')
    $done = @($lines | Where-Object { $_ -match "\| $name=(\d) erro=(\d+) ultima=(\w+)>(\w+)>(\w+)" } | ForEach-Object { [pscustomobject]@{ Ok = $Matches[1]; Error = $Matches[2]; Moved = $Matches[3] -ne $Matches[5] } })
    $errors = ($done | Where-Object { $_.Error -ne '0' } | Group-Object Error | ForEach-Object { "$($_.Name) ($($_.Count)x)" }) -join ', '
    "  ${title}, ${way}: $($done.Count) vezes, aceite $(@($done | Where-Object { $_.Ok -eq '1' }).Count), a última entrada mudou em $(@($done | Where-Object { $_.Moved }).Count); erros: $(if ($errors) { $errors } else { 'nenhum' })"
  }
}
