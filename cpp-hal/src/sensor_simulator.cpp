#include "sensor_simulator.h"
#include <cmath>
#include <chrono>

namespace hal {

SensorSimulator::SensorSimulator(int sensor_count)
    : sensor_count_(sensor_count),
      noise_level_(0.5),
      drift_factor_(0.01),
      outlier_probability_(0.05),
      rng_(std::random_device{}()),
      noise_dist_(0.0, 1.0),
      outlier_dist_(0.0, 1.0) {

    base_values_ = {23.5, 45.2, 1013.25, 65.0};
    drift_accumulators_.resize(sensor_count_, 0.0);

    while (base_values_.size() < static_cast<size_t>(sensor_count_)) {
        base_values_.push_back(50.0 + base_values_.size() * 10.0);
    }
}

std::vector<SensorReading> SensorSimulator::readAllSensors() {
    auto now = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()
    ).count();

    std::vector<SensorReading> readings;
    for (int i = 0; i < sensor_count_; ++i) {
        double value = generateValue(i, now);
        uint8_t quality = shouldGenerateOutlier() ? 50 : 100;
        readings.emplace_back(i, now, value, quality);
    }
    return readings;
}

SensorReading SensorSimulator::readSensor(uint32_t sensor_id) {
    auto now = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()
    ).count();

    double value = generateValue(sensor_id, now);
    uint8_t quality = shouldGenerateOutlier() ? 50 : 100;
    return SensorReading(sensor_id, now, value, quality);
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

bool SensorSimulator::shouldGenerateOutlier() {
    return outlier_dist_(rng_) < outlier_probability_;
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