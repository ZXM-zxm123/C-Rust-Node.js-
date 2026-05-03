use crate::sensor::SensorReading;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationWarning>,
}

#[derive(Debug, Clone)]
pub enum ValidationError {
    InvalidSensorId,
    InvalidTimestamp,
    InvalidValue,
    QualityTooLow,
}

#[derive(Debug, Clone)]
pub enum ValidationWarning {
    SuspiciousValue(f64),
    LargeTimeGap(i64),
    QualityDegraded(u8),
}

pub struct Validator {
    sensor_ranges: HashMap<u32, (f64, f64)>,
    max_timestamp_future_ms: i64,
    max_timestamp_age_ms: i64,
    min_quality_threshold: u8,
}

impl Default for Validator {
    fn default() -> Self {
        let mut sensor_ranges = HashMap::new();
        sensor_ranges.insert(0, (0.0, 50.0));
        sensor_ranges.insert(1, (20.0, 80.0));
        sensor_ranges.insert(2, (900.0, 1100.0));
        sensor_ranges.insert(3, (30.0, 100.0));

        Self {
            sensor_ranges,
            max_timestamp_future_ms: 5000,
            max_timestamp_age_ms: 3600000,
            min_quality_threshold: 25,
        }
    }
}

impl Validator {
    pub fn new() -> Self {
        Self::default()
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
        } else {
            if let Some((min, max)) = self.sensor_ranges.get(&reading.sensor_id) {
                if *min <= reading.value && reading.value <= *max {
                } else {
                    let deviation = ((reading.value - min) / (max - min)).abs();
                    if deviation > 2.0 {
                        warnings.push(ValidationWarning::SuspiciousValue(reading.value));
                    }
                }
            }
        }

        if reading.quality < self.min_quality_threshold {
            errors.push(ValidationError::QualityTooLow);
        } else if reading.quality < 75 {
            warnings.push(ValidationWarning::QualityDegraded(reading.quality));
        }

        let valid = errors.is_empty();
        reading.validated = valid;

        ValidationResult { valid, errors, warnings }
    }

    pub fn validate_batch(&self, readings: &mut [SensorReading]) -> Vec<ValidationResult> {
        readings.iter_mut().map(|r| self.validate(r)).collect()
    }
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
}