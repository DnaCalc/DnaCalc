# What a .NET Bitmap tells a program that asks it as Excel does, through IDispatch: GetHbitmap and GetHicon, with the pixels that come.
# Harmless: it only draws a small picture in memory. Runs in Windows PowerShell (.NET Framework) and PowerShell 7 (.NET).
$ErrorActionPreference = 'Stop'
$drawing = if ($PSVersionTable.PSEdition -eq 'Core') { Add-Type -AssemblyName System.Drawing.Common, System.Drawing.Primitives; 'System.Drawing.Common', 'System.Drawing.Primitives', 'System.Runtime.InteropServices', 'System.Runtime', 'System.Console', 'System.Collections' } else { 'System.Drawing' }
Add-Type -IgnoreWarnings -ReferencedAssemblies $drawing -TypeDefinition @'
using System; using System.Drawing; using System.Runtime.InteropServices;
delegate int Names(IntPtr self, ref Guid none, [MarshalAs(UnmanagedType.LPArray, ArraySubType = UnmanagedType.LPWStr)] string[] names, int count, int lcid, out int id);
delegate int Invoke(IntPtr self, int id, ref Guid none, int lcid, short how, ref Args args, IntPtr result, IntPtr fault, IntPtr at);
[StructLayout(LayoutKind.Sequential)] public struct Args { public IntPtr a, b; public int n, m; }
[StructLayout(LayoutKind.Sequential)] public struct Icon1 { public int icon, x, y; public IntPtr mask, color; }
[StructLayout(LayoutKind.Sequential)] public struct Made { public int type, width, height, row; public short planes, bits; public IntPtr at; }
public static class Pictures {
    [DllImport("user32.dll")] static extern bool GetIconInfo(IntPtr icon, out Icon1 info);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
    [DllImport("gdi32.dll")] static extern int GetDIBits(IntPtr dc, IntPtr bitmap, int start, int lines, byte[] bits, int[] header, int usage);
    [DllImport("gdi32.dll")] static extern int GetObject(IntPtr o, int size, out Made made);
    static void Show(string what, IntPtr bitmap) {
        Made m; GetObject(bitmap, Marshal.SizeOf(typeof(Made)), out m);
        var bits = new byte[m.width * m.height * 4]; var header = new int[10]; header[0] = 40; header[1] = m.width; header[2] = -m.height; header[3] = 1 | 32 << 16;
        int lines = GetDIBits(GetDC(IntPtr.Zero), bitmap, 0, m.height, bits, header, 0);
        Console.WriteLine(what + ": " + m.width + " x " + m.height + ", " + m.bits + " bits, section " + (m.at != IntPtr.Zero) + ", lines " + lines + ", first pixels BGRA " + BitConverter.ToString(bits, 0, 16));
    }
    public static void Run() {
        var b = new Bitmap(20, 24); // opaque, half, a quarter and none
        b.SetPixel(0, 0, Color.FromArgb(255, 200, 100, 50)); b.SetPixel(1, 0, Color.FromArgb(128, 200, 100, 50)); b.SetPixel(2, 0, Color.FromArgb(64, 200, 100, 50));
        Console.WriteLine(Environment.Version + " " + typeof(Bitmap).Assembly);
        var o = Marshal.GetIUnknownForObject(b); var g = new Guid("00020400-0000-0000-C000-000000000046"); IntPtr p;
        Console.WriteLine("IDispatch " + Marshal.QueryInterface(o, ref g, out p).ToString("x8"));
        // By its table of functions, because .NET makes a pointer to its own object the object again.
        var table = Marshal.ReadIntPtr(p); var names = (Names)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(table, 5 * IntPtr.Size), typeof(Names));
        var invoke = (Invoke)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(table, 6 * IntPtr.Size), typeof(Invoke));
        foreach (var name in new[] { "GetHbitmap", "GetHicon", "Width", "Height" }) {
            var none = Guid.Empty; int id; int hr = names(p, ref none, new[] { name }, 1, 0x409, out id);
            var args = new Args(); var result = Marshal.AllocHGlobal(32); for (int i = 0; i < 32; i++) Marshal.WriteByte(result, i, 0);
            int called = hr == 0 ? invoke(p, id, ref none, 0x409, 3, ref args, result, IntPtr.Zero, IntPtr.Zero) : hr;
            short kind = Marshal.ReadInt16(result); long value = Marshal.ReadInt64(result, 8);
            Console.WriteLine(name + " names " + hr.ToString("x8") + " invoke " + called.ToString("x8") + " VARIANT kind " + kind + " value " + value.ToString("x"));
            if (called != 0) continue;
            if (name == "GetHbitmap") Show(name, new IntPtr(value));
            if (name == "GetHicon") { Icon1 i; GetIconInfo(new IntPtr(value), out i); Show("GetHicon color", i.color); Show("GetHicon mask", i.mask); }
        }
        Show("GetHbitmap directly", b.GetHbitmap());
    }
}
'@
[Pictures]::Run()
