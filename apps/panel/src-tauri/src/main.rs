#![windows_subsystem = "windows"]
mod lifetime;
mod link;
mod picker;

use link::Link;
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};

struct Test {
    dir: PathBuf,
    number: u64,
}

impl Test {
    fn marker(
        &self,
        name: &str,
        window: &WebviewWindow,
        error: Option<&str>,
    ) -> Result<(), String> {
        eprintln!("Marker {name}");
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let file = self.dir.join(format!("panel-{name}-{}.json", self.number));
        let tmp = file.with_extension("tmp");
        let data = json!({"pid":std::process::id(),"hwnd":hwnd,"error":error});
        fs::write(&tmp, data.to_string())
            .and_then(|_| fs::rename(&tmp, file))
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
async fn panel(
    window: WebviewWindow,
    link: tauri::State<'_, Link>,
    test: tauri::State<'_, Option<Test>>,
    request: Value,
) -> Result<Value, String> {
    if let Some(kind @ ("painted" | "loaded")) = request["kind"].as_str() {
        if let Some(probe) = test.inner() {
            probe.marker(
                if kind == "painted" { "paint" } else { "load" },
                &window,
                request["error"].as_str(),
            )?;
        }
        return Ok(Value::Null);
    }
    if request["kind"] == "pickgame" {
        if test.inner().is_some() {
            return Ok(Value::Null);
        }
        let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        return tauri::async_runtime::spawn_blocking(move || picker::choose(owner))
            .await
            .map_err(|e| e.to_string())?;
    }
    let link = link.inner().clone();
    tauri::async_runtime::spawn_blocking(move || link.call(request))
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    let Some(dir) = env::var_os("SHIFTAPP_PANEL_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        return;
    };
    let test = env::var("SHIFTAPP_PANEL_TEST")
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
        .map(|number| Test {
            dir: dir.clone(),
            number,
        });
    let testing = test.is_some();
    let start = std::time::Instant::now();
    let job = lifetime::begin()
        .inspect_err(|e| eprintln!("Runtime job: {e}"))
        .ok();
    if testing {
        eprintln!("Started {:?}", start.elapsed());
    }
    let application = tauri::Builder::default()
        .manage(test)
        .invoke_handler(tauri::generate_handler![panel])
        .setup(move |app| {
            app.manage(Link::connect(app.handle().clone()));
            let config = &app.config().app.windows[0];
            let make_window = |profile: &str| -> tauri::Result<_> {
                let mut builder = WebviewWindowBuilder::from_config(app, config)?
                    .data_directory(dir.join(profile))
                    .disable_drag_drop_handler()
                    .on_navigation(|url| {
                        matches!(url.host_str(), Some("tauri.localhost"))
                            && matches!(url.scheme(), "http" | "https")
                    });
                if let Some(m) = app.primary_monitor()? {
                    let size = m.work_area().size.to_logical::<f64>(m.scale_factor());
                    builder = builder
                        .inner_size(config.width.min(size.width), config.height.min(size.height))
                        .center();
                }
                if testing {
                    builder = builder.skip_taskbar(true).focused(false);
                }
                if testing {
                    eprintln!("Builder {:?}", start.elapsed());
                }
                builder.build()
            };
            // Windows can keep an Edge profile busy briefly after the window
            // has closed. Only retry that specific error, with bounded storage.
            let mut result = make_window("WebView2");
            for slot in 1..=3 {
                match &result {
                    Err(e) if e.to_string().contains("0x800700AA") => {
                        if testing {
                            eprintln!("Profile busy, trying slot {slot}");
                        }
                        result = make_window(&format!("WebView2-{slot}"));
                    }
                    _ => break,
                }
            }
            let window = result?;
            if testing {
                eprintln!("WebView {:?}", start.elapsed());
            }
            if testing {
                // Keep the actual WebView visible without activating it or
                // sending global input to the user's desktop during benchmarks.
                use windows::Win32::UI::WindowsAndMessaging::*;
                // SAFETY: this is our own window, created on this UI thread.
                unsafe {
                    SetWindowPos(
                        window.hwnd()?,
                        Some(HWND_BOTTOM),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )?;
                }
            } else {
                window.show()?;
                window.set_focus()?;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("ShiftApp panel");
    let code = application.run_return(|_, _| {});
    if testing {
        eprintln!("Closed {:?}", start.elapsed());
    }
    if let Some(job) = &job {
        lifetime::finish(job);
    }
    // Windows closes the job handle as part of exit, after UI teardown.
    std::process::exit(code);
}
