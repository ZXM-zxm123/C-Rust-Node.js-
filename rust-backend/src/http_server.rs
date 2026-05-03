use crate::aggregator::Aggregator;
use crate::filter::SlidingWindowFilter;
use crate::sensor::{AggregatedDataResponse, FilterConfig, SystemStatus};
use crate::storage::Storage;
use crate::validator::{Validator, ViolationStats};
use crate::zmq_receiver::ZmqReceiver;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use parking_lot::RwLock;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{error, info};

pub struct HttpServer {
    port: u16,
    storage: Arc<Storage>,
    aggregator: Arc<Aggregator>,
    filter: Arc<RwLock<SlidingWindowFilter>>,
    validator: Arc<Validator>,
    zmq_receiver: Arc<RwLock<Option<ZmqReceiver>>>,
    running: Arc<RwLock<bool>>,
}

impl HttpServer {
    pub fn new(
        port: u16,
        storage: Arc<Storage>,
        aggregator: Arc<Aggregator>,
        filter: Arc<RwLock<SlidingWindowFilter>>,
        validator: Arc<Validator>,
    ) -> Self {
        Self {
            port,
            storage,
            aggregator,
            filter,
            validator,
            zmq_receiver: Arc::new(RwLock::new(None)),
            running: Arc::new(RwLock::new(false)),
        }
    }

    pub fn set_zmq_receiver(&self, receiver: ZmqReceiver) {
        let mut r = self.zmq_receiver.write();
        *r = Some(receiver);
    }

    pub async fn start(&self) -> Result<(), HttpError> {
        {
            let mut running = self.running.write();
            if *running {
                return Err(HttpError::AlreadyRunning);
            }
            *running = true;
        }

        let addr = SocketAddr::from(([0, 0, 0, 0], self.port));
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| HttpError::BindFailed(e.to_string()))?;

        info!("HTTP server listening on {}", addr);

        let storage = self.storage.clone();
        let aggregator = self.aggregator.clone();
        let filter = self.filter.clone();
        let validator = self.validator.clone();
        let zmq_receiver = self.zmq_receiver.clone();
        let running = self.running.clone();

        loop {
            if !*running.read() {
                break;
            }

            match listener.accept().await {
                Ok((stream, _)) => {
                    let storage = storage.clone();
                    let aggregator = aggregator.clone();
                    let filter = filter.clone();
                    let validator = validator.clone();
                    let zmq_receiver = zmq_receiver.clone();

                    tokio::spawn(async move {
                        let io = TokioIo::new(stream);
                        let service = service_fn(move |req| {
                            handle_request(
                                req,
                                storage.clone(),
                                aggregator.clone(),
                                filter.clone(),
                                validator.clone(),
                                zmq_receiver.clone(),
                            )
                        });

                        if let Err(e) = http1::Builder::new()
                            .serve_connection(io, service)
                            .await
                        {
                            error!("Error serving connection: {}", e);
                        }
                    });
                }
                Err(e) => {
                    error!("Failed to accept connection: {}", e);
                }
            }
        }

        Ok(())
    }

    pub fn stop(&self) {
        let mut running = self.running.write();
        *running = false;
        info!("HTTP server stopping");
    }

    pub fn is_running(&self) -> bool {
        *self.running.read()
    }
}

