#include "sensor_simulator.h"
#include <cmath>
#include <chrono>
#include <iostream>

namespace hal {

SensorSimulator::SensorSimulator(int sensor_count)
    : sensor_count_(sensor_count),
      noise_level_(0.5),
      drift_factor_(0.01),
      outlier_probability_(0.05),
      rng_(std::random_device{}()),
      noise_dist_(0.0, 1.0),
      outlier_dist_(0.0, 1.0),
      range_violation_count_(0) {

    base_values_ = {23.5, 45.2, 1013.25, 65.0};
    drift_accumulators_.resize(sensor_count_, 0.0);

    while (base_values_.size() < static_cast<size_t>(sensor_count_)) {
        base_values_.push_back(50.0 + base_values_.size() * 10.0);
    }

    sensor_ranges_.resize(sensor_count_);
    sensor_ranges_[0] = SensorRange(-40.0, 80.0, "°C", "temperature");
    sensor_ranges_[1] = SensorRange(-40.0, 80.0, "°C", "temperature");
    sensor_ranges_[2] = SensorRange(870.0, 1084.0, "hPa", "pressure");
    sensor_ranges_[3] = SensorRange(0.0, 100.0, "%", "humidity");

    while (sensor_ranges_.size() < static_cast<size_t>(sensor_count_)) {
        sensor_ranges_.push_back(SensorRange(0.0, 100.0, "", "unknown"));
    }
}

std::vector<SensorReading> SensorSimulator::readAllSensors() {
    auto now = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()
    ).count();

    std::vector<SensorReading> readings;
    for (int i = 0; i < sensor_count_; ++i) {
        SensorReading reading = readSensor(i);
        readings.push_back(reading);
    }
    return readings;
}

SensorReading SensorSimulator::readSensor(uint32_t sensor_id) {
    auto now = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()
    ).count();

    double value = generateValue(sensor_id, now);
    uint8_t quality = shouldGenerateOutlier() ? 50 : 100;

    SensorReading reading(sensor_id, now, value, quality);

    if (static_cast<size_t>(sensor_id) < sensor_ranges_.size()) {
        const SensorRange& range = sensor_ranges_[sensor_id];
        if (!range.isValid(value)) {
            reading.range_violation = true;
            range_violation_count_++;

            std::cerr << "WARNING: Sensor " << sensor_id
                      << " (" << range.sensor_type << ") value " << value
                      << " out of range [" << range.min_value << ", " << range.max_value
                      << "] " << range.unit << std::endl;

            value = clampToRange(value, range);
            reading.value = value;
            reading.range_violation = false;
        }
    }

    return reading;
}

double SensorSimulator::generateValue(uint32_t sensor_id, int64_t timestamp) {
    if (static_cast<size_t>(sensor_id) >= base_values_.size()) {
        sensor_id = 0;
    }

    double base = base_values_[sensor_id];
    double noise = noise_dist_(rng_) * noise_level_;
    drift_accumulators_[sensor_id] += drift_factor_ * (outlier_dist_(rng_) - 0.5);
    double drift = drift_accumulators_[sensor_id];

    double time_factor = std::sin(timestamp / 10000.0 + sensor_id) * 2.0;

    double value = base + noise + drift + time_factor;

    return value;
}

double SensorSimulator::clampToRange(double value, const SensorRange& range) {
    if (value < range.min_value) {
        return range.min_value;
    } else if (value > range.max_value) {
        return range.max_value;
    }
    return value;
}

bool SensorSimulator::shouldGenerateOutlier() {
    return outlier_dist_(rng_) < outlier_probability_;
}

const SensorRange& SensorSimulator::getSensorRange(uint32_t sensor_id) const {
    static SensorRange default_range;
    if (sensor_id < sensor_ranges_.size()) {
        return sensor_ranges_[sensor_id];
    }
    return default_range;
}

void SensorSimulator::setSensorRange(uint32_t sensor_id, const SensorRange& range) {
    if (sensor_id < static_cast<uint32_t>(sensor_count_)) {
        sensor_ranges_[sensor_id] = range;
    }
}

bool SensorSimulator::validateReading(const SensorReading& reading) const {
    if (static_cast<size_t>(reading.sensor_id) < sensor_ranges_.size()) {
        const SensorRange& range = sensor_ranges_[reading.sensor_id];
        return range.isValid(reading.value);
    }
    return true;
}

void SensorSimulator::setNoiseLevel(double level) {
    noise_level_ = level;
}

void SensorSimulator::setDriftFactor(double factor) {
    drift_factor_ = factor;
}

void SensorSimulator::setOutlierProbability(double probability) {
    outlier_probability_ = probability;
}

}