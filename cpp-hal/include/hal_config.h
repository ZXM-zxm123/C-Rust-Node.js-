#ifndef HAL_CONFIG_H
#define HAL_CONFIG_H

#include <string>
#include <atomic>
#include <mutex>

namespace hal {

struct HalConfig {
    std::string zmq_address;
    int sampling_interval_ms;
    int sensor_count;
    bool enable_simulation;

    HalConfig() : zmq_address("tcp://127.0.0.1:5555"),
                   sampling_interval_ms(1000),
                   sensor_count(4),
                   enable_simulation(true) {}
};

class HalConfigManager {
public:
    static HalConfigManager& instance();

    HalConfig getConfig() const;
    void updateConfig(const HalConfig& config);

    void setSamplingInterval(int interval_ms);
    void setZmqAddress(const std::string& address);
    void setSensorCount(int count);
    void setSimulationEnabled(bool enabled);

    bool loadFromFile(const std::string& filepath);
    bool saveToFile(const std::string& filepath) const;

private:
    HalConfigManager() = default;
    HalConfig config_;
    mutable std::mutex mutex_;
};

}

#endif