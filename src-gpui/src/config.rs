//! Command line options and the folders the wrapper reads from and writes to.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "Risuai";

pub const HELP: &str = "\
Risuai desktop wrapper (GPUI native chat screen + webview)

USAGE:
    risuai-gpui [OPTIONS]

OPTIONS:
    --dist <DIR>        Built web UI to serve (the output of `pnpm build`).
                        [env: RISU_GPUI_DIST]
    --data-dir <DIR>    Where the wrapper keeps its own state and the webview profile.
                        [env: RISU_GPUI_DATA_DIR]
    --save-dir <DIR>    Where Risuai data is stored. Uses the same layout as the Node
                        server's `save` folder, so an existing one can be opened directly.
                        Defaults to <data-dir>/save.  [env: RISU_GPUI_SAVE_DIR]
    --port <PORT>       Port of the local backend on 127.0.0.1. By default the port
                        chosen on first launch is reused, so the page keeps the same
                        origin and its browser storage.  [env: RISU_GPUI_PORT]
    --devtools          Enable the webview's developer tools.
    --server-only       Run only the local backend and print a one-time link that opens
                        it in a regular browser. Useful for debugging.
    -h, --help          Print this help.
    -V, --version       Print the version.
";

#[derive(Debug, Clone)]
pub struct Config {
    /// Folder holding `index.html` of the built web UI. `None` when no build was found,
    /// in which case the window explains how to make one.
    pub dist_dir: Option<PathBuf>,
    /// Folders searched for the build, kept for the error message.
    pub dist_candidates: Vec<PathBuf>,
    pub data_dir: PathBuf,
    pub save_dir: PathBuf,
    pub webview_dir: PathBuf,
    /// Port given on the command line or in the environment.
    pub port: Option<u16>,
    pub devtools: bool,
    pub server_only: bool,
}

pub enum Command {
    Run(Config),
    Help,
    Version,
}

impl Config {
    pub fn from_env() -> Result<Command> {
        Self::parse(std::env::args_os().skip(1), |key| std::env::var_os(key))
    }

    fn parse(
        args: impl IntoIterator<Item = OsString>,
        env: impl Fn(&str) -> Option<OsString>,
    ) -> Result<Command> {
        let mut dist = env("RISU_GPUI_DIST").map(PathBuf::from);
        let mut data_dir = env("RISU_GPUI_DATA_DIR").map(PathBuf::from);
        let mut save_dir = env("RISU_GPUI_SAVE_DIR").map(PathBuf::from);
        let mut port = match env("RISU_GPUI_PORT") {
            Some(value) => Some(parse_port(&value.to_string_lossy())?),
            None => None,
        };
        let mut devtools = cfg!(debug_assertions);
        let mut server_only = false;

        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let arg = arg.to_string_lossy().into_owned();
            let (name, inline_value) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => {
                    (name.to_string(), Some(value.to_string()))
                }
                _ => (arg.clone(), None),
            };
            let mut value = |name: &str| -> Result<String> {
                match inline_value.clone() {
                    Some(value) => Ok(value),
                    None => args
                        .next()
                        .map(|v| v.to_string_lossy().into_owned())
                        .with_context(|| format!("{name} needs a value")),
                }
            };
            match name.as_str() {
                "--dist" => dist = Some(PathBuf::from(value("--dist")?)),
                "--data-dir" => data_dir = Some(PathBuf::from(value("--data-dir")?)),
                "--save-dir" => save_dir = Some(PathBuf::from(value("--save-dir")?)),
                "--port" => port = Some(parse_port(&value("--port")?)?),
                "--devtools" => devtools = true,
                "--server-only" => server_only = true,
                "-h" | "--help" => return Ok(Command::Help),
                "-V" | "--version" => return Ok(Command::Version),
                // macOS passes this when an app is started from Finder
                other if other.starts_with("-psn_") => {}
                other => bail!("Unknown argument: {other}\n\n{HELP}"),
            }
        }

        let data_dir = match data_dir {
            Some(dir) => dir,
            None => default_data_dir()?,
        };
        let save_dir = save_dir.unwrap_or_else(|| data_dir.join("save"));
        let webview_dir = data_dir.join("webview");

        let dist_candidates = match dist {
            Some(dir) => vec![dir],
            None => default_dist_candidates(),
        };
        let dist_dir = dist_candidates
            .iter()
            .find(|dir| dir.join("index.html").is_file())
            .map(|dir| dir.canonicalize().unwrap_or_else(|_| dir.clone()));

        Ok(Command::Run(Config {
            dist_dir,
            dist_candidates,
            data_dir,
            save_dir,
            webview_dir,
            port,
            devtools,
            server_only,
        }))
    }

    pub fn create_dirs(&self) -> Result<()> {
        for dir in [&self.data_dir, &self.save_dir, &self.webview_dir] {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Could not create {}", dir.display()))?;
        }
        Ok(())
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join("gpui-state.json")
    }

    pub fn load_state(&self) -> State {
        std::fs::read(self.state_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_state(&self, state: &State) {
        let result = serde_json::to_vec_pretty(state)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| Ok(std::fs::write(self.state_path(), bytes)?));
        if let Err(error) = result {
            log::warn!("Could not save {}: {error}", self.state_path().display());
        }
    }
}

