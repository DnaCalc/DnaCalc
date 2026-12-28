using System; using System.IO; using System.Runtime.InteropServices;
[ComImport, Guid("A43788C1-D91B-11D3-8F39-00C04F3651B8"), InterfaceType(ComInterfaceType.InterfaceIsDual)] public interface IRTDUpdateEvent { void UpdateNotify(); int HeartbeatInterval { get; set; } void Disconnect(); }
[ComImport, Guid("EC0E6191-DB51-11D3-8F3E-00C04F3651B8"), InterfaceType(ComInterfaceType.InterfaceIsDual)] public interface IRtdServer {
  int ServerStart(IRTDUpdateEvent e); [return: MarshalAs(UnmanagedType.Struct)] object ConnectData(int id, [MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref object[] s, ref bool n);
  [return: MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] object[,] RefreshData(ref int c); void DisconnectData(int id); int Heartbeat(); void ServerTerminate(); }
[ComVisible(true), Guid("6D0C2C1E-5B0F-4B43-9C3B-2B6B7F2E9A11"), ProgId("DnaCalcTest.WhichNet"), ClassInterface(ClassInterfaceType.None)]
public class Server : IRtdServer {
  public Server() { File.WriteAllText(Path.ChangeExtension(typeof(Server).Assembly.Location, ".txt"), typeof(object).Assembly.Location); }
  public int ServerStart(IRTDUpdateEvent e) => 1; public object ConnectData(int id, ref object[] s, ref bool n) => ""; public object[,] RefreshData(ref int c) { c = 0; return new object[2,0]; }
  public void DisconnectData(int id) {} public int Heartbeat() => 1; public void ServerTerminate() {} }
