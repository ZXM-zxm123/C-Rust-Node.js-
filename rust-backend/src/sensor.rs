use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorQuality {
    Good = 100,
    Fair = 75,
    Poor = 50,
    Bad = 25,
}

impl From<u8> for SensorQuality {
    fn from(value: u8) -> Self {
        match value {
            0..=25 => SensorQuality::Bad,
            26..=50 => SensorQuality::Poor,
            51..=75 => SensorQuality::Fair,
            _ => SensorQuality::Good,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorReading {
    pub sensor_id: u32,
    pub timestamp_ms: i64,
    pub value: f64,
    pub quality: u8,
    pub validated: bool,
    pub filtered_value: Option<f64>,
}

impl SensorReading {
    pub fn new(sensor_id: u32, timestamp_ms: i64, value: f64, quality: u8) -> Self {
        Self {
            sensor_id,
            timestamp_ms,
            value,
            quality,
            validated: false,
            filtered_value: None,
        }
    }

    pub fn quality_enum(&self) -> SensorQuality {
        SensorQuality::from(self.quality)
    }

    pub fn timestamp(&self) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(self.timestamp_ms)
            .unwrap_or_else(|| Utc::now())
    }

    pub fn minute_bucket(&self) -> i64 {
        self.timestamp_ms / 60000 * 60000
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatedData {
    pub id: String,
    pub sensor_id: u32,
    pub minute_bucket: i64,
    pub count: u32,
    pub min_value: f64,
    pub max_value: f64,
    pub avg_value: f64,
    pub std_dev: f64,
    pub quality_avg: f64,
    pub created_at: DateTime<Utc>,
}

impl AggregatedData {
    pub fn new(sensor_id: u32, minute_bucket: i64) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            sensor_id,
            minute_bucket,
            count: 0,
            min_value: f64::MAX,
            max_value: f64::MIN,
            avg_value: 0.0,
            std_dev: 0.0,
            quality_avg: 0.0,
            created_at: Utc::now(),
        }
    }

    pub fn add_reading(&mut self, reading: &SensorReading) {
        self.count += 1;
        self.min_value = self.min_value.min(reading.value);
        self.max_value = self.max_value.max(reading.value);

        let n = self.count as f64;
        let new_avg = self.avg_value + (reading.value - self.avg_value) / n;
        self.avg_value = new_avg;

        let quality_delta = (reading.quality as f64 - self.quality_avg) / n;
        self.quality_avg += quality_delta;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatedDataResponse {
    pub data: Vec<AggregatedData>,
    pub from_timestamp: Option<i64>,
    pub to_timestamp: Option<i64>,
    pub total_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStatus {
    pub uptime_seconds: u64,
    pub total_readings_received: u64,
    pub total_readings_validated: u64,
    pub total_readings_filtered: u64,
    pub total_aggregations: u64,
    pub zmq_connected: bool,
    pub storage_healthy: bool,
    pub last_reading_timestamp: Option<i64>,
    pub last_aggregation_timestamp: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterConfig {
    pub window_size: usize,
    pub outlier_threshold_std_dev: f64,
    pub enable_outlier_removal: bool,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            window_size: 10,
            outlier_threshold_std_dev: 2.5,
            enable_outlier_removal: true,
        }
    }
}