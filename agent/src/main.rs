//! RBay agent: metrics and opt-in workspace, console and Docker over loopback HTTP.

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
compile_error!("rbay-agent supports macOS and Linux only");

mod api;
mod config;
mod counters;
mod docker;
mod history;
mod library;
mod platform;
mod sampler;
mod site;
mod site_api;
mod storage;
mod traffic;
mod web;
mod workspace_api;

use std::net::Ipv4Addr;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use config::Config;
use tokio::signal::unix::{SignalKind, signal};

fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("rbay-agent: {message}");
            return ExitCode::from(2);
        }
    };
    match run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("rbay-agent: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(config: Config) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start runtime: {e}"))?;

    runtime.block_on(async move {
        // The address is fixed on purpose: remote access goes through an SSH tunnel.
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, config.port))
            .await
            .map_err(|e| format!("cannot listen on 127.0.0.1:{}: {e}", config.port))?;

        let (disks, disk_updates) = std::sync::mpsc::channel();
        let storage = Arc::new(Mutex::new(storage::root_only()));
        storage::spawn(storage.clone(), disks)?;
        let metrics = sampler::spawn(disk_updates)?;
        let containers = Arc::new(docker::Containers::new(config.manage));
        if config.docker {
            tokio::spawn(containers.clone().poll());
        }

        let workspace = config
            .files_root
            .as_deref()
            .map(|root| library::Workspace::open(root, config.files_write).map(Arc::new))
            .transpose()
            .map_err(|e| format!("RBAY_FILES_ROOT is not a usable workspace: {e:?}"))?;
        let site = config
            .site
            .as_deref()
            .map(|path| site::Site::open(path, config.files_write).map(Arc::new))
            .transpose()
            .map_err(|e| format!("RBAY_SITE: {e}"))?;
        let app = api::router(api::AppState {
            site,
            web: config.web,
            workspace,
            token: Arc::new(config.token),
            services: Arc::new(config.services),
            metrics,
            storage,
            containers,
        });

        let mut terminate =
            signal(SignalKind::terminate()).map_err(|e| format!("cannot handle SIGTERM: {e}"))?;
        eprintln!("rbay-agent: listening on http://127.0.0.1:{}", config.port);
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            })
            .await
            .map_err(|e| format!("server error: {e}"))
    })
}
