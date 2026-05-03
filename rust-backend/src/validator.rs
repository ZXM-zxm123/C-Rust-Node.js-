use crate::sensor::SensorReading;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, error, info, warn};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationWarning>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ValidationError {
    InvalidSensorId,
    InvalidTimestamp,
    InvalidValue,
    QualityTooLow,
    OutOfRange { min: f64, max: f64, actual: f64 },
}

#[derive(Debug, Clone)]
pub enum ValidationWarning {
    SuspiciousValue(f64),
    LargeTimeGap(i64),
    QualityDegraded(u8),
    OutOfRangeWarning { sensor_id: u32, value: f64, min: f64, max: f64 },
}

#[derive(Debug, Clone)]
pub struct SensorRange {
    pub min: f64,
    pub max: f64,
    pub unit: String,
    pub sensor_type: String,
}

impl SensorRange {
    pub fn new(min: f64, max: f64, unit: &str, sensor_type: &str) -> Self {
        Self {
            min,
            max,
            unit: unit.to_string(),
            sensor_type: sensor_type.to_string(),
        }
    }

    pub fn is_valid(&self, value: f64) -> bool {
        value >= self.min && value <= self.max
    }

    pub fn deviation_ratio(&self, value: f64) -> f64 {
        let range = self.max - self.min;
        if range <= 0.0 {
            return 0.0;
        }
        if value < self.min {
            (self.min - value) / range
        } else if value > self.max {
            (value - self.max) / range
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutOfRangeAlarm {
    pub sensor_id: u32,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub consecutive_count: u32,
    pub min_value: f64,
    pub max_value: f64,
    pub range_min: f64,
    pub range_max: f64,
    pub acknowledged: bool,
}

impl OutOfRangeAlarm {
    pub fn new(sensor_id: u32, value: f64, range: &SensorRange) -> Self {
        Self {
            sensor_id,
            start_time: Utc::now(),
            end_time: None,
            consecutive_count: 1,
            min_value: value,
            max_value: value,
            range_min: range.min,
            range_max: range.max,
            acknowledged: false,
        }
    }

    pub fn update(&mut self, value: f64) {
        self.consecutive_count += 1;
        self.min_value = self.min_value.min(value);
        self.max_value = self.max_value.max(value);
    }

    pub fn is_active(&self) -> bool {
        self.end_time.is_none()
    }

    pub fn duration_seconds(&self) -> i64 {
        let end = self.end_time.unwrap_or_else(Utc::now);
        (end - self.start_time).num_seconds()
    }
}

pub struct Validator {
    sensor_ranges: HashMap<u32, SensorRange>,
    max_timestamp_future_ms: i64,
    max_timestamp_age_ms: i64,
    min_quality_threshold: u8,
    out_of_range_alarms: Arc<RwLock<HashMap<u32, OutOfRangeAlarm>>>,
    consecutive_violation_threshold: u32,
    alarm_history: Arc<RwLock<Vec<OutOfRangeAlarm>>>,
}

impl Default for Validator {
    fn default() -> Self {
        let mut sensor_ranges = HashMap::new();
        sensor_ranges.insert(0, SensorRange::new(-40.0, 80.0, "°C", "temperature"));
        sensor_ranges.insert(1, SensorRange::new(-40.0, 80.0, "°C", "temperature"));
        sensor_ranges.insert(2, SensorRange::new(870.0, 1084.0, "hPa", "pressure"));
        sensor_ranges.insert(3, SensorRange::new(0.0, 100.0, "%", "humidity"));

        Self {
            sensor_ranges,
            max_timestamp_future_ms: 5000,
            max_timestamp_age_ms: 3600000,
            min_quality_threshold: 25,
            out_of_range_alarms: Arc::new(RwLock::new(HashMap::new())),
            consecutive_violation_threshold: 3,
            alarm_history: Arc::new(RwLock::new(Vec::new())),
        }
    }
}

impl Validator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_custom_ranges(sensor_ranges: HashMap<u32, SensorRange>) -> Self {
        Self {
            sensor_ranges,
            max_timestamp_future_ms: 5000,
            max_timestamp_age_ms: 3600000,
            min_quality_threshold: 25,
            out_of_range_alarms: Arc::new(RwLock::new(HashMap::new())),
            consecutive_violation_threshold: 3,
            alarm_history: Arc::new(RwLock::new(Vec::new())),
        }
    }

    pub fn set_sensor_range(&mut self, sensor_id: u32, range: SensorRange) {
        self.sensor_ranges.insert(sensor_id, range);
    }

    pub fn get_sensor_range(&self, sensor_id: u32) -> Option<&SensorRange> {
        self.sensor_ranges.get(&sensor_id)
    }

    fn check_value_in_range(&self, sensor_id: u32, value: f64) -> Option<(bool, &SensorRange)> {
        self.sensor_ranges.get(&sensor_id).map(|range| {
            (range.is_valid(value), range)
        })
    }

    fn update_alarm_tracking(&self, sensor_id: u32, is_out_of_range: bool, value: f64, range: &SensorRange) {
        let mut alarms = self.out_of_range_alarms.write();

        if is_out_of_range {
            if let Some(alarm) = alarms.get_mut(&sensor_id) {
                if alarm.is_active() {
                    alarm.update(value);
                    if alarm.consecutive_count >= self.consecutive_violation_threshold {
                        error!(
                            "ALARM: Sensor {} ({}) out of range for {} consecutive readings! \
                             Value range: {:.2} ~ {:.2}, Allowed: {:.2} ~ {:.2}",
                            sensor_id,
                            range.sensor_type,
                            alarm.consecutive_count,
                            alarm.min_value,
                            alarm.max_value,
                            alarm.range_min,
                            alarm.range_max
                        );
                    }
                }
            } else {
                let alarm = OutOfRangeAlarm::new(sensor_id, value, range);
                alarms.insert(sensor_id, alarm);
                warn!(
                    "Sensor {} ({}) value {:.2} out of range [{}, {}], tracking started",
                    sensor_id, range.sensor_type, value, range.min, range.max
                );
            }
        } else {
            if let Some(alarm) = alarms.get_mut(&sensor_id) {
                if alarm.is_active() && alarm.consecutive_count >= self.consecutive_violation_threshold {
                    alarm.end_time = Some(Utc::now());
                    let duration = alarm.duration_seconds();
                    let alarm_clone = alarm.clone();
                    drop(alarms);

                    let mut history = self.alarm_history.write();
                    history.push(alarm_clone);

                    if history.len() > 100 {
                        history.remove(0);
                    }

                    info!(
                        "ALARM RESOLVED: Sensor {} ({}) was out of range for {} seconds, \
                         {} consecutive readings [{:.2} ~ {:.2}]",
                        sensor_id, range.sensor_type, duration,
                        alarm_clone.consecutive_count, alarm_clone.min_value, alarm_clone.max_value
                    );
                } else {
                    alarms.remove(&sensor_id);
                }
            }
        }
    }

    pub fn validate(&self, reading: &mut SensorReading) -> ValidationResult {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        if reading.sensor_id > 255 {
            errors.push(ValidationError::InvalidSensorId);
        }

        let now_ms = chrono::Utc::now().timestamp_millis();
        let time_diff = now_ms - reading.timestamp_ms;

        if time_diff < -self.max_timestamp_future_ms {
            errors.push(ValidationError::InvalidTimestamp);
        } else if time_diff > self.max_timestamp_age_ms {
            warnings.push(ValidationWarning::LargeTimeGap(time_diff));
        }

        if !reading.value.is_finite() {
            errors.push(ValidationError::InvalidValue);
            error!(
                "INVALID VALUE: Sensor {} has non-finite value: {:?}",
                reading.sensor_id, reading.value
            );
        } else if let Some((in_range, range)) = self.check_value_in_range(reading.sensor_id, reading.value) {
            if !in_range {
                errors.push(ValidationError::OutOfRange {
                    min: range.min,
                    max: range.max,
                    actual: reading.value,
                });

                let deviation_ratio = range.deviation_ratio(reading.value);
                self.update_alarm_tracking(reading.sensor_id, true, reading.value, range);

                if deviation_ratio > 0.5 {
                    error!(
                        "OUT OF RANGE REJECTED: Sensor {} ({}) value {:.2} severely out of \
                         physical range [{} {}, {} {}]",
                        reading.sensor_id,
                        range.sensor_type,
                        reading.value,
                        range.min, range.unit,
                        range.max, range.unit
                    );
                } else {
                    warn!(
                        "OUT OF RANGE REJECTED: Sensor {} ({}) value {:.2} out of range [{} {}, {} {}]",
                        reading.sensor_id,
                        range.sensor_type,
                        reading.value,
                        range.min, range.unit,
                        range.max, range.unit
                    );
                }
            } else {
                self.update_alarm_tracking(reading.sensor_id, false, reading.value, range);
            }
        }

        if reading.quality < self.min_quality_threshold {
            errors.push(ValidationError::QualityTooLow);
        } else if reading.quality < 75 {
            warnings.push(ValidationWarning::QualityDegraded(reading.quality));
        }

        let valid = errors.is_empty();
        reading.validated = valid;

        if valid {
            debug!(
                "Validated: Sensor {} value {:.2} (quality: {})",
                reading.sensor_id, reading.value, reading.quality
            );
        }

        ValidationResult { valid, errors, warnings }
    }

    pub fn validate_batch(&self, readings: &mut [SensorReading]) -> Vec<ValidationResult> {
        readings.iter_mut().map(|r| self.validate(r)).collect()
    }

    pub fn get_active_alarms(&self) -> Vec<OutOfRangeAlarm> {
        let alarms = self.out_of_range_alarms.read();
        alarms.values()
            .filter(|a| a.is_active() && a.consecutive_count >= self.consecutive_violation_threshold)
            .cloned()
            .collect()
    }

    pub fn get_all_alarms(&self) -> Vec<OutOfRangeAlarm> {
        let alarms = self.out_of_range_alarms.read();
        alarms.values().cloned().collect()
    }

    pub fn get_alarm_history(&self) -> Vec<OutOfRangeAlarm> {
        let history = self.alarm_history.read();
        history.clone()
    }

    pub fn acknowledge_alarm(&self, sensor_id: u32) -> bool {
        let mut alarms = self.out_of_range_alarms.write();
        if let Some(alarm) = alarms.get_mut(&sensor_id) {
            alarm.acknowledged = true;
            return true;
        }
        false
    }

    pub fn clear_alarm(&self, sensor_id: u32) -> bool {
        let mut alarms = self.out_of_range_alarms.write();
        if alarms.remove(&sensor_id).is_some() {
            info!("Alarm cleared for sensor {}", sensor_id);
            return true;
        }
        false
    }

    pub fn set_violation_threshold(&mut self, threshold: u32) {
        self.consecutive_violation_threshold = threshold;
    }

    pub fn get_violation_stats(&self) -> ViolationStats {
        let alarms = self.out_of_range_alarms.read();
        let history = self.alarm_history.read();

        let active_alarms = alarms.values().filter(|a| a.is_active()).count();
        let triggered_alarms = history.len();
        let total_violations: u32 = history.iter().map(|h| h.consecutive_count).sum();

        ViolationStats {
            active_alarms,
            triggered_alarms,
            total_violations,
            max_consecutive_violations: history.iter().map(|h| h.consecutive_count).max().unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ViolationStats {
    pub active_alarms: usize,
    pub triggered_alarms: usize,
    pub total_violations: u32,
    pub max_consecutive_violations: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_reading() {
        let validator = Validator::new();
        let mut reading = SensorReading::new(0, chrono::Utc::now().timestamp_millis(), 25.0, 100);
        let result = validator.validate(&mut reading);
        assert!(result.valid);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_invalid_sensor_id() {
        let validator = Validator::new();
        let mut reading = SensorReading::new(300, chrono::Utc::now().timestamp_millis(), 25.0, 100);
        let result = validator.validate(&mut reading);
        assert!(!result.valid);
    }

    #[test]
    fn test_out_of_range_temperature() {
        let validator = Validator::new();
        let mut reading = SensorReading::new(0, chrono::Utc::now().timestamp_millis(), 150.0, 100);
        let result = validator.validate(&mut reading);
        assert!(!result.valid);
        assert!(matches!(result.errors[0], ValidationError::OutOfRange { .. }));
    }

    #[test]
    fn test_out_of_range_humidity() {
        let validator = Validator::new();
        let mut reading = SensorReading::new(3, chrono::Utc::now().timestamp_millis(), -10.0, 100);
        let result = validator.validate(&mut reading);
        assert!(!result.valid);
    }

    #[test]
    fn test_negative_humidity() {
        let validator = Validator::new();
        let mut reading = SensorReading::new(3, chrono::Utc::now().timestamp_millis(), -5.0, 100);
        let result = validator.validate(&mut reading);
        assert!(!result.valid);
        assert!(matches!(result.errors[0], ValidationError::OutOfRange { actual, .. } if actual == -5.0));
    }
}