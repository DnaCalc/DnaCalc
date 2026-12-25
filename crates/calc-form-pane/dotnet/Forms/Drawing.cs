// The few types of System.Drawing that a form's Designer file names and .NET has on Windows only. Of a font only its
// boldness is shown, and of a picture nothing.

using System.ComponentModel;

namespace System.Drawing
{
    [Flags]
    public enum FontStyle { Regular = 0, Bold = 1, Italic = 2, Underline = 4, Strikeout = 8 }

    public enum GraphicsUnit { World, Display, Pixel, Point, Inch, Document, Millimeter }

    public enum ContentAlignment
    {
        TopLeft = 1, TopCenter = 2, TopRight = 4, MiddleLeft = 16, MiddleCenter = 32, MiddleRight = 64,
        BottomLeft = 256, BottomCenter = 512, BottomRight = 1024
    }

    public sealed class Font : IDisposable
    {
        public Font(string familyName, float emSize, FontStyle style = FontStyle.Regular, GraphicsUnit unit = GraphicsUnit.Point,
            byte gdiCharSet = 1, bool gdiVerticalFont = false)
        {
            Name = familyName;
            Size = emSize;
            Style = style;
            Unit = unit;
        }

        public Font(Font prototype, FontStyle newStyle) : this(prototype.Name, prototype.Size, newStyle, prototype.Unit) { }

        public string Name { get; }
        public float Size { get; }
        public float SizeInPoints => Size;
        public FontStyle Style { get; }
        public GraphicsUnit Unit { get; }
        public bool Bold => (Style & FontStyle.Bold) != 0;
        public bool Italic => (Style & FontStyle.Italic) != 0;
        public bool Underline => (Style & FontStyle.Underline) != 0;
        public void Dispose() { }
    }

    public static class SystemFonts
    {
        public static Font DefaultFont { get; } = new Font("Segoe UI", 9F);
        public static Font MessageBoxFont => DefaultFont;
    }

    /// <summary>A picture. It is kept and not shown.</summary>
    public class Image : IDisposable
    {
        public void Dispose() { }
    }

    /// <summary>A picture. It is kept and not shown.</summary>
    public sealed class Bitmap : Image
    {
        public Bitmap() { }
        public Bitmap(string filename) { }
        public Bitmap(IO.Stream stream) { }
    }

    /// <summary>A window's picture. It is kept and not shown.</summary>
    public sealed class Icon : IDisposable
    {
        public void Dispose() { }
    }
}
