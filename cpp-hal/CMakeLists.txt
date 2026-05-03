# C++ Hardware Abstraction Layer (HAL)
# Simulates sensor data and sends to Rust via ZMQ

cmake_minimum_required(VERSION 3.15)
project(cpp-hal VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

find_package(ZMQ REQUIRED)
find_package(Threads REQUIRED)
find_package(Protobuf REQUIRED)

include_directories(${CMAKE_CURRENT_SOURCE_DIR})

set(SOURCES
    src/main.cpp
    src/sensor_simulator.cpp
    src/zmq_sender.cpp
    src/hal_config.cpp
)

add_executable(cpp-hal ${SOURCES})

target_link_libraries(cpp-hal
    ZMQ::ZMQ
    Threads::Threads
    protobuf::libprotobuf
)

target_include_directories(cpp-hal PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/include
)

install(TARGETS cpp-hal DESTINATION bin)