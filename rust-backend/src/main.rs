mod sensor;
mod validator;
mod filter;
mod aggregator;
mod storage;
mod zmq_receiver;
mod http_server;

use aggregator::Aggregator;
use filter::SlidingWindowFilter;
use http_server::HttpServer;
use parking_lot::RwLock;
use sensor::FilterConfig;
use std::sync::Arc;
use std::time::Duration;
use storage::Storage;
use validator::Validator;
use zmq_receiver::ZmqReceiver;

use tracing::{error, info, Level};
use tracing_subscriber::FmtSubscriber;

fn setup_logging() {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .finish();

    tracing::subscriber::set_global_default(subscriber)
        .expect("Failed to set tracing subscriber");
}

#[derive(clap::Parser)]
#[command(name = "rust-backend")]
#[command(about = "Rust backend for IoT sensor data processing", long_about = None)]
struct Args {
    #[arg(long, default_value = "tcp://127.0.0.1:5555")]
    zmq_address: String,

    #[arg(long, default_value = "3000")]
    http_port: u16,

    #[arg(long, default_value = "sensor_data.db")]
    database_path: String,

    #[arg(long, default_value = "false")]
    use_push: bool,

    #[arg(long, default_value = "10")]
    filter_window_size: usize,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    setup_logging();

    let args = Args::parse();

    info!("Starting Rust Backend");
    info!("ZMQ Address: {}", args.zmq_address);
    info!("HTTP Port: {}", args.http_port);
    info!("Database: {}", args.database_path);

    let storage = Arc::new(
        Storage::new(&args.database_path)
            .map_err(|e| format!("Failed to initialize storage: {}", e))?
    );

    let validator = Arc::new(Validator::new());

    let filter_config = FilterConfig {
        window_size: args.filter_window_size,
        outlier_threshold_std_dev: 2.5,
        enable_outlier_removal: true,
    };
    let filter = Arc::new(RwLock::new(SlidingWindowFilter::new(filter_config)));

    let aggregator = Arc::new(Aggregator::new());

    let http_server = Arc::new(HttpServer::new(
        args.http_port,
        storage.clone(),
        aggregator.clone(),
        filter.clone(),
        validator.clone(),
    ));

    let mut zmq_receiver = ZmqReceiver::new(
        &args.zmq_address,
        validator.clone(),
        filter.clone(),
        aggregator.clone(),
        storage.clone(),
    );

    if args.use_push {
        zmq_receiver.connect()?;
    } else {
        zmq_receiver.bind()?;
    }
    zmq_receiver.start();

    http_server.set_zmq_receiver(zmq_receiver);

    let server_handle = {
        let http_server = http_server.clone();
        tokio::spawn(async move {
            if let Err(e) = http_server.start().await {
                error!("HTTP server error: {}", e);
            }
        })
    };

    let flush_handle = {
        let storage = storage.clone();
        let aggregator = aggregator.clone();
        let zmq_receiver_ref = Arc::new(RwLock::new(None));
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(60));
            loop {
                interval.tick().await;

                let receiver_guard = zmq_receiver_ref.read();
                if let Some(ref receiver) = *receiver_guard {
                    if let Err(e) = receiver.flush_aggregations() {
                        error!("Failed to flush aggregations: {}", e);
                    }
                }
            }
        })
    };

    let stats_handle = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let pending = aggregator.get_pending_count();
            let stats = storage.get_system_status(true);
            match stats {
                Ok(s) => {
                    info!(
                        "System status: {} readings ({} validated, {} filtered), {} aggregations pending",
                        s.total_readings_received,
                        s.total_readings_validated,
                        s.total_readings_filtered,
                        pending
                    );
                }
                Err(e) => {
                    error!("Failed to get system status: {}", e);
                }
            }
        }
    });

    tokio::signal::ctrl_c().await?;
    info!("Received shutdown signal");

    http_server.stop();
    zmq_receiver.stop();

    let _ = server_handle.await;
    let _ = flush_handle.await;
    let _ = stats_handle.await;

    info!("Shutdown complete");
    Ok(())
}