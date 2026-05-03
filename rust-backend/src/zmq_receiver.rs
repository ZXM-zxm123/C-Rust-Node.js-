use crate::sensor::SensorReading;
use crate::validator::Validator;
use crate::filter::SlidingWindowFilter;
use crate::aggregator::Aggregator;
use crate::storage::Storage;
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{debug, error, info, warn};
use zmq::{Context, Socket, SocketType};

pub struct ZmqReceiver {
    context: Context,
    socket: Option<Socket>,
    address: String,
    running: Arc<AtomicBool>,
    validator: Arc<Validator>,
    filter: Arc<RwLock<SlidingWindowFilter>>,
    aggregator: Arc<Aggregator>,
    storage: Arc<Storage>,
    received_count: Arc<RwLock<u64>>,
    error_count: Arc<RwLock<u64>>,
}

impl ZmqReceiver {
    pub fn new(
        address: &str,
        validator: Arc<Validator>,
        filter: Arc<RwLock<SlidingWindowFilter>>,
        aggregator: Arc<Aggregator>,
        storage: Arc<Storage>,
    ) -> Self {
        Self {
            context: Context::new(),
            socket: None,
            address: address.to_string(),
            running: Arc::new(AtomicBool::new(false)),
            validator,
            filter,
            aggregator,
            storage,
            received_count: Arc::new(RwLock::new(0)),
            error_count: Arc::new(RwLock::new(0)),
        }
    }

    pub fn connect(&mut self) -> Result<(), ZmqError> {
        let socket = self
            .context
            .socket(SocketType::PULL)
            .map_err(|e| ZmqError::ConnectionFailed(e.to_string()))?;

        socket
            .set_rcvtimeo(1000)
            .map_err(|e| ZmqError::ConfigurationFailed(e.to_string()))?;

        socket
            .connect(&self.address)
            .map_err(|e| ZmqError::ConnectionFailed(e.to_string()))?;

        self.socket = Some(socket);
        info!("Connected to ZMQ at {}", self.address);

        Ok(())
    }

    pub fn bind(&mut self) -> Result<(), ZmqError> {
        let socket = self
            .context
            .socket(SocketType::PULL)
            .map_err(|e| ZmqError::ConnectionFailed(e.to_string()))?;

        socket
            .set_rcvtimeo(1000)
            .map_err(|e| ZmqError::ConfigurationFailed(e.to_string()))?;

        socket
            .bind(&self.address)
            .map_err(|e| ZmqError::BindFailed(e.to_string()))?;

        self.socket = Some(socket);
        info!("Bound to ZMQ at {}", self.address);

        Ok(())
    }

