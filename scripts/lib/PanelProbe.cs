using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace ShiftPanelBench {
    // The job starts with the isolated core, before WM_COMMAND. It contains only this
    // instance and its descendants. No global process-name matching or parent-PID races.
    public sealed class Probe : IDisposable {
        readonly Process core;
        readonly IntPtr owner;
        readonly SafeFileHandle job;
        readonly Stopwatch clock = Stopwatch.StartNew();
        readonly string panelPath;

        [StructLayout(LayoutKind.Sequential)]
        struct Limits {
            public long ProcessTime, JobTime;
            public uint Flags;
            public UIntPtr MinWS, MaxWS;
            public uint ProcessLimit;
            public UIntPtr Affinity;
            public uint PriorityClass, SchedulingClass;
            public ulong Reads, Writes, Other, BytesRead, BytesWritten, OtherBytes;
            public UIntPtr ProcessMemory, JobMemory, PeakProcessMemory, PeakJobMemory;
        }
        [StructLayout(LayoutKind.Sequential)]
        struct Accounting {
            public long User, Kernel, PeriodUser, PeriodKernel;
            public uint Faults, Total, Active, Terminated;
        }
        [StructLayout(LayoutKind.Sequential)]
        struct IdList {
            public uint Assigned, Count;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 512)] public UIntPtr[] Ids;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern SafeFileHandle CreateJobObjectW(IntPtr attributes, IntPtr name);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool SetInformationJobObject(SafeFileHandle job, int kind, ref Limits info, int size);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool AssignProcessToJobObject(SafeFileHandle job, SafeProcessHandle process);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool IsProcessInJob(SafeProcessHandle process, SafeFileHandle job, out bool member);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool QueryInformationJobObject(SafeFileHandle job, int kind, out Accounting data,
            int size, IntPtr returned);
        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool QueryInformationJobObject(SafeFileHandle job, int kind, out IdList data,
            int size, IntPtr returned);
        [DllImport("kernel32.dll")]
        public static extern uint GetActiveProcessorCount(ushort group);
        [DllImport("user32.dll")]
        static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
        [DllImport("user32.dll", SetLastError = true)]
        static extern bool PostMessageW(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

        public Probe(Process isolatedCore, long coreWindow, string panelExe) {
            core = isolatedCore;
            owner = new IntPtr(coreWindow);
            panelPath = panelExe;
            VerifyWindow(core, owner);
            job = CreateJobObjectW(IntPtr.Zero, IntPtr.Zero);
            try {
                var limits = new Limits { Flags = 0x2000 }; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                if (job.IsInvalid || !SetInformationJobObject(job, 9, ref limits, Marshal.SizeOf<Limits>())
                    || !AssignProcessToJobObject(job, core.SafeHandle))
                    throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot isolate the test job.");
            } catch {
                job.Dispose();
                throw;
            }
        }

        public void Dispose() { job.Dispose(); }
        static void VerifyWindow(Process held, IntPtr window) {
            if (held.HasExited || window == IntPtr.Zero || GetWindowThreadProcessId(window, out uint pid) == 0
                || held.Id != pid) throw new InvalidOperationException("Window owner changed.");
        }

        static void Send(Process held, IntPtr window, uint message, int value) {
            VerifyWindow(held, window);
            if (!PostMessageW(window, message, new IntPtr(value), IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public void Exit() { Send(core, owner, 0x10, 0); }

        Accounting ReadAccounting() {
            if (!QueryInformationJobObject(job, 1, out Accounting data, Marshal.SizeOf<Accounting>(), IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            return data;
        }

        void CheckPanel(Process panel, IntPtr hwnd) {
            VerifyWindow(panel, hwnd);
            if (panel.Id == core.Id || !IsProcessInJob(panel.SafeHandle, job, out bool member) || !member
                || !string.Equals(panel.MainModule.FileName, panelPath, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException("Unexpected panel process or job.");
        }

        public void Verify(int pid, long hwnd) {
            using (var panel = Process.GetProcessById(pid)) CheckPanel(panel, new IntPtr(hwnd));
        }

        [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr hwnd, int command);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
        [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg,
            IntPtr w, IntPtr l, uint flags, uint milliseconds, out IntPtr result);

        // SW_SHOWMINNOACTIVE / SW_SHOWNOACTIVATE keep the user's foreground window.
        // Stop at an acknowledged WM_NULL, not at the end of DWM's animation.
        public double Minimized(int pid, long hwnd, bool minimize) {
            using (var panel = Process.GetProcessById(pid)) {
                var window = new IntPtr(hwnd);
                CheckPanel(panel, window);
                if (IsIconic(window) == minimize) throw new Exception("Unexpected initial window state.");
                var timer = Stopwatch.StartNew();
                if (!ShowWindowAsync(window, minimize ? 7 : 4)) throw new Exception("ShowWindowAsync failed.");
                while (IsIconic(window) != minimize) {
                    if (timer.ElapsedMilliseconds >= 3000 || panel.HasExited)
                        throw new TimeoutException("Panel state change timeout.");
                    Thread.Sleep(1);
                }
                if (SendMessageTimeoutW(window, 0, IntPtr.Zero, IntPtr.Zero, 2, 3000, out _) == IntPtr.Zero)
                    throw new TimeoutException("Panel message timeout.");
                return timer.Elapsed.TotalMilliseconds;
            }
        }

        public double Close(int pid, long hwnd) {
            using (var panel = Process.GetProcessById(pid)) {
                var window = new IntPtr(hwnd);
                CheckPanel(panel, window);
                var watch = Stopwatch.StartNew();
                Send(panel, window, 0x10, 0); // WM_CLOSE
                while (watch.ElapsedMilliseconds < 15000) {
                    if (core.HasExited) throw new InvalidOperationException("Unexpected core exit.");
                    if (panel.HasExited && ReadAccounting().Active == 1) return watch.Elapsed.TotalMilliseconds;
                    Thread.Sleep(10);
                }
                var names = new System.Collections.Generic.List<string>();
                if (QueryInformationJobObject(job, 3, out IdList ids, Marshal.SizeOf<IdList>(), IntPtr.Zero)) {
                    for (int i=0; i<ids.Count; i++) {
                        try {
                            using var member=Process.GetProcessById((int)ids.Ids[i]);
                            names.Add(member.ProcessName);
                        } catch (ArgumentException) { }
                    }
                }
                throw new TimeoutException("Still active 15 s after WM_CLOSE: " + string.Join(", ",names));
            }
        }

        // Observe file publication, not JSON parsing, screen presentation or a physical click.
        public double[] Open(string directory, int number) {
            if (ReadAccounting().Active != 1) throw new InvalidOperationException("Previous panel still running.");
            string paint = Path.Combine(directory, $"panel-paint-{number}.json");
            string loaded = Path.Combine(directory, $"panel-load-{number}.json");
            if (File.Exists(paint) || File.Exists(loaded)) throw new InvalidOperationException("Stale marker.");
            // A queued callback can outlive the watcher. A monitor has no handle to dispose.
            object changed = new object();
            void Notify(object sender, FileSystemEventArgs e) {
                lock (changed) Monitor.Pulse(changed);
            }
            using (var watcher = new FileSystemWatcher(directory, "panel-*.json")) {
                watcher.NotifyFilter = NotifyFilters.FileName;
                watcher.Created += Notify;
                watcher.Renamed += Notify;
                watcher.EnableRaisingEvents = true;
                var watch = Stopwatch.StartNew();
                Send(core, owner, 0x111, 110); // WM_COMMAND, test-mode overview
                double first = -1, ready = -1;
                while (watch.ElapsedMilliseconds < 45000) {
                    if (core.HasExited) throw new InvalidOperationException("Core exited while opening panel.");
                    lock (changed) {
                        if (first < 0 && File.Exists(paint)) first = watch.Elapsed.TotalMilliseconds;
                        if (ready < 0 && File.Exists(loaded)) ready = watch.Elapsed.TotalMilliseconds;
                        if (first >= 0 && ready >= 0) return new[] { first, ready };
                        Monitor.Wait(changed, 50);
                    }
                }
                throw new TimeoutException("Did not receive " + (first < 0 ? paint : loaded));
            }
        }

        public sealed class Sample {
            public long elapsed_ticks, core_cpu_ticks, job_cpu_ticks;
            public long core_working_set_bytes, core_private_bytes;
            public long ui_working_set_bytes, ui_private_bytes;
            public long webview_working_set_bytes, webview_private_bytes;
            public int webview_processes;
            public long panel_working_set_bytes => ui_working_set_bytes + webview_working_set_bytes;
            public long panel_private_bytes => ui_private_bytes + webview_private_bytes;
        }

        public Sample Read(int panelId) {
            if (!QueryInformationJobObject(job, 3, out IdList list, Marshal.SizeOf<IdList>(), IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            if (list.Assigned != list.Count) throw new InvalidOperationException("Incomplete process list.");
            core.Refresh();
            if (core.HasExited) throw new InvalidOperationException("Core exited while sampling.");
            var data = new Sample();
            var accounting = ReadAccounting();
            data.elapsed_ticks = clock.Elapsed.Ticks;
            data.job_cpu_ticks = checked(accounting.User + accounting.Kernel);
            data.core_cpu_ticks = core.TotalProcessorTime.Ticks;
            data.core_working_set_bytes = core.WorkingSet64;
            data.core_private_bytes = core.PrivateMemorySize64;
            bool found = false;
            for (int i = 0; i < list.Count; i++) {
                int id = checked((int)list.Ids[i].ToUInt64());
                if (id == core.Id) continue;
                if (panelId == 0) throw new InvalidOperationException("Unexpected child during idle sample.");
                try {
                    using (var child = Process.GetProcessById(id)) {
                        if (id == panelId) {
                            found = true;
                            data.ui_working_set_bytes = child.WorkingSet64;
                            data.ui_private_bytes = child.PrivateMemorySize64;
                        } else {
                            if (!string.Equals(child.ProcessName, "msedgewebview2", StringComparison.OrdinalIgnoreCase))
                                throw new InvalidDataException("Unidentified process inside test job.");
                            data.webview_working_set_bytes += child.WorkingSet64;
                            data.webview_private_bytes += child.PrivateMemorySize64;
                            data.webview_processes++;
                        }
                    }
                } catch (ArgumentException) when (id != panelId) {
                    // A short-lived child exited since the job snapshot. Its CPU remains accounted.
                }
            }
            if (panelId != 0 && (!found || data.webview_processes == 0))
                throw new InvalidOperationException("Incomplete measurement: missing panel or WebView2 process.");
            return data;
        }
    }
}
