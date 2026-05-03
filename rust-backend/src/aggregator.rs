use crate::sensor::{AggregatedData, SensorReading};
use chrono::{DateTime, Utc, TimeZone};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, info};

pub struct Aggregator {
    pending_data: Arc<RwLock<HashMap<(u32, i64), AggregatedData>>>,
    aggregation_interval_ms: i64,
}

impl Aggregator {
    pub fn new() -> Self {
        Self {
            pending_data: Arc::new(RwLock::new(HashMap::new())),
            aggregation_interval_ms: 60000,
        }
    }

    pub fn add_reading(&self, reading: &SensorReading) {
        if !reading.validated {
            return;
        }

        let minute_bucket = reading.minute_bucket();
        let key = (reading.sensor_id, minute_bucket);

        let mut pending = self.pending_data.write();

        match pending.get_mut(&key) {
            Some(data) => {
                data.add_reading(reading);
            }
            None => {
                let mut data = AggregatedData::new(reading.sensor_id, minute_bucket);
                data.add_reading(reading);
                pending.insert(key, data);
                debug!("Created new aggregation bucket for sensor {} at {}", reading.sensor_id, minute_bucket);
            }
        }
    }

    pub fn add_readings(&self, readings: &[SensorReading]) {
        for reading in readings {
            self.add_reading(reading);
        }
    }

    pub fn get_ready_aggregations(&self) -> Vec<AggregatedData> {
        let now_ms = Utc::now().timestamp_millis();
        let current_minute_bucket = now_ms / 60000 * 60000;
        let ready_bucket = current_minute_bucket - 60000;

        let mut pending = self.pending_data.write();

        let mut ready = Vec::new();
        let keys_to_remove: Vec<(u32, i64)> = pending.keys()
            .filter(|(_, bucket)| *bucket <= ready_bucket)
            .copied()
            .collect();

        for key in keys_to_remove {
            if let Some(data) = pending.remove(&key) {
                ready.push(data);
            }
        }

        if !ready.is_empty() {
            info!("Flushed {} ready aggregations", ready.len());
        }

        ready
    }

    pub fn get_all_aggregations(&self) -> Vec<AggregatedData> {
        let pending = self.pending_data.read();
        pending.values().cloned().collect()
    }

    pub fn get_aggregations_in_range(&self, from_ms: i64, to_ms: i64) -> Vec<AggregatedData> {
        let pending = self.pending_data.read();
        pending.values()
            .filter(|data| data.minute_bucket >= from_ms && data.minute_bucket <= to_ms)
            .cloned()
            .collect()
    }

    pub fn get_pending_count(&self) -> usize {
        let pending = self.pending_data.read();
        pending.len()
    }

    pub fn get_aggregation_stats(&self) -> AggregationStats {
        let pending = self.pending_data.read();
        let total_count: u64 = pending.values().map(|d| d.count as u64).sum();
        let total_aggregations = pending.len() as u64;

        AggregationStats {
            pending_aggregations: pending.len(),
            total_readings_in_pending: total_count as usize,
            total_aggregations,
        }
    }

    pub fn clear_old_aggregations(&self, older_than_ms: i64) -> usize {
        let mut pending = self.pending_data.write();
        let initial_len = pending.len();

        pending.retain(|_, data| data.minute_bucket > older_than_ms);

        let removed = initial_len - pending.len();
        if removed > 0 {
            info!("Cleared {} old aggregations", removed);
        }

        removed
    }
}

#[derive(Debug, Clone)]
pub struct AggregationStats {
    pub pending_aggregations: usize,
    pub total_readings_in_pending: usize,
    pub total_aggregations: u64,
}

pub struct TimeWindowAggregator {
    window_duration_ms: i64,
    windows: HashMap<u32, Vec<WindowedData>>,
}

#[derive(Debug, Clone)]
struct WindowedData {
    start_ms: i64,
    end_ms: i64,
    values: Vec<f64>,
    qualities: Vec<u8>,
}

impl TimeWindowAggregator {
    pub fn new(window_duration_ms: i64) -> Self {
        Self {
            window_duration_ms,
            windows: HashMap::new(),
        }
    }

    pub fn add_reading(&mut self, reading: &SensorReading) {
        if !reading.validated {
            return;
        }

        let window_start = reading.timestamp_ms / self.window_duration_ms * self.window_duration_ms;
        let window_end = window_start + self.window_duration_ms;

        let window = self.windows.entry(reading.sensor_id).or_insert_with(Vec::new);

        if let Some(last) = window.last_mut() {
            if last.start_ms == window_start {
                last.values.push(reading.value);
                last.qualities.push(reading.quality);
                return;
            }
        }

        window.push(WindowedData {
            start_ms: window_start,
            end_ms: window_end,
            values: vec![reading.value],
            qualities: vec![reading.quality],
        });

        window.retain(|w| w.start_ms > window_start - self.window_duration_ms * 2);
    }

    pub fn get_current_window(&self, sensor_id: u32) -> Option<WindowedData> {
        self.windows.get(&sensor_id)?.last().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aggregator() {
        let aggregator = Aggregator::new();
        let reading = SensorReading::new(0, 1000000, 25.0, 100);
        aggregator.add_reading(&reading);
        assert_eq!(aggregator.get_pending_count(), 1);
    }
}