async fn handle_request(
    req: Request<hyper::body::Incoming>,
    storage: Arc<Storage>,
    aggregator: Arc<Aggregator>,
    filter: Arc<RwLock<SlidingWindowFilter>>,
    validator: Arc<Validator>,
    zmq_receiver: Arc<RwLock<Option<ZmqReceiver>>>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let response = match (req.method(), req.uri().path()) {
        (&Method::GET, "/health") => {
            let zmq_connected = {
                let receiver_guard = zmq_receiver.read();
                receiver_guard.as_ref().map(|r| r.is_running()).unwrap_or(false)
            };

            match storage.get_system_status(zmq_connected) {
                Ok(status) => Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "application/json")
                    .body(Full::new(Bytes::from(serde_json::to_string(&status).unwrap())))
                    .unwrap(),
                Err(_) => Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .body(Full::new(Bytes::from(r#"{"error":"failed to get status"}"#)))
                    .unwrap(),
            }
        }

        (&Method::GET, "/api/aggregations") => {
            let query_string = req.uri().query().unwrap_or("");

            let (from_ms, to_ms) = if query_string.is_empty() {
                (None, None)
            } else {
                let params: std::collections::HashMap<_, _> = query_string
                    .split('&')
                    .filter_map(|s| {
                        let mut parts = s.split('=');
                        Some((parts.next()?, parts.next()?))
                    })
                    .collect();

                (
                    params.get("from").and_then(|s| s.parse::<i64>().ok()),
                    params.get("to").and_then(|s| s.parse::<i64>().ok()),
                )
            };

            let data = if let (Some(from), Some(to)) = (from_ms, to_ms) {
                aggregator.get_aggregations_in_range(from, to)
            } else {
                aggregator.get_all_aggregations()
            };

            let response_data = AggregatedDataResponse {
                data,
                from_timestamp: from_ms,
                to_timestamp: to_ms,
                total_count: 0,
            };

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(serde_json::to_string(&response_data).unwrap())))
                .unwrap()
        }

        (&Method::GET, "/api/pending") => {
            let pending_count = aggregator.get_pending_count();
            let pending_upload = storage.get_pending_upload_count().unwrap_or(0);

            let body = serde_json::json!({
                "pending_aggregations": pending_count,
                "pending_uploads": pending_upload
            });

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(body.to_string())))
                .unwrap()
        }

        (&Method::GET, "/api/filter/config") => {
            let config = filter.read().get_config();

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(serde_json::to_string(&config).unwrap())))
                .unwrap()
        }

        (&Method::PUT, "/api/filter/config") => {
            let whole_body = hyper::body::to_bytes(req.into_body()).await.unwrap();
            let body_str = String::from_utf8(whole_body.to_vec()).unwrap();

            match serde_json::from_str::<FilterConfig>(&body_str) {
                Ok(new_config) => {
                    filter.write().update_config(new_config);

                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Full::new(Bytes::from(r#"{"status":"updated"}"#)))
                        .unwrap()
                }
                Err(_) => Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(Full::new(Bytes::from(r#"{"error":"invalid config"}"#)))
                    .unwrap(),
            }
        }

        (&Method::GET, "/api/stats") => {
            let stats = {
                let receiver_guard = zmq_receiver.read();
                receiver_guard
                    .as_ref()
                    .map(|r| r.get_stats())
            };

            match stats {
                Some(stats) => Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "application/json")
                    .body(Full::new(Bytes::from(serde_json::to_string(&stats).unwrap())))
                    .unwrap(),
                None => Response::builder()
                    .status(StatusCode::SERVICE_UNAVAILABLE)
                    .body(Full::new(Bytes::from(r#"{"error":"receiver not available"}"#)))
                    .unwrap(),
            }
        }

        (&Method::POST, "/api/flush") => {
            let count = {
                let receiver_guard = zmq_receiver.read();
                receiver_guard
                    .as_ref()
                    .map(|r| r.flush_aggregations())
                    .unwrap_or(Ok(0))
            };

            let body = serde_json::json!({
                "flushed_count": count.unwrap_or(0)
            });

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(body.to_string())))
                .unwrap()
        }

        (&Method::POST, "/api/filter/clear") => {
            filter.read().clear_window(None);

            Response::builder()
                .status(StatusCode::OK)
                .body(Full::new(Bytes::from(r#"{"status":"cleared"}"#)))
                .unwrap()
        }

        (&Method::GET, "/api/alarms") => {
            let active_alarms = validator.get_active_alarms();
            let all_alarms = validator.get_all_alarms();
            let stats = validator.get_violation_stats();

            let body = serde_json::json!({
                "active_alarms": active_alarms,
                "all_alarms": all_alarms,
                "stats": stats
            });

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(body.to_string())))
                .unwrap()
        }

        (&Method::GET, "/api/alarms/history") => {
            let history = validator.get_alarm_history();

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(serde_json::to_string(&history).unwrap())))
                .unwrap()
        }

        (&Method::GET, "/api/alarms/stats") => {
            let stats = validator.get_violation_stats();

            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "application/json")
                .body(Full::new(Bytes::from(serde_json::to_string(&stats).unwrap())))
                .unwrap()
        }

        (&Method::POST, "/api/alarms/acknowledge") => {
            let whole_body = hyper::body::to_bytes(req.into_body()).await.unwrap();
            let body_str = String::from_utf8(whole_body.to_vec()).unwrap();

            #[derive(serde::Deserialize)]
            struct AckRequest {
                sensor_id: u32,
            }

            match serde_json::from_str::<AckRequest>(&body_str) {
                Ok(req) => {
                    let success = validator.acknowledge_alarm(req.sensor_id);
                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Full::new(Bytes::from(serde_json::json!({
                            "acknowledged": success
                        }).to_string())))
                        .unwrap()
                }
                Err(_) => Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(Full::new(Bytes::from(r#"{"error":"invalid request"}"#)))
                    .unwrap(),
            }
        }

        (&Method::DELETE, "/api/alarms") => {
            let query_string = req.uri().query().unwrap_or("");

            #[derive(serde::Deserialize)]
            struct DeleteRequest {
                sensor_id: Option<u32>,
            }

            let delete_request = if query_string.is_empty() {
                DeleteRequest { sensor_id: None }
            } else {
                let params: std::collections::HashMap<_, _> = query_string
                    .split('&')
                    .filter_map(|s| {
                        let mut parts = s.split('=');
                        Some((parts.next()?, parts.next()?))
                    })
                    .collect();

                DeleteRequest {
                    sensor_id: params.get("sensor_id").and_then(|s| s.parse::<u32>().ok()),
                }
            };

            if let Some(sensor_id) = delete_request.sensor_id {
                let success = validator.clear_alarm(sensor_id);
                Response::builder()
                    .status(StatusCode::OK)
                    .body(Full::new(Bytes::from(serde_json::json!({
                        "cleared": success
                    }).to_string())))
                    .unwrap()
            } else {
                Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(Full::new(Bytes::from(r#"{"error":"sensor_id required"}"#)))
                    .unwrap()
            }
        }

        _ => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Full::new(Bytes::from(r#"{"error":"not found"}"#)))
            .unwrap(),
    };

    Ok(response)
}

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("Server already running")]
    AlreadyRunning,

    #[error("Failed to bind: {0}")]
    BindFailed(String),
}