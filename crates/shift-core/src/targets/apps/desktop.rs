//! Discover user-facing programs on demand. No window titles or command lines.
use super::{Path, label};
use std::collections::BTreeSet;
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowThreadProcessId,
        IsWindowVisible, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

fn main_window(visible: bool, owned: bool, style: u32) -> bool {
    visible && !owned && style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
}

pub(super) fn owners() -> Result<BTreeSet<u32>, String> {
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> windows::core::BOOL {
        // SAFETY: EnumWindows passes a top-level window and our stack-local set.
        // All operations are synchronous and no reference escapes this callback.
        unsafe {
            if main_window(
                IsWindowVisible(hwnd).as_bool(),
                GetWindow(hwnd, GW_OWNER).is_ok(),
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            ) {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != 0 {
                    (*(param.0 as *mut BTreeSet<u32>)).insert(pid);
                }
            }
        }
        true.into()
    }
    let mut pids = BTreeSet::<u32>::new();
    // SAFETY: the callback has exclusive access to pids until EnumWindows returns.
    unsafe { EnumWindows(Some(visit), LPARAM(std::ptr::from_mut(&mut pids) as isize)) }
        .map_err(|_| "Не удалось получить список открытых окон Windows.")?;
    Ok(pids)
}

// A visible window is necessary but not sufficient to offer a new rule.
// These checks also apply when reading a saved path or a recovery entry.
pub(super) fn eligible(path: &Path) -> bool {
    let image = label(path).to_ascii_lowercase();
    let Some(name) = image.strip_suffix(".exe") else {
        return false;
    };
    if name.is_empty()
        || matches!(
            name,
            "shiftapp"
                | "shift-ui"
                | "shift-core"
                | "shift-mcp"
                | "explorer"
                | "taskmgr"
                | "dwm"
                | "svchost"
                | "systemsettings"
                | "applicationframehost"
                | "shellexperiencehost"
                | "searchhost"
                | "msedgewebview2"
                | "webviewhost"
                | "runtimebroker"
                | "dllhost"
                | "node"
                | "deno"
                | "bun"
                | "python"
                | "pythonw"
                | "java"
                | "javaw"
                | "dotnet"
                | "conhost"
                | "cmd"
                | "powershell"
                | "pwsh"
                | "windowsterminal"
                | "wsl"
                | "docker desktop"
                | "docker"
                | "vmmem"
                | "vmmemwsl"
                | "msmpeng"
                | "nissrv"
                | "smartscreen"
                | "avp"
                | "steam"
                | "battle.net"
                | "epicgameslauncher"
                | "gamebar"
                | "xboxpcapp"
        )
        || [
            "helper",
            "crashpad",
            "updater",
            "launcher",
            "overlay",
            "service",
            "anticheat",
        ]
        .iter()
        .any(|part| name.contains(part))
    {
        return false;
    }
    let full = path.to_string_lossy().to_lowercase();
    ![
        "vpn",
        "wireguard",
        "tailscale",
        "zerotier",
        "amnezia",
        "defender",
        "securityhealth",
        "antivirus",
        "kaspersky",
        "malwarebytes",
        "bitdefender",
        "avast",
        "eset security",
        r"\steamapps\",
        r"\games\",
        r"\epic games\",
        r"\xboxgames\",
        r"\battle.net\",
        r"\windowsapps\microsoft.windows",
        r"\windowsapps\microsoft.sechealth",
        r"\windowsapps\microsoft.xbox",
        r"\windowsapps\microsoft.gaming",
    ]
    .iter()
    .any(|token| full.contains(token))
}

#[cfg(test)]
mod tests {
    use super::super::{Scope, supported};
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn only_the_visible_or_saved_installation_qualifies() {
        let scope = Scope::default();
        let root = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let image = root.join("A").join("Blender.exe");
        let other = root.join("B").join("Blender.exe");
        let mut paths = BTreeSet::new();
        assert!(!scope.discovered(&image, &paths));
        assert!(scope.discovered(&root.join("chrome.exe"), &paths));
        paths.insert(image.clone());
        assert!(scope.discovered(&image, &paths));
        assert!(!scope.discovered(&other, &paths));
        for blocked in [
            root.join("WhiteVPN.exe"),
            root.join("msedgewebview2.exe"),
            PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                .join("System32")
                .join("example.exe"),
        ] {
            paths.insert(blocked.clone());
            assert!(!scope.discovered(&blocked, &paths));
        }
        let isolated = Scope::new(&root, true);
        assert!(!isolated.discovered(&image, &paths));
        assert!(isolated.discovered(&root.join("shiftapp-fixture.exe"), &paths));
    }

    #[test]
    #[ignore = "on-demand read-only measurement on a Windows desktop"]
    fn measure_desktop_catalog() {
        let start = std::time::Instant::now();
        let rows = Scope::default().catalog(&[]).unwrap();
        let extra = rows.iter().filter(|r| !supported(label(&r.path))).count();
        let heavy = rows
            .iter()
            .filter(|r| r.cpu >= 2.0 || r.ram >= 512 * 1024 * 1024)
            .count();
        let processes = rows.iter().map(|r| r.count).sum::<usize>();
        assert!(rows.iter().all(|r| r.count > 0 && r.cpu.is_finite()));
        eprintln!(
            "catalog {:?}, {processes} processes, {} apps, {extra} outside built-in list, {heavy} heavy",
            start.elapsed(),
            rows.len()
        );
    }
    #[test]
    fn ignores_hidden_owned_passive_and_tool_windows() {
        assert!(main_window(true, false, 0));
        assert!(!main_window(false, false, 0));
        assert!(!main_window(true, true, 0));
        for style in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE] {
            assert!(!main_window(true, false, style.0));
        }
    }

    #[test]
    fn ignores_brokers_system_tools_games_and_protection() {
        assert!(eligible(Path::new(r"C:\Tools\Creative\Blender.EXE")));
        for path in [
            r"C:\Tools\Browser\msedgewebview2.exe",
            r"C:\Program Files\WhiteVPN\client.exe",
            r"D:\Tools\ViewerHelper.exe",
            r"D:\Tools\ShiftApp.exe",
            r"D:\Tools\node.exe",
            r"C:\Program Files\Windows Defender\UI.exe",
            r"D:\Games\Game.exe",
            r"D:\Steam\steamapps\common\Example\bin\Run.exe",
            r"C:\Tools\library.dll",
            r"C:\Program Files\WindowsApps\Microsoft.Windows.Shell\Shell.exe",
        ] {
            assert!(!eligible(Path::new(path)), "{path}");
        }
    }
}
