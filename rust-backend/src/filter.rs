use crate::sensor::{FilterConfig, SensorReading};
use rust_decimal::Decimal;
use std::collections::VecDeque;
use std::sync::Arc;
use parking_lot::RwLock;
use statistics::Statistical;

pub struct SlidingWindowFilter {
    config: FilterConfig,
    windows: Arc<RwLock<VecDeque<SensorReading>>>>,
    sensor_windows: Arc<RwLock<HashMap<u32, VecDeque<SensorReading>>>>,
}

use std::collections::HashMap;

impl SlidingWindowFilter {
    pub fn new(config: FilterConfig) -> Self {
        Self {
            config,
            windows: Arc::new(RwLock::new(VecDeque::with_capacity(config.window_size * 10))),
            sensor_windows: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn filter(&self, reading: &SensorReading) -> Option<f64> {
        if !reading.validated {
            return None;
        }

        let mut windows = self.sensor_windows.write();
        let window = windows.entry(reading.sensor_id).or_insert_with(|| {
            VecDeque::with_capacity(self.config.window_size * 2)
        });

        window.push_back(reading.clone());

        while window.len() > self.config.window_size {
            window.pop_front();
        }

        if window.len() < 3 {
            return Some(reading.value);
        }

        let values: Vec<f64> = window.iter().map(|r| r.value).collect();

        if !self.config.enable_outlier_removal {
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            return Some(mean);
        }

        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let variance = values.iter()
            .map(|v| {
                let diff = v - mean;
                diff * diff
            })
            .sum::<f64>() / values.len() as f64;
        let std_dev = variance.sqrt();

        let threshold = self.config.outlier_threshold_std_dev * std_dev;
        let filtered_values: Vec<f64> = values.iter()
            .filter(|&&v| (v - mean).abs() <= threshold)
            .copied()
            .collect();

        if filtered_values.is_empty() {
            return Some(mean);
        }

        let filtered_mean = filtered_values.iter().sum::<f64>() / filtered_values.len() as f64;
        Some(filtered_mean)
    }

    pub fn filter_batch(&self, readings: &[SensorReading]) -> Vec<Option<f64>> {
        readings.iter().map(|r| self.filter(r)).collect()
    }

    pub fn clear_window(&self, sensor_id: Option<u32>) {
        if let Some(id) = sensor_id {
            let mut windows = self.sensor_windows.write();
            windows.remove(&id);
        } else {
            let mut windows = self.sensor_windows.write();
            windows.clear();
        }
    }

    pub fn get_window_size(&self, sensor_id: u32) -> usize {
        let windows = self.sensor_windows.read();
        windows.get(&sensor_id).map(|w| w.len()).unwrap_or(0)
    }

    pub fn update_config(&mut self, config: FilterConfig) {
        self.config = config;
    }

    pub fn get_config(&self) -> FilterConfig {
        self.config.clone()
    }
}

pub struct MovingAverageFilter {
    window_size: usize,
    values: VecDeque<f64>,
    sum: f64,
}

impl MovingAverageFilter {
    pub fn new(window_size: usize) -> Self {
        Self {
            window_size,
            values: VecDeque::with_capacity(window_size),
            sum: 0.0,
        }
    }

    pub fn add(&mut self, value: f64) -> f64 {
        if self.values.len() >= self.window_size {
            if let Some(old) = self.values.pop_front() {
                self.sum -= old;
            }
        }

        self.values.push_back(value);
        self.sum += value;

        self.sum / self.values.len() as f64
    }

    pub fn reset(&mut self) {
        self.values.clear();
        self.sum = 0.0;
    }
}

pub struct ExponentialSmoothingFilter {
    alpha: f64,
    last_value: Option<f64>,
}

impl ExponentialSmoothingFilter {
    pub fn new(alpha: f64) -> Self {
        Self {
            alpha: alpha.clamp(0.0, 1.0),
            last_value: None,
        }
    }

    pub fn add(&mut self, value: f64) -> f64 {
        match self.last_value {
            Some(last) => {
                let smoothed = self.alpha * value + (1.0 - self.alpha) * last;
                self.last_value = Some(smoothed);
                smoothed
            }
            None => {
                self.last_value = Some(value);
                value
            }
        }
    }

    pub fn reset(&mut self) {
        self.last_value = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_moving_average() {
        let mut filter = MovingAverageFilter::new(3);
        assert_eq!(filter.add(1.0), 1.0);
        assert_eq!(filter.add(2.0), 1.5);
        assert_eq!(filter.add(3.0), 2.0);
        assert_eq!(filter.add(4.0), 3.0);
    }

    #[test]
    fn test_exponential_smoothing() {
        let mut filter = ExponentialSmoothingFilter::new(0.5);
        assert_eq!(filter.add(1.0), 1.0);
        assert_eq!(filter.add(2.0), 1.5);
    }
}