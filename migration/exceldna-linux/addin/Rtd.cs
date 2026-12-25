using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using ExcelDna.Integration;
using ExcelDna.Integration.Rtd;

namespace ExcelDnaTestAddIn
{
    // dc-5rwgm: values pushed into cells. ExcelAsyncUtil.Observe and Run go through Excel-DNA's own RTD server
    // (ExcelObserverRtdServer); DnaRtd goes through this add-in's ExcelRtdServer. On Linux the host drives both through the
    // .xll's DnaCalcRtd* exports instead of COM.
    public static class RtdFunctions
    {
        // An observable that counts 1..count, one tick every intervalMs on its own thread, then completes.
        [ExcelFunction(Name = "DnaTicks")]
        public static object Ticks(double intervalMs, double count) =>
            ExcelAsyncUtil.Observe("DnaTicks", new object[] { intervalMs, count }, () => new TickObservable((int)intervalMs, (int)count));

        // Counts like DnaTicks, then fails with the message instead of completing.
        [ExcelFunction(Name = "DnaTicksThenFail")]
        public static object TicksThenFail(double count, string message) =>
            ExcelAsyncUtil.Observe("DnaTicksThenFail", new object[] { count, message }, () => new TickObservable(50, (int)count, message));

        // ExcelAsyncUtil.Run: the function runs on a pool thread; the cell shows #N/A until it returns.
        [ExcelFunction(Name = "DnaRunDouble")]
        public static object RunDouble(double x) =>
            ExcelAsyncUtil.Run("DnaRunDouble", x, () => { Thread.Sleep(100); return x * 2; });

        [ExcelFunction(Name = "DnaRunThrow")]
        public static object RunThrow(string message) =>
            ExcelAsyncUtil.Run("DnaRunThrow", message, () => throw new InvalidOperationException(message));

        // The add-in's own RTD server, by its ProgId (Excel-DNA loads it without COM registration).
        [ExcelFunction(Name = "DnaRtd")]
        public static object Rtd(string topic) => XlCall.RTD(TestRtdServer.ServerProgId, null, topic);

        // Sets a connected topic's value from a pool thread (the server then rings UpdateNotify); returns at once.
        [ExcelFunction(Name = "DnaRtdPush")]
        public static string Push(string topic, object value)
        {
            Task.Run(() => TestRtdServer.Push(topic, value));
            return "pushed";
        }

        // What the server saw, in order: start, connect:<topic>, disconnect:<topic>, terminate.
        [ExcelFunction(Name = "DnaRtdLog", IsVolatile = true)]
        public static string RtdLog() => TestRtdServer.Log();
    }

    sealed class TickObservable : IExcelObservable
    {
        readonly int _interval, _count;
        readonly string _failure;
        public TickObservable(int interval, int count, string failure = null) { _interval = interval; _count = count; _failure = failure; }

        public IDisposable Subscribe(IExcelObserver observer)
        {
            var cancel = new CancellationTokenSource();
            Task.Run(async () =>
            {
                for (int i = 1; i <= _count && !cancel.IsCancellationRequested; i++)
                {
                    await Task.Delay(_interval);
                    observer.OnNext((double)i);
                }
                if (cancel.IsCancellationRequested) return;
                if (_failure != null) observer.OnError(new InvalidOperationException(_failure));
                else observer.OnCompleted();
            });
            return new Unsubscribe(cancel);
        }

        sealed class Unsubscribe : IDisposable
        {
            readonly CancellationTokenSource _cancel;
            public Unsubscribe(CancellationTokenSource cancel) { _cancel = cancel; }
            public void Dispose() { _cancel.Cancel(); }
        }
    }

    [ProgId(ServerProgId)]
    public class TestRtdServer : ExcelRtdServer
    {
        public const string ServerProgId = "DnaCalc.TestRtdServer";
        static readonly object _lock = new object();
        static readonly List<string> _log = new List<string>();
        static readonly Dictionary<string, Topic> _topics = new Dictionary<string, Topic>();

        static void Record(string entry) { lock (_lock) _log.Add(entry); }
        internal static string Log() { lock (_lock) return string.Join(";", _log); }

        internal static void Push(string name, object value)
        {
            Topic topic;
            lock (_lock) _topics.TryGetValue(name, out topic);
            topic?.UpdateValue(Typed(value as string) ?? value);
        }

        // A .NET type with no cell value of its own, by name: as a topic it starts with that value, and it can be pushed.
        static object Typed(string name) => name switch
        {
            "as:date" => new DateTime(2024, 3, 5, 18, 0, 0),
            "as:decimal" => 1.5m,
            "as:currency" => new CurrencyWrapper(1.5m),
            "as:int" => 7,
            _ => null,
        };

        protected override bool ServerStart() { Record("start"); return true; }
        protected override void ServerTerminate() { Record("terminate"); }

        protected override object ConnectData(Topic topic, IList<string> topicInfo, ref bool newValues)
        {
            string name = topicInfo[0];
            Record("connect:" + name);
            if (name == "throw") throw new InvalidOperationException("ConnectData fails on purpose");
            lock (_lock) _topics[name] = topic;
            // Topic "b" starts at 100, every other topic at 0.
            return Typed(name) ?? (name == "b" ? 100.0 : 0.0);
        }

        protected override void DisconnectData(Topic topic)
        {
            string name = null;
            lock (_lock)
            {
                foreach (var entry in _topics) if (entry.Value == topic) name = entry.Key;
                if (name != null) _topics.Remove(name);
            }
            Record("disconnect:" + name);
        }

        // A topic named "refreshfault" makes RefreshData itself fail (an exception out of IRtdServer.RefreshData).
        protected override void OnRefreshDataProcessedInsideLock(IReadOnlyCollection<Topic> dirtyTopics)
        {
            lock (_lock)
            {
                foreach (Topic topic in dirtyTopics)
                    if (_topics.TryGetValue("refreshfault", out Topic fault) && fault == topic)
                        throw new InvalidOperationException("RefreshData fails on purpose");
            }
        }
    }
}
