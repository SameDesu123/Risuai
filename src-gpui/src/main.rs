//! RisuAI desktop wrapper: a GPUI window hosting the OS webview, backed by a local
//! server that implements the API of RisuAI's Node server.

// No console window next to the app on Windows release builds
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod config;
mod server;
mod webview;

use std::fs::{File, TryLockError};
use std::process::ExitCode;

use anyhow::{Context as _, Result};

use crate::app::Launch;
use crate::config::{Command, Config, HELP};
use crate::server::{Backend, BackendOptions};

fn main() -> ExitCode {
    // Before any thread exists, as changing the environment later is unsound
    #[cfg(target_os = "linux")]
    prepare_linux_environment();

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = match Config::from_env() {
        Ok(Command::Run(config)) => config,
        Ok(Command::Help) => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            println!("risuai-gpui {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::from(2);
        }
    };

    match run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(config: Config) -> Result<()> {
    #[cfg(target_os = "linux")]
    if !config.server_only {
        let has_display = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
        anyhow::ensure!(
            has_display,
            "No X11 display found (DISPLAY is not set). The window needs X11 or XWayland; \
             use --server-only to open RisuAI in a browser instead."
        );
        gtk::init().context("Could not initialize GTK, which the webview needs")?;
    }

    config.create_dirs()?;

    // Two copies writing the same save folder would overwrite each other's data
    let _instance_lock = match lock_instance(&config) {
        Ok(lock) => lock,
        Err(error) => {
            if config.server_only {
                return Err(error);
            }
            app::run(Launch::Error {
                title: "RisuAI is already running".into(),
                details: vec![
                    format!("{error:#}"),
                    "Close the other window first, or pass a different --data-dir.".into(),
                ],
            });
            return Ok(());
        }
    };

    let Some(dist_dir) = config.dist_dir.clone() else {
        let mut details = vec![
            "Build it with `pnpm install && pnpm build` in the repository,".to_string(),
            "or pass the folder with --dist <DIR>. Looked in:".to_string(),
        ];
        details.extend(
            config
                .dist_candidates
                .iter()
                .map(|dir| format!("  {}", dir.display())),
        );
        if config.server_only {
            anyhow::bail!("The web UI has not been built.\n{}", details.join("\n"));
        }
        app::run(Launch::Error {
            title: "The web UI has not been built".into(),
            details,
        });
        return Ok(());
    };
    log::info!("Serving the web UI from {}", dist_dir.display());
    log::info!("Saving data in {}", config.save_dir.display());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("risuai-backend")
        .build()
        .context("Could not start the async runtime")?;

    let mut state = config.load_state();
    let (backend, listener) = runtime.block_on(Backend::bind(BackendOptions {
        dist_dir: Some(dist_dir),
        save_dir: config.save_dir.clone(),
        port: config.port,
        preferred_port: state.port,
        legal_configured: std::env::var("VITE_RISU_LEGAL_CONFIGURED")
            .is_ok_and(|value| value.trim().eq_ignore_ascii_case("true")),
    }))?;
    // Keep the first port for good, so the page's origin does not change
    if config.port.is_none() && state.port.is_none() {
        state.port = Some(backend.port());
        config.save_state(&state);
    }
    log::info!("Backend listening on {}", backend.origin());

    let server = backend.clone();
    runtime.spawn(async move {
        if let Err(error) = server.serve(listener).await {
            log::error!("The backend stopped: {error}");
        }
    });

    if config.server_only {
        println!("Open this link in a browser to use RisuAI (it works once):");
        println!("{}", backend.launch_url());
        runtime.block_on(std::future::pending::<()>());
        return Ok(());
    }

    app::run(Launch::App {
        url: backend.launch_url(),
        webview_dir: config.webview_dir.clone(),
        devtools: config.devtools,
    });

    // Let in-flight writes finish rather than cutting them off
    runtime.shutdown_timeout(std::time::Duration::from_secs(5));
    Ok(())
}

fn lock_instance(config: &Config) -> Result<File> {
    let path = config.data_dir.join("instance.lock");
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("Could not open {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            anyhow::bail!("Another copy is using {}", config.data_dir.display())
        }
        Err(TryLockError::Error(error)) => {
            // Some file systems do not support locks; carry on without one
            log::warn!("Could not lock {}: {error}", path.display());
            Ok(file)
        }
    }
}

#[cfg(target_os = "linux")]
fn prepare_linux_environment() {
    // SAFETY: called first thing in main, while the process has a single thread.
    unsafe {
        // The webview is embedded into GPUI's X11 window, so GTK has to use X11 too,
        // also on a Wayland session (through XWayland)
        std::env::set_var("GDK_BACKEND", "x11");
    }
}
