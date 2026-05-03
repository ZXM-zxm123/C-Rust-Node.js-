#ifndef ZMQ_SENDER_H
#define ZMQ_SENDER_H

#include <string>
#include <memory>
#include <atomic>
#include <vector>
#include <mutex>
#include <zmq.hpp>

#include "sensor_simulator.h"

namespace hal {

class ZmqSender {
public:
    ZmqSender(const std::string& address);
    ~ZmqSender();

    bool connect();
    void disconnect();

    bool sendReading(const SensorReading& reading);
    bool sendReadings(const std::vector<SensorReading>& readings);

    bool isConnected() const;
    int getSendErrorCount() const;
    void resetErrorCount();

private:
    bool sendMessage(const std::string& message);

    zmq::context_t context_;
    zmq::socket_t socket_;
    std::string address_;
    std::atomic<bool> connected_;
    std::atomic<int> error_count_;
    std::mutex socket_mutex_;
};

class ZmqPublisher {
public:
    ZmqPublisher(const std::string& address);
    ~ZmqPublisher();

    bool bind();
    void unbind();

    bool publishReading(const SensorReading& reading);
    bool publishReadings(const std::vector<SensorReading>& readings);

    bool isBound() const;

private:
    zmq::context_t context_;
    zmq::socket_t socket_;
    std::string address_;
    std::atomic<bool> bound_;
    std::mutex socket_mutex_;
};

}

#endif