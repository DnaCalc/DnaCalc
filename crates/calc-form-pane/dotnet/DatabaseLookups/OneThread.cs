namespace DatabaseLookups;

/// <summary>
/// Runs all lookups on one thread at a time, because ACE gets slower on several. When Excel calculates on several threads,
/// each hands its lookup over to one thread that holds the database, and waits for the answer. A lookup takes a few
/// microseconds and waking a thread takes longer than that, so both sides watch for each other for a short while before they
/// sleep. When Excel calculates on its main thread only, that thread looks up by itself.
/// </summary>
internal static class OneThread
{
    /// <summary>Milliseconds without a lookup after which the databases are closed.</summary>
    internal static int KeepOpen { get; set; } = 10_000;

    private static readonly object Gate = new();
    private static volatile Work[] _callers = [];
    private static readonly AutoResetEvent Posted = new(false);
    private static volatile bool _asleep, _stopping;
    private static volatile Thread? _thread;
    [ThreadStatic] private static bool _isHere;
    [ThreadStatic] private static Lookup? _lookup;

    /// <summary>One lookup through the cursors, which belong to the thread of this class.</summary>
    public static bool Seek(string from, string field, ReadOnlySpan<Key> keys, bool last, out Cell cell)
    {
        if (_isHere) return Here(from, field, keys, last, out cell);
        if (Alone())
        {
            _direct = true;
            try { return Here(from, field, keys, last, out cell); }
            finally { _direct = false; }
        }
        Lookup lookup = _lookup ??= new Lookup();
        (lookup.From, lookup.Field, lookup.Count, lookup.Last) = (from, field, keys.Length, last);
        keys.CopyTo(lookup.Keys);
        lookup.Send();
        cell = lookup.Cell;
        return lookup.Found;
    }

    /// <summary>Any other work with the database.</summary>
    public static T Run<T>(Func<T> work)
    {
        if (_isHere) return work();
        if (Alone())
        {
            _direct = true;
            try { return work(); }
            finally { _direct = false; }
        }
        T result = default!;
        new Errand { Body = () => result = work() }.Send();
        return result;
    }

    /// <summary>
    /// Many short looks rather than SpinWait's ever longer ones, with which both sides may notice each other late.
    /// </summary>
    private static void Pause(ref int waited)
    {
        if (waited++ < 100) Thread.SpinWait(4);
        else Thread.Yield();
    }

    // While nothing but Excel's main thread asks, it looks up itself: waiting for the other thread would cost more than the lookup.
    private static Thread? _main;
    private static long _othersAsked = long.MinValue / 2, _mainAsked;
    private static bool _direct; // the main thread is in the database now

    /// <summary>Called on Excel's main thread, which may then look up by itself.</summary>
    public static void SetMain() => _main = Thread.CurrentThread;

    private static bool Alone()
    {
        long now = Environment.TickCount64;
        if (Thread.CurrentThread != _main)
        {
            if (Volatile.Read(ref _othersAsked) != now) Volatile.Write(ref _othersAsked, now);
            return false;
        }
        if (now - Volatile.Read(ref _othersAsked) < 200) return false;
        _mainAsked = now;
        return true;
    }

    /// <summary>On the main thread, now and then: close its databases when it has not used them for a while.</summary>
    public static void CloseUnused()
    {
        if (!_direct && Cursors.AnyOpen && Environment.TickCount64 - _mainAsked > KeepOpen) Cursors.CloseThread();
    }

    /// <summary>On the main thread: close all databases. The next lookup opens what it needs again.</summary>
    public static void CloseFiles()
    {
        if (!_direct) Cursors.CloseThread();
        if (_thread is not null) new Errand { Body = Cursors.CloseThread }.Send();
    }

    /// <summary>Close what the thread holds and end it. The next lookup starts another.</summary>
    public static void Stop()
    {
        if (Thread.CurrentThread == _main) Cursors.CloseThread();
        Thread? thread;
        lock (Gate)
        {
            thread = _thread;
            if (thread is null) return;
            _stopping = true;
            Posted.Set();
        }
        thread.Join(5000);
    }