    pub fn start(&mut self) {
        self.running.store(true, Ordering::SeqCst);
        info!("ZMQ receiver started");
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        info!("ZMQ receiver stopped");
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn receive_once(&mut self) -> Result<Vec<SensorReading>, ZmqError> {
        let socket = self.socket.as_mut().ok_or(ZmqError::NotConnected)?;

        let msg = socket
            .recv_string(0)
            .map_err(|e| ZmqError::ReceiveFailed(e.to_string()))?;

        match msg {
            Some(data) => {
                let readings = self.parse_message(&data)?;
                {
                    let mut count = self.received_count.write();
                    *count += readings.len() as u64;
                }
                Ok(readings)
            }
            None => Err(ZmqError::Timeout),
        }
    }

    fn parse_message(&self, data: &str) -> Result<Vec<SensorReading>, ZmqError> {
        let mut readings = Vec::new();

        let readings_data = if data.contains(';') {
            data.split(';').collect::<Vec<_>>()
        } else {
            vec![data]
        };

        for reading_str in readings_data {
            let parts: Vec<&str> = reading_str.trim().split(',').collect();

            if parts.len() != 4 {
                warn!("Invalid reading format: {}", reading_str);
                {
                    let mut errors = self.error_count.write();
                    *errors += 1;
                }
                continue;
            }

            let sensor_id: u32 = match parts[0].parse() {
                Ok(id) => id,
                Err(_) => {
                    warn!("Invalid sensor_id: {}", parts[0]);
                    continue;
                }
            };

            let timestamp_ms: i64 = match parts[1].parse() {
                Ok(ts) => ts,
                Err(_) => {
                    warn!("Invalid timestamp: {}", parts[1]);
                    continue;
                }
            };

            let value: f64 = match parts[2].parse() {
                Ok(v) => v,
                Err(_) => {
                    warn!("Invalid value: {}", parts[2]);
                    continue;
                }
            };

            let quality: u8 = match parts[3].parse() {
                Ok(q) => q,
                Err(_) => {
                    warn!("Invalid quality: {}", parts[3]);
                    continue;
                }
            };

            readings.push(SensorReading::new(sensor_id, timestamp_ms, value, quality));
        }

        Ok(readings)
    }

    pub fn process_message(&self, data: &str) -> Result<usize, ZmqError> {
        let readings = self.parse_message(data)?;
        self.process_readings(&readings)
    }

    pub fn process_readings(&self, readings: &[SensorReading]) -> Result<usize, ZmqError> {
        let mut processed = 0;

        for reading in readings {
            let mut reading = reading.clone();

            let validation_result = self.validator.validate(&mut reading);
            if !validation_result.valid {
                debug!(
                    "Reading from sensor {} failed validation: {:?}",
                    reading.sensor_id, validation_result.errors
                );
                continue;
            }

            if let Some(filtered) = self.filter.read().filter(&reading) {
                reading.filtered_value = Some(filtered);
            }

            if let Err(e) = self.storage.store_reading(&reading) {
                error!("Failed to store reading: {}", e);
                continue;
            }

            self.aggregator.add_reading(&reading);
            processed += 1;
        }

        Ok(processed)
    }

    pub fn get_stats(&self) -> ReceiverStats {
        ReceiverStats {
            received_count: *self.received_count.read(),
            error_count: *self.error_count.read(),
            pending_aggregations: self.aggregator.get_pending_count(),
        }
    }

    pub fn flush_aggregations(&self) -> Result<usize, ZmqError> {
        let ready = self.aggregator.get_ready_aggregations();
        let mut count = 0;

        for data in &ready {
            if let Err(e) = self.storage.store_aggregation(data) {
                error!("Failed to store aggregation: {}", e);
            } else {
                count += 1;
            }
        }

        info!("Flushed {} aggregations to storage", count);
        Ok(count)
    }
}

#[derive(Debug, Clone)]
pub struct ReceiverStats {
    pub received_count: u64,
    pub error_count: u64,
    pub pending_aggregations: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum ZmqError {
    #[error("Not connected")]
    NotConnected,

    #[error("Failed to connect: {0}")]
    ConnectionFailed(String),

    #[error("Failed to bind: {0}")]
    BindFailed(String),

    #[error("Failed to configure socket: {0}")]
    ConfigurationFailed(String),

    #[error("Failed to receive message: {0}")]
    ReceiveFailed(String),

    #[error("Timeout while waiting for message")]
    Timeout,

    #[error("Failed to parse message: {0}")]
    ParseError(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_reading() {
        let storage = Storage::new_in_memory().unwrap();
        let validator = Arc::new(Validator::new());
        let filter = Arc::new(RwLock::new(SlidingWindowFilter::default()));
        let aggregator = Arc::new(Aggregator::new());

        let receiver = ZmqReceiver::new(
            "tcp://127.0.0.1:5555",
            validator,
            filter,
            aggregator,
            Arc::new(storage),
        );

        let result = receiver.parse_message("0,1000000,25.5,100");
        assert!(result.is_ok());
        let readings = result.unwrap();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].sensor_id, 0);
        assert_eq!(readings[0].value, 25.5);
    }
}