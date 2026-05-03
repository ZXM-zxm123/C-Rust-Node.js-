#include "hal_config.h"
#include <fstream>
#include <iostream>
#include <sstream>

namespace hal {

HalConfigManager& HalConfigManager::instance() {
    static HalConfigManager instance;
    return instance;
}

HalConfig HalConfigManager::getConfig() const {
    std::lock_guard<std::mutex> lock(mutex_);
    return config_;
}

void HalConfigManager::updateConfig(const HalConfig& config) {
    std::lock_guard<std::mutex> lock(mutex_);
    config_ = config;
}

void HalConfigManager::setSamplingInterval(int interval_ms) {
    std::lock_guard<std::mutex> lock(mutex_);
    config_.sampling_interval_ms = interval_ms;
}

void HalConfigManager::setZmqAddress(const std::string& address) {
    std::lock_guard<std::mutex> lock(mutex_);
    config_.zmq_address = address;
}

void HalConfigManager::setSensorCount(int count) {
    std::lock_guard<std::mutex> lock(mutex_);
    config_.sensor_count = count;
}

void HalConfigManager::setSimulationEnabled(bool enabled) {
    std::lock_guard<std::mutex> lock(mutex_);
    config_.enable_simulation = enabled;
}

bool HalConfigManager::loadFromFile(const std::string& filepath) {
    std::lock_guard<std::mutex> lock(mutex_);
    std::ifstream file(filepath);
    if (!file.is_open()) {
        return false;
    }

    std::string line;
    while (std::getline(file, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream iss(line);
        std::string key, value;
        if (std::getline(iss, key, '=') && std::getline(iss, value)) {
            if (key == "zmq_address") config_.zmq_address = value;
            else if (key == "sampling_interval_ms") config_.sampling_interval_ms = std::stoi(value);
            else if (key == "sensor_count") config_.sensor_count = std::stoi(value);
            else if (key == "enable_simulation") config_.enable_simulation = (value == "true" || value == "1");
        }
    }
    return true;
}

bool HalConfigManager::saveToFile(const std::string& filepath) const {
    std::ofstream file(filepath);
    if (!file.is_open()) {
        return false;
    }
    file << "zmq_address=" << config_.zmq_address << "\n";
    file << "sampling_interval_ms=" << config_.sampling_interval_ms << "\n";
    file << "sensor_count=" << config_.sensor_count << "\n";
    file << "enable_simulation=" << (config_.enable_simulation ? "true" : "false") << "\n";
    return true;
}

}