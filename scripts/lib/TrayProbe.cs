using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace ShiftTrayBench {
    // Only send messages to the retained test process, never the system tray or Explorer.
    public sealed class Probe {
        const string Marker = "ShiftApp.Painted";
        const int TimeoutMs = 5000;
        readonly IntPtr core;
        readonly IntPtr popup;
        readonly uint pid;

        [StructLayout(LayoutKind.Sequential)]
        struct Rect { public int Left, Top, Right, Bottom; }

        [DllImport("user32.dll")]
        static extern uint GetWindowThreadProcessId(IntPtr window, out uint owner);
        [DllImport("user32.dll")]
        static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern IntPtr GetPropW(IntPtr window, string name);
        [DllImport("user32.dll", SetLastError = true, ExactSpelling = true)]
        static extern bool PostMessageW(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
        [DllImport("user32.dll", SetLastError = true, ExactSpelling = true)]
        static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
        [DllImport("user32.dll", SetLastError = true)]
        static extern bool GetClientRect(IntPtr window, out Rect rect);
        [DllImport("user32.dll")]
        static extern IntPtr GetWindowDpiAwarenessContext(IntPtr window);
        [DllImport("user32.dll")]
        static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
        [DllImport("user32.dll")]
        public static extern uint GetGuiResources(IntPtr process, uint kind);
        [DllImport("kernel32.dll")]
        public static extern uint GetActiveProcessorCount(ushort group);
        [DllImport("dwmapi.dll")]
        static extern int DwmFlush();

        public Probe(long coreHwnd, long popupHwnd, uint expectedPid) {
            core = new IntPtr(coreHwnd);
            popup = new IntPtr(popupHwnd);
            pid = expectedPid;
            if (core == popup || pid == 0) throw new InvalidOperationException("Missing distinct popup HWND.");
            Check(popup);
            Send(core, 0, 0); // Warm the P/Invoke stub using WM_NULL.
            Verify(false);
            Wait(false, Stopwatch.GetTimestamp()); // JIT the observer without opening the popup.
            DwmFlush();
        }

        void Check(IntPtr window) {
            if (window == IntPtr.Zero || GetWindowThreadProcessId(window, out uint id) == 0 || id != pid)
                throw new InvalidOperationException("Window does not belong to the test core.");
        }

        void Send(IntPtr window, uint msg, int value) {
            Check(window);
            if (!PostMessageW(window, msg, new IntPtr(value), IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public void Demo() { Send(core, 0x111, 105); }

        public void SelectMode(bool game) {
            Verify(true);
            Send(popup, 0x100, 0x24); // VK_HOME, select Work
            if (game) Send(popup, 0x100, 0x27); // VK_RIGHT, select Game
            Send(popup, 0x100, 0x0d); // VK_RETURN
        }
        public void SwitchTheme() { Send(core, 0x111, 109); }

        public void ClickMode(bool game) { Click(game ? 253 : 98, 88); }

        public void Hotkey(bool game, bool shift) {
            Verify(true);
            Check(core);
            int key = game ? 0x7a : 0x78;
            int mods = shift ? 7 : 3;
            if (!PostMessageW(core, 0x312, new IntPtr(game ? 3 : 2), new IntPtr((key << 16) | mods)))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public void Click(int logicalX, int logicalY) {
            int[] size = Size();
            int x = size[0] * logicalX / 352;
            int y = size[1] * logicalY / 442;
            int point = x | (y << 16);
            // Post to this test HWND only. No global input or pointer movement.
            Check(popup);
            if (!PostMessageW(popup, 0x201, new IntPtr(1), new IntPtr(point)) ||
                !PostMessageW(popup, 0x202, IntPtr.Zero, new IntPtr(point)))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        public void Exit() { Send(core, 0x10, 0); }

        bool Matches(bool open) {
            return IsWindowVisible(popup) == open && (GetPropW(popup, Marker) != IntPtr.Zero) == open;
        }

        public void Verify(bool open) {
            Check(popup);
            if (!Matches(open)) throw new InvalidOperationException("Unexpected popup visibility or paint marker.");
        }

        static double Elapsed(long start) {
            return (Stopwatch.GetTimestamp() - start) * 1000.0 / Stopwatch.Frequency;
        }

        double Wait(bool open, long start) {
            while (!Matches(open)) {
                double now = Elapsed(start);
                if (now >= TimeoutMs) throw new TimeoutException(open ? "Paint timed out." : "Dismiss timed out.");
                // Avoid Windows' coarse Sleep(1) clock in short samples. The observer is a separate process.
                if (now < 100) {
                    long next = Stopwatch.GetTimestamp() + Stopwatch.Frequency / 4000;
                    while (Stopwatch.GetTimestamp() < next) Thread.Yield();
                } else Thread.Sleep(1);
            }
            return Elapsed(start);
        }

        public double[] Open() { return OpenWith(0x1007b); }

        double[] OpenWith(int notification) {
            Verify(false);
            Check(core);
            long start = Stopwatch.GetTimestamp();
            // WM_APP+1, NID version 4, icon ID 1. Default is WM_CONTEXTMENU (right click).
            if (!PostMessageW(core, 0x8001, IntPtr.Zero, new IntPtr(notification)))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            double paint = Wait(true, start);
            // Observer-side DWM barrier, including the paint interval. Not a physical presentation timestamp.
            double barrier = DwmFlush() == 0 ? Elapsed(start) : -1;
            Verify(true);
            return new[] { paint, barrier };
        }

        public void Close() {
            Verify(true);
            Send(popup, 0x100, 0x1b); // WM_KEYDOWN, VK_ESCAPE
            Wait(false, Stopwatch.GetTimestamp());
            Verify(false);
        }

        public void CheckDismissal() {
            OpenWith(0x10400); // NIN_SELECT
            Click(318, 30); // Close button
            Wait(false, Stopwatch.GetTimestamp());
            OpenWith(0x10401); // NIN_KEYSELECT
            Send(popup, 6, 0); // WM_ACTIVATE, WA_INACTIVE
            Wait(false, Stopwatch.GetTimestamp());
            Verify(false);
        }

        public int[] Size() {
            Verify(true);
            IntPtr previous = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(popup));
            try {
                if (!GetClientRect(popup, out Rect rect)) throw new Win32Exception(Marshal.GetLastWin32Error());
                if (rect.Right < 32 || rect.Right > 4096 || rect.Bottom < 32 || rect.Bottom > 4096)
                    throw new InvalidOperationException("Invalid popup client dimensions.");
                return new[] { rect.Right, rect.Bottom };
            } finally {
                if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous);
            }
        }

        public void DrawInto(IntPtr hdc) {
            if (hdc == IntPtr.Zero) throw new ArgumentException("Missing destination DC.");
            Verify(true);
            // PW_CLIENTONLY. Windows supplies a DC in the target process for WM_PRINT.
            if (!PrintWindow(popup, hdc, 1))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Failed to draw popup contents.");
        }
    }
}
