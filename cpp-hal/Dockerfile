FROM ubuntu:22.04 AS builder

RUN apt-get update && apt-get install -y \
    build-essential \
    cmake \
    libzmq3-dev \
    libprotobuf-dev \
    protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

COPY CMakeLists.txt .
COPY src ./src
COPY include ./include

RUN cmake -B build && cmake --build build -j$(nproc)

FROM ubuntu:22.04

RUN apt-get update && apt-get install -y \
    libzmq3 \
    libprotobuf17 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /build/cpp-hal /app
COPY hal_config.ini /app/

EXPOSE 5555

CMD ["./cpp-hal"]