/// Small bits of state kept between launches.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct State {
    /// The port the backend listened on last time. Reusing it keeps the page's origin,
    /// and with it the webview's localStorage and IndexedDB, the same between launches.
    pub port: Option<u16>,
    /// Whether the chat is shown with the native screen (the default) or the web UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_ui: Option<bool>,
}

fn parse_port(value: &str) -> Result<u16> {
    value
        .trim()
        .parse::<u16>()
        .with_context(|| format!("Invalid port: {value}"))
}

fn default_data_dir() -> Result<PathBuf> {
    directories::ProjectDirs::from("co", "aiclient", "RisuAI-GPUI")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .context("Could not find a folder for application data. Pass --data-dir.")
}

/// Where a build of the web UI is looked for, in order.
fn default_dist_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        // Next to the binary, as in a zip or installer layout
        candidates.push(exe_dir.join("dist"));
        // Inside a macOS app bundle: Contents/MacOS/risuai-gpui -> Contents/Resources/dist
        candidates.push(exe_dir.join("../Resources/dist"));
        // A Unix install: bin/risuai-gpui -> share/risuai-gpui/dist
        candidates.push(exe_dir.join("../share/risuai-gpui/dist"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("dist"));
    }
    // The repository's own build, for `cargo run` during development
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist"));
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env: &[(&str, &str)]) -> Result<Command> {
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::parse(args.iter().map(OsString::from), move |key| {
            env.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| OsString::from(v))
        })
    }

    fn config(args: &[&str], env: &[(&str, &str)]) -> Config {
        match parse(args, env).unwrap() {
            Command::Run(config) => config,
            _ => panic!("expected a run command"),
        }
    }

    #[test]
    fn arguments_override_environment() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<html></html>").unwrap();
        let dist = dir.path().to_string_lossy().into_owned();
        let config = config(
            &[
                "--dist",
                &dist,
                "--port=7000",
                "--data-dir",
                "/tmp/risu-data",
            ],
            &[
                ("RISU_GPUI_PORT", "6000"),
                ("RISU_GPUI_DATA_DIR", "/elsewhere"),
            ],
        );
        assert_eq!(config.port, Some(7000));
        assert_eq!(config.data_dir, PathBuf::from("/tmp/risu-data"));
        assert_eq!(config.save_dir, PathBuf::from("/tmp/risu-data/save"));
        assert_eq!(config.dist_dir, Some(dir.path().canonicalize().unwrap()));
    }

    #[test]
    fn missing_build_is_reported_not_fatal() {
        let config = config(
            &["--dist", "/definitely/not/here", "--data-dir", "/tmp/x"],
            &[],
        );
        assert!(config.dist_dir.is_none());
        assert_eq!(
            config.dist_candidates,
            vec![PathBuf::from("/definitely/not/here")]
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&["--port", "99999", "--data-dir", "/tmp/x"], &[]).is_err());
        assert!(parse(&["--wat", "--data-dir", "/tmp/x"], &[]).is_err());
        assert!(parse(&["--dist"], &[]).is_err());
        assert!(matches!(parse(&["--help"], &[]).unwrap(), Command::Help));
    }
}
