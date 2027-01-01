using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Threading;
using ExcelDna.Integration;
using ExcelDna.Integration.Rtd;

namespace LongRun
{
    public static class Functions
    {
        [ExcelFunction(Description = "Twice a number")]
        public static double LongRunTwice(double number) => number * 2;

        [ExcelFunction(Description = "Counts up by itself, 20 times a second")]
        public static object LongRunTicks(string topic) => XlCall.RTD(Ticks.Name, null, topic);
    }

    /// <summary>One timer for all topics. It stops with the server, which goes with its last topic.</summary>
    [ProgId(Name), ComVisible(true)]
    public class Ticks : ExcelRtdServer
    {
        public const string Name = "LongRun.Ticks";
        readonly Dictionary<Topic, double> _topics = new Dictionary<Topic, double>();
        Timer _timer;

        protected override bool ServerStart()
        {
            _timer = new Timer(_ => Tick(), null, 50, 50);
            return true;
        }

        protected override void ServerTerminate() => _timer.Dispose();

        protected override object ConnectData(Topic topic, IList<string> topicInfo, ref bool newValues)
        {
            lock (_topics) _topics[topic] = 0;
            return 0.0;
        }

        protected override void DisconnectData(Topic topic)
        {
            lock (_topics) _topics.Remove(topic);
        }

        void Tick()
        {
            lock (_topics)
                foreach (var topic in new List<Topic>(_topics.Keys))
                    topic.UpdateValue(_topics[topic] += 1);
        }
    }
}
