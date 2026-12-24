//! Classify the executable and script entry point, never a substring of an argument.
use std::path::Path;

pub(super) fn candidate(exe: &str) -> bool {
    matches!(
        exe,
        "node.exe"
            | "cargo.exe"
            | "rustc.exe"
            | "esbuild.exe"
            | "vite.exe"
            | "cl.exe"
            | "msbuild.exe"
            | "cmake.exe"
            | "ninja.exe"
            | "tsc.exe"
            | "jest.exe"
            | "vitest.exe"
    )
}

fn script(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}

pub(super) fn matches(exe: &str, command: &str) -> bool {
    // Stop at the runner's arguments. In particular, --eval text, project names
    // and flags passed to a dev server are never sufficient to identify a test.
    let line = command.to_ascii_lowercase().replace('/', "\\");
    let mut rest = line.trim_start();
    let mut next = || {
        let (word, tail) = match rest.strip_prefix('"') {
            Some(s) => s.split_once('"').unwrap_or_default(),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        rest = tail.trim_start();
        word
    };
    next();
    let mut first = next();
    match exe {
        "rustc.exe" | "cl.exe" | "msbuild.exe" | "ninja.exe" | "tsc.exe" => true,
        "cmake.exe" => first == "--build",
        "esbuild.exe" => !first.starts_with("--serve"),
        "vite.exe" => first == "build",
        "jest.exe" | "vitest.exe" => first != "dev",
        "cargo.exe" => matches!(
            first,
            "build" | "b" | "test" | "t" | "check" | "clippy" | "bench"
        ),
        "node.exe" => {
            loop {
                match first {
                    "--enable-source-maps"
                    | "--no-warnings"
                    | "--experimental-vm-modules"
                    | "--no-deprecation"
                    | "--experimental-strip-types" => {}
                    "--conditions" | "-C" | "--import" | "--require" | "-r" => {
                        next();
                    }
                    flag if [
                        "--max-old-space-size=",
                        "--conditions=",
                        "--import=",
                        "--require=",
                    ]
                    .iter()
                    .any(|prefix| flag.starts_with(prefix)) => {}
                    _ => break,
                }
                first = next();
            }
            if first == "--test" {
                return true;
            }
            if first.starts_with('-') {
                return false;
            }
            let arg = next();
            match script(first) {
                "vitest" | "jest" | "jest-cli" | "tsc" | "mocha" | "_mocha" | "vue-tsc" => true,
                "vite" | "next" | "nuxt" => arg == "build",
                "webpack" | "webpack-cli" | "rollup" | "esbuild" => !matches!(arg, "serve" | "dev"),
                "cli"
                    if first.contains("\\playwright\\")
                        || first.contains("\\@playwright\\test\\") =>
                {
                    arg == "test"
                }
                "npm-cli" | "pnpm" | "yarn" | "turbo" | "nx" => {
                    let cmd = if matches!(arg, "run" | "run-script") {
                        next()
                    } else {
                        arg
                    };
                    matches!(
                        cmd.split(':').next(),
                        Some("test" | "build" | "e2e" | "typecheck")
                    )
                }
                _ => [
                    "\\tinypool\\dist\\entry\\process.js",
                    "\\jest-worker\\build\\workers\\processchild.js",
                    "\\playwright\\lib\\common\\process.js",
                    "\\playwright\\lib\\worker\\workerprocess.js",
                    "\\next\\dist\\compiled\\jest-worker\\processchild.js",
                ]
                .iter()
                .any(|path| first.ends_with(path)),
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_and_test_entrypoints() {
        for line in [
            r#""C:\Program Files\node.exe" "D:\my work\node_modules\vitest\vitest.mjs" run"#,
            r"node --conditions=node C:\tmp\tinypool\dist\entry\process.js",
            "node --test a.js",
            "node --conditions node --conditions development --require hook.js ./tinypool/dist/entry/process.js",
            "node npm-cli.js run build:win",
            "node pnpm.cjs test",
            "node next build",
            "node vite.js build",
            "node ./node_modules/playwright/cli.js test",
            "node ./node_modules/jest-worker/build/workers/processChild.js",
        ] {
            assert!(matches("node.exe", line), "{line}");
        }
        assert!(matches("cargo.exe", "cargo test"));
        assert!(matches("rustc.exe", "rustc --crate-name core"));
    }

    #[test]
    fn rejects_unrelated_servers_and_argument_substrings() {
        for line in [
            "node server.js test",
            "node --import vitest.mjs server.js",
            "node vite.js dev",
            "node app.js --test",
            "node C:/vitest/server.js",
            "node npm-cli.js run dev",
            "node test-server.js",
            "node -e \"require('vitest')\"",
            "node ./node_modules/playwright/cli.js codegen",
            "node --inspect app.js build",
            "node cli.js test",
        ] {
            assert!(!matches("node.exe", line), "{line}");
        }
        assert!(!matches("cargo.exe", "cargo run"));
        assert!(!candidate("chrome.exe"));
        assert!(!candidate("seefactory-editor-v42.exe"));
    }
}
