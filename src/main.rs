// [LAYER: UI]
//! Dreambees Omega server entrypoint.

use std::path::PathBuf;

use dreambees_omega::{api::build_router, build_store_service};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mut host = std::env::var("DREAMBEES_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let mut port: u16 = std::env::var("DREAMBEES_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);
    let mut data_dir: Option<PathBuf> = std::env::var("DREAMBEES_DATA_DIR")
        .ok()
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(".dreambees-local")));

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "serve" => {}
            "--host" if i + 1 < args.len() => {
                host = args[i + 1].clone();
                i += 1;
            }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1].parse().unwrap_or(8787);
                i += 1;
            }
            "--data-dir" if i + 1 < args.len() => {
                data_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--in-memory" => {
                data_dir = None;
            }
            _ => {}
        }
        i += 1;
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    rt.block_on(async move {
        if std::env::var("DREAMBEES_ADMIN_PASSWORD").is_err() {
            eprintln!(
                "WARNING: DREAMBEES_ADMIN_PASSWORD is not set; using default dev admin password."
            );
        }
        let store = build_store_service(data_dir.as_deref())?;
        let app = build_router(store);
        let addr = format!("{host}:{port}");
        let listener = tokio::net::TcpListener::bind(&addr).await?;
        println!("Dreambees Omega listening on http://{addr}");
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}
