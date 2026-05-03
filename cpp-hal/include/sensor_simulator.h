#ifndef SENSOR_SIMULATOR_H
#define SENSOR_SIMULATOR_H

#include <vector>
#include <cstdint>
#include <random>

namespace hal {

struct SensorReading {
    uint32_t sensor_id;
    int64_t timestamp_ms;
    double value;
    uint8_t quality;

    SensorReading() : sensor_id(0), timestamp_ms(0), value(0.0), quality(100) {}
    SensorReading(uint32_t id, int64_t ts, double val, uint8_t q = 100)
        : sensor_id(id), timestamp_ms(ts), value(val), quality(q) {}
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

private:
    int sensor_count_;
    double noise_level_;
    double drift_factor_;
    double outlier_probability_;
    std::vector<double> base_values_;
    std::vector<double> drift_accumulators_;
    std::mt19937 rng_;
    std::normal_distribution<double> noise_dist_;
    std::uniform_real_distribution<double> outlier_dist_;

    double generateValue(uint32_t sensor_id, int64_t timestamp);
    bool shouldGenerateOutlier();
};

}

#endif