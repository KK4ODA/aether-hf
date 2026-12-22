# The window side of the unattended Winlink Express trials (wle/batch.py). It reads and works
# the windows of one program through window messages and Microsoft Active Accessibility, not the
# mouse or the screen, so it runs on a locked or disconnected session as on a lit one.
#
# Started once a trial by wle/ui.py, it reads one request a line on standard input, fields
# separated by tabs, and writes one JSON answer a line:
#   windows PID          the visible top-level windows of a process (owned dialogs included)
#   kids HWND            a window's child controls; a text over 120 characters is left out
#   items HWND           the accessible items under a window (menu and tool strip entries)
#   press HWND NAME      the default action of the first item of that name (a menu entry's click)
#   settext HWND TEXT    WM_SETTEXT;  select HWND TEXT  a combo box entry, said to its form
#   click HWND           BM_CLICK, posted;  close HWND  WM_CLOSE, posted
#   text HWND            a control's whole text (only for the copies' own status lines)
# A press waits at most 5 s: a menu entry that opens a modal form returns once the form is up.
param()
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName Accessibility
Add-Type -AssemblyName System.Web.Extensions
Add-Type -ReferencedAssemblies Accessibility, System.Web.Extensions -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Accessibility;

public static class WleUi {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, string l);
  [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, int m, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr h, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object o);
  [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible a, int start, int count, [Out] object[] kids, out int got);
  struct RECT { public int L, T, R, B; }

  const int WM_SETTEXT = 0x000C, WM_GETTEXT = 0x000D, WM_GETTEXTLENGTH = 0x000E, WM_CLOSE = 0x0010;
  const int WM_COMMAND = 0x0111, BM_CLICK = 0x00F5, CB_SELECTSTRING = 0x014D;
  static System.Web.Script.Serialization.JavaScriptSerializer json = new System.Web.Script.Serialization.JavaScriptSerializer();

  static string ClassOf(IntPtr h) {
    var c = new StringBuilder(256); GetClassName(h, c, 256);
    string s = c.ToString();
    // WinForms names its classes WindowsForms10.<kind>.app.0.<hash>: keep the kind
    if (s.StartsWith("WindowsForms10.")) { string[] p = s.Split('.'); s = p.Length > 1 ? p[1] : s; }
    return s;
  }

  static int TextLength(IntPtr h) {
    IntPtr r; SendMessageTimeout(h, WM_GETTEXTLENGTH, IntPtr.Zero, IntPtr.Zero, 2, 2000, out r);
    return (int)r;
  }

  public static string Text(IntPtr h) {
    int n = TextLength(h);
    var s = new StringBuilder(n + 2); SendMessage(h, WM_GETTEXT, new IntPtr(n + 1), s);
    return s.ToString();
  }

  static Dictionary<string, object> Describe(IntPtr h, int limit) {
    var d = new Dictionary<string, object>();
    RECT r; GetWindowRect(h, out r);
    int n = TextLength(h);
    d["hwnd"] = h.ToInt64(); d["parent"] = GetParent(h).ToInt64(); d["cls"] = ClassOf(h); d["id"] = GetDlgCtrlID(h);
    d["len"] = n; d["text"] = n <= limit ? Text(h) : null;
    d["x"] = r.L; d["y"] = r.T; d["w"] = r.R - r.L; d["h"] = r.B - r.T;
    d["visible"] = IsWindowVisible(h); d["enabled"] = IsWindowEnabled(h);
    return d;
  }

  public static string Windows(uint pid) {
    var list = new List<object>();
    EnumWindows(delegate (IntPtr h, IntPtr l) {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) {
        var d = Describe(h, 200);
        d["owner"] = GetWindow(h, 4).ToInt64(); // GW_OWNER
        list.Add(d);
      }
      return true;
    }, IntPtr.Zero);
    return json.Serialize(list);
  }

  public static string Kids(IntPtr parent) {
    var list = new List<object>();
    EnumChildWindows(parent, delegate (IntPtr h, IntPtr l) { list.Add(Describe(h, 120)); return true; }, IntPtr.Zero);
    return json.Serialize(list);
  }

  static IAccessible FromWindow(IntPtr h) {
    Guid g = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71"); object o;
    AccessibleObjectFromWindow(h, 0xFFFFFFFC, ref g, out o); // OBJID_CLIENT
    return (IAccessible)o;
  }

  static object[] Children(IAccessible a) {
    int n = 0; try { n = a.accChildCount; } catch { }
    object[] k = new object[n]; int got;
    if (n > 0) AccessibleChildren(a, 0, n, k, out got);
    return k;
  }

  static void Walk(IAccessible a, int depth, List<object> list, string want, ref bool done) {
    if (depth > 4 || done) return;
    foreach (object k in Children(a)) {
      if (done) return;
      IAccessible owner = a; object id = k;
      if (k is IAccessible) { owner = (IAccessible)k; id = 0; }
      string name = null; int state = 0; string role = "";
      try { name = owner.get_accName(id); } catch { }
      try { state = Convert.ToInt32(owner.get_accState(id)); } catch { }
      try { role = Convert.ToString(owner.get_accRole(id)); } catch { }
      if (want != null) {
        if (name == want) { Press(owner, id); done = true; return; }
      } else if (!string.IsNullOrEmpty(name)) {
        var d = new Dictionary<string, object>();
        d["name"] = name; d["state"] = state; d["role"] = role; d["depth"] = depth;
        d["unavailable"] = (state & 1) != 0;
        list.Add(d);
      }
      if (k is IAccessible) Walk((IAccessible)k, depth + 1, list, want, ref done);
    }
  }

  static void Press(IAccessible owner, object id) {
    // a menu entry that opens a modal form keeps the call until the form closes: give it 5 s
    var t = new Thread(delegate () { try { owner.accDoDefaultAction(id); } catch { } });
    t.IsBackground = true; t.SetApartmentState(ApartmentState.MTA); t.Start(); t.Join(5000);
  }

  public static string Items(IntPtr h) {
    var list = new List<object>(); bool done = false;
    Walk(FromWindow(h), 0, list, null, ref done);
    return json.Serialize(list);
  }

  public static string PressItem(IntPtr h, string name) {
    var list = new List<object>(); bool done = false;
    Walk(FromWindow(h), 0, list, name, ref done);
    return json.Serialize(done);
  }

  public static string SetText(IntPtr h, string text) { SendMessage(h, WM_SETTEXT, IntPtr.Zero, text); return json.Serialize(Text(h) == text); }

  public static string Select(IntPtr h, string text) {
    int i = (int)SendMessage(h, CB_SELECTSTRING, new IntPtr(-1), text);
    if (i >= 0) {
      int id = GetDlgCtrlID(h); // CBN_SELCHANGE, so the form's own handler runs
      SendMessage(GetParent(h), WM_COMMAND, new IntPtr((1 << 16) | (id & 0xFFFF)), h);
    }
    return json.Serialize(i);
  }

  public static string Click(IntPtr h) { return json.Serialize(PostMessage(h, BM_CLICK, IntPtr.Zero, IntPtr.Zero)); }
  public static string Close(IntPtr h) { return json.Serialize(PostMessage(h, WM_CLOSE, IntPtr.Zero, IntPtr.Zero)); }
  public static string Exists(IntPtr h) { return json.Serialize(IsWindow(h)); }
  public static string TextOf(IntPtr h) { return json.Serialize(Text(h)); }
  public static string Error(string m) { var d = new Dictionary<string, object>(); d["error"] = m; return json.Serialize(d); }
}
'@

while ($true) {
  $line = [Console]::In.ReadLine()
  if ($null -eq $line -or $line -eq 'quit') { break }
  $f = $line.Split("`t")
  try {
    $h = if ($f.Length -gt 1) { [IntPtr][long]$f[1] } else { [IntPtr]::Zero }
    $out = switch ($f[0]) {
      'ping' { '"pong"' }
      'windows' { [WleUi]::Windows([uint32]$f[1]) }
      'kids' { [WleUi]::Kids($h) }
      'items' { [WleUi]::Items($h) }
      'press' { [WleUi]::PressItem($h, $f[2]) }
      'settext' { [WleUi]::SetText($h, $f[2]) }
      'select' { [WleUi]::Select($h, $f[2]) }
      'click' { [WleUi]::Click($h) }
      'close' { [WleUi]::Close($h) }
      'exists' { [WleUi]::Exists($h) }
      'text' { [WleUi]::TextOf($h) }
      default { [WleUi]::Error("unknown request $($f[0])") }
    }
  } catch {
    $out = [WleUi]::Error($_.Exception.Message)
  }
  [Console]::Out.WriteLine($out)
  [Console]::Out.Flush()
}