    private static bool Here(string from, string field, ReadOnlySpan<Key> keys, bool last, out Cell cell)
    {
        SeekCursor rows = Cursors.Get(from, field, out int slot);
        bool found = last ? rows.SeekLast(keys) : rows.Seek(keys);
        cell = found ? rows.Read(slot) : default;
        return found;
    }

    private abstract class Work
    {
        private const int Idle = 0, Waiting = 1, Sleeping = 2, Done = 3;
        private int _state;
        private bool _known;
        private Exception? _failure;
        private readonly ManualResetEventSlim _finished = new(false, 0);

        protected abstract void Do();
        /// <summary>Whether the object is used again, and so stays among those the thread watches.</summary>
        protected virtual bool Stays => false;

        public void Send()
        {
            Volatile.Write(ref _state, Waiting);
            Interlocked.MemoryBarrier(); // the post is seen before _thread and _asleep are read
            if (!_known || _thread is null) Join();
            if (_asleep) Posted.Set();
            int waited = 0;
            long start = Environment.TickCount64;
            while (Volatile.Read(ref _state) != Done)
            {
                Pause(ref waited);
                if (Environment.TickCount64 - start < 5) continue;
                // A long one, a first opening or a whole grid: sleep until it is done.
                if (Interlocked.CompareExchange(ref _state, Sleeping, Waiting) == Waiting) _finished.Wait();
            }
            _finished.Reset();
            _state = Idle;
            if (!Stays) Leave();
            if (_failure is { } failure)
            {
                _failure = null;
                throw failure is SeekException ? new SeekException(failure.Message) : failure;
            }
        }

        /// <summary>On the engine's thread: do it if it is waiting.</summary>
        public bool Serve()
        {
            if (Volatile.Read(ref _state) is not (Waiting or Sleeping)) return false;
            try
            {
                Do();
            }
            catch (Exception e)
            {
                _failure = e;
            }
            if (Interlocked.Exchange(ref _state, Done) == Sleeping) _finished.Set();
            return true;
        }

        private void Join()
        {
            lock (Gate)
            {
                if (!_known) _callers = [.. _callers, this];
                _known = true;
                if (_thread is not null) return;
                _thread = new Thread(Watch) { IsBackground = true, Name = "Database lookups" };
                if (OperatingSystem.IsWindows()) _thread.SetApartmentState(ApartmentState.STA);
                _thread.Start();
            }
        }

        private void Leave()
        {
            lock (Gate) _callers = [.. _callers.Where(c => c != this)];
            _known = false;
        }
    }

    private sealed class Lookup : Work
    {
        public string From = "", Field = "";
        public readonly Key[] Keys = new Key[4];
        public int Count;
        public bool Last, Found;
        public Cell Cell;
        protected override bool Stays => true;
        protected override void Do() => Found = Here(From, Field, Keys.AsSpan(0, Count), Last, out Cell);
    }

    private sealed class Errand : Work
    {
        public Action Body = () => { };
        protected override void Do() => Body();
    }

    private static void Watch()
    {
        _isHere = true;
        int waited = 0;
        long worked = Environment.TickCount64;
        while (true)
        {
            bool any = false;
            foreach (Work work in _callers) any |= work.Serve();
            if (any)
            {
                worked = Environment.TickCount64;
                waited = 0;
                continue;
            }
            if (_stopping)
            {
                lock (Gate)
                {
                    Cursors.CloseThread();
                    _stopping = false;
                    Thread self = _thread!;
                    _thread = null;
                    Interlocked.MemoryBarrier(); // a caller that still saw this thread has posted by now
                    if (!_callers.Any(c => c.Serve())) return;
                    _thread = self;
                }
            }
            if (Environment.TickCount64 - worked < 20)
            {
                Pause(ref waited);
                continue;
            }
            _asleep = true;
            Interlocked.MemoryBarrier(); // _asleep is seen before the callers are looked at once more
            foreach (Work work in _callers) any |= work.Serve();
            if (!any && !Posted.WaitOne(Cursors.AnyOpen ? KeepOpen : Timeout.Infinite)) Cursors.CloseThread();
            _asleep = false;
            worked = Environment.TickCount64;
            waited = 0;
        }
    }
}
