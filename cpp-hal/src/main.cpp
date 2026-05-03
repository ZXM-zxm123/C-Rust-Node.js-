#include "hal_config.h"
#include "sensor_simulator.h"
#include "zmq_sender.h"

#include <iostream>
#include <thread>
#include <atomic>
#include <csignal>
#include <chrono>
#include <memory>

using namespace hal;

namespace {
    std::atomic<bool> g_running(true);

    void signalHandler(int signal) {
        if (signal == SIGINT || signal == SIGTERM) {
            g_running = false;
        }
    }
}

int main(int argc, char* argv[]) {
    std::signal(SIGINT, signalHandler);
    std::signal(SIGTERM, signalHandler);

    HalConfigManager& config_mgr = HalConfigManager::instance();

    std::string config_file = "hal_config.ini";
    if (argc > 1) {
        config_file = argv[1];
    }

    if (!config_mgr.loadFromFile(config_file)) {
        std::cout << "Using default configuration" << std::endl;
    }

    HalConfig config = config_mgr.getConfig();
    std::cout << "HAL Configuration:" << std::endl;
    std::cout << "  ZMQ Address: " << config.zmq_address << std::endl;
    std::cout << "  Sampling Interval: " << config.sampling_interval_ms << " ms" << std::endl;
    std::cout << "  Sensor Count: " << config.sensor_count << std::endl;
    std::cout << "  Simulation: " << (config.enable_simulation ? "enabled" : "disabled") << std::endl;

    ZmqSender sender(config.zmq_address);
    if (!sender.connect()) {
        std::cerr << "Failed to connect to ZMQ at " << config.zmq_address << std::endl;
        return 1;
    }
    std::cout << "Connected to ZMQ at " << config.zmq_address << std::endl;

    SensorSimulator simulator(config.sensor_count);
    simulator.setNoiseLevel(0.5);
    simulator.setDriftFactor(0.01);
    simulator.setOutlierProbability(0.02);

    std::cout << "Starting sensor data collection..." << std::endl;

    auto last_status_time = std::chrono::steady_clock::now();
    int iteration = 0;

    while (g_running) {
        auto loop_start = std::chrono::steady_clock::now();

        std::vector<SensorReading> readings = simulator.readAllSensors();

        sender.sendReadings(readings);

        ++iteration;

        auto now = std::chrono::steady_clock::now();
        auto elapsed = std::chrono::duration_cast<std::chrono::milliseconds>(now - last_status_time).count();
        if (elapsed >= 10000) {
            std::cout << "Status: " << iteration << " batches sent, "
                      << sender.getSendErrorCount() << " errors" << std::endl;
            last_status_time = now;
        }

        auto loop_end = std::chrono::steady_clock::now();
        auto sleep_time = config.sampling_interval_ms - std::chrono::duration_cast<std::chrono::milliseconds>(loop_end - loop_start).count();
        if (sleep_time > 0) {
            std::this_thread::sleep_for(std::chrono::milliseconds(sleep_time));
        }
    }

    std::cout << "Shutting down HAL..." << std::endl;
    sender.disconnect();

    config_mgr.saveToFile(config_file);
    std::cout << "Configuration saved to " << config_file << std::endl;

    return 0;
}