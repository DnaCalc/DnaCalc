// What the shared source uses that .NET Framework 4.8 lacks.
using System.Diagnostics;
namespace DatabaseLookups;

internal static class Framework
{
    extension(OperatingSystem) { public static bool IsWindows() => true; }
    extension(Environment) { public static long TickCount64 => Stopwatch.GetTimestamp() / (Stopwatch.Frequency / 1000); }
    extension(Array) { public static void Clear(Array all) => Array.Clear(all, 0, all.Length); }

    public static bool Contains(this string text, string part, StringComparison how) => text.IndexOf(part, how) >= 0;
    public static bool Contains(this string text, char part) => text.IndexOf(part) >= 0;
}
