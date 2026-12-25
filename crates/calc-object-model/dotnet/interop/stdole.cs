// The names of OLE Automation's own library that Excel's and Office's members mention.
using System.Runtime.InteropServices;

[assembly: System.Reflection.AssemblyVersion("7.0.3300.0")]

namespace stdole
{
    [Guid("7BF80980-BF32-101A-8BBB-00AA00300CAB")]
    public interface IPicture { }

    [Guid("7BF80981-BF32-101A-8BBB-00AA00300CAB")]
    public interface IPictureDisp { }

    [Guid("7BF80981-BF32-101A-8BBB-00AA00300CAB")]
    public interface StdPicture : IPictureDisp { }

    [Guid("BEF6E002-A874-101A-8BBA-00AA00300CAB")]
    public interface IFont { }

    [Guid("BEF6E003-A874-101A-8BBA-00AA00300CAB")]
    public interface IFontDisp { }
}
