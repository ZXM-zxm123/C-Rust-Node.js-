#include "zmq_sender.h"
#include <iostream>
#include <sstream>
#include <iomanip>

namespace hal {

ZmqSender::ZmqSender(const std::string& address)
    : context_(1),
      socket_(context_, ZMQ_PUSH),
      address_(address),
      connected_(false),
      error_count_(0) {
}

ZmqSender::~ZmqSender() {
    disconnect();
}

bool ZmqSender::connect() {
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        socket_.connect(address_);
        connected_ = true;
        return true;
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ connect error: " << e.what() << std::endl;
        connected_ = false;
        return false;
    }
}

void ZmqSender::disconnect() {
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        socket_.close();
        connected_ = false;
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ disconnect error: " << e.what() << std::endl;
    }
}

bool ZmqSender::sendReading(const SensorReading& reading) {
    std::ostringstream oss;
    oss << reading.sensor_id << ","
        << reading.timestamp_ms << ","
        << std::fixed << std::setprecision(4) << reading.value << ","
        << static_cast<int>(reading.quality);
    return sendMessage(oss.str());
}

bool ZmqSender::sendReadings(const std::vector<SensorReading>& readings) {
    std::ostringstream oss;
    for (size_t i = 0; i < readings.size(); ++i) {
        const auto& r = readings[i];
        oss << r.sensor_id << "," << r.timestamp_ms << ","
            << std::fixed << std::setprecision(4) << r.value << ","
            << static_cast<int>(r.quality);
        if (i < readings.size() - 1) {
            oss << ";";
        }
    }
    return sendMessage(oss.str());
}

bool ZmqSender::sendMessage(const std::string& message) {
    if (!connected_) {
        ++error_count_;
        return false;
    }

    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        zmq::message_t zmq_msg(message.data(), message.size());
        bool result = socket_.send(zmq_msg, zmq::send_flags::dontwait);
        if (!result) {
            ++error_count_;
        }
        return result;
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ send error: " << e.what() << std::endl;
        ++error_count_;
        return false;
    }
}

bool ZmqSender::isConnected() const {
    return connected_;
}

int ZmqSender::getSendErrorCount() const {
    return error_count_;
}

void ZmqSender::resetErrorCount() {
    error_count_ = 0;
}

ZmqPublisher::ZmqPublisher(const std::string& address)
    : context_(1),
      socket_(context_, ZMQ_PUB),
      address_(address),
      bound_(false) {
}

ZmqPublisher::~ZmqPublisher() {
    unbind();
}

bool ZmqPublisher::bind() {
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        socket_.bind(address_);
        bound_ = true;
        return true;
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ bind error: " << e.what() << std::endl;
        bound_ = false;
        return false;
    }
}

void ZmqPublisher::unbind() {
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        socket_.unbind(address_.c_str());
        bound_ = false;
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ unbind error: " << e.what() << std::endl;
    }
}

bool ZmqPublisher::publishReading(const SensorReading& reading) {
    std::ostringstream oss;
    oss << "SENSOR:" << reading.sensor_id << ":"
        << reading.timestamp_ms << ":"
        << std::fixed << std::setprecision(4) << reading.value << ":"
        << static_cast<int>(reading.quality);
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        zmq::message_t msg(oss.str().data(), oss.str().size());
        return socket_.send(msg, zmq::send_flags::none);
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ publish error: " << e.what() << std::endl;
        return false;
    }
}

bool ZmqPublisher::publishReadings(const std::vector<SensorReading>& readings) {
    std::ostringstream oss;
    oss << "SENSORS:";
    for (size_t i = 0; i < readings.size(); ++i) {
        const auto& r = readings[i];
        oss << r.sensor_id << ":" << r.timestamp_ms << ":"
            << std::fixed << std::setprecision(4) << r.value << ":"
            << static_cast<int>(r.quality);
        if (i < readings.size() - 1) oss << ",";
    }
    std::lock_guard<std::mutex> lock(socket_mutex_);
    try {
        zmq::message_t msg(oss.str().data(), oss.str().size());
        return socket_.send(msg, zmq::send_flags::none);
    } catch (const zmq::error_t& e) {
        std::cerr << "ZMQ publish error: " << e.what() << std::endl;
        return false;
    }
}

bool ZmqPublisher::isBound() const {
    return bound_;
}

}