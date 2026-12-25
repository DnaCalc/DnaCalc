// The one interface that every COM add-in has, with the names of Microsoft's Extensibility.dll: for an add-in that was compiled
// against that library and comes without it (docs/architecture/WINDOWS_COMPATIBILITY.md).
using System;
using System.Runtime.InteropServices;

[assembly: System.Reflection.AssemblyVersion("7.0.3300.0")]

namespace Extensibility
{
    public enum ext_ConnectMode
    {
        ext_cm_AfterStartup = 0,
        ext_cm_Startup = 1,
        ext_cm_External = 2,
        ext_cm_CommandLine = 3,
        ext_cm_Solution = 4,
        ext_cm_UISetup = 5
    }

    public enum ext_DisconnectMode
    {
        ext_dm_HostShutdown = 0,
        ext_dm_UserClosed = 1,
        ext_dm_UISetupComplete = 2,
        ext_dm_SolutionClosed = 3
    }

    [Guid("B65AD801-ABAF-11D0-BB8B-00A0C90F2744")]
    public interface IDTExtensibility2
    {
        void OnConnection(object Application, ext_ConnectMode ConnectMode, object AddInInst, ref Array custom);
        void OnDisconnection(ext_DisconnectMode RemoveMode, ref Array custom);
        void OnAddInsUpdate(ref Array custom);
        void OnStartupComplete(ref Array custom);
        void OnBeginShutdown(ref Array custom);
    }
}
