#ifndef SENSOR_SIMULATOR_H
#define SENSOR_SIMULATOR_H

#include <vector>
#include <cstdint>
#include <random>
#include <string>
#include <functional>

namespace hal {

struct SensorRange {
    double min_value;
    double max_value;
    std::string unit;
    std::string sensor_type;

    SensorRange() : min_value(0.0), max_value(0.0), unit(""), sensor_type("") {}
    SensorRange(double min, double max, const std::string& unit, const std::string& type)
        : min_value(min), max_value(max), unit(unit), sensor_type(type) {}

    bool isValid(double value) const {
        return value >= min_value && value <= max_value;
    }
};

struct SensorReading {
    uint32_t sensor_id;
    int64_t timestamp_ms;
    double value;
    uint8_t quality;
    bool range_violation;

    SensorReading() : sensor_id(0), timestamp_ms(0), value(0.0), quality(100), range_violation(false) {}
    SensorReading(uint32_t id, int64_t ts, double val, uint8_t q = 100)
        : sensor_id(id), timestamp_ms(ts), value(val), quality(q), range_violation(false) {}
};

class SensorSimulator {
public:
    SensorSimulator(int sensor_count = 4);
    ~SensorSimulator() = default;

    std::vector<SensorReading> readAllSensors();
    SensorReading readSensor(uint32_t sensor_id);

    void setNoiseLevel(double level);
    void setDriftFactor(double factor);
    void setOutlierProbability(double probability);

    const SensorRange& getSensorRange(uint32_t sensor_id) const;
    void setSensorRange(uint32_t sensor_id, const SensorRange& range);
    bool validateReading(const SensorReading& reading) const;
    int getRangeViolationCount() const { return range_violation_count_; }
    void resetViolationCount() { range_violation_count_ = 0; }

private:
    int sensor_count_;
    double noise_level_;
    double drift_factor_;
    double outlier_probability_;
    std::vector<double> base_values_;
    std::vector<double> drift_accumulators_;
    std::vector<SensorRange> sensor_ranges_;
    std::mt19937 rng_;
    std::normal_distribution<double> noise_dist_;
    std::uniform_real_distribution<double> outlier_dist_;
    int range_violation_count_;

    double generateValue(uint32_t sensor_id, int64_t timestamp);
    bool shouldGenerateOutlier();
    double clampToRange(double value, const SensorRange& range);
};

}

#endif