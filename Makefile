.PHONY: all build run stop clean test docker-build docker-up docker-down install-rust install-cpp

all: install-cpp install-rust install-node

install-cpp:
	@echo "Installing C++ dependencies..."
	@if command -v cmake >/dev/null 2>&1; then \
		cd cpp-hal && mkdir -p build && cd build && cmake .. && make; \
	else \
		echo "cmake not found. Please install cmake."; \
	fi

install-rust:
	@echo "Installing Rust backend..."
	@if command -v cargo >/dev/null 2>&1; then \
		cd rust-backend && cargo build --release; \
	else \
		echo "Rust not found. Please install Rust."; \
	fi

install-node:
	@echo "Installing Node.js dependencies..."
	@if command -v npm >/dev/null 2>&1; then \
		cd node-api && npm install; \
	else \
		echo "npm not found. Please install Node.js."; \
	fi

build: install-cpp install-rust install-node

run-cpp:
	@echo "Starting C++ HAL..."
	@cd cpp-hal/build && ./cpp-hal

run-rust:
	@echo "Starting Rust backend..."
	@cd rust-backend && cargo run --release

run-node:
	@echo "Starting Node.js API..."
	@cd node-api && npm start

run: run-cpp run-rust run-node

stop:
	@pkill -f cpp-hal || true
	@pkill -f rust-backend || true
	@echo "Stopped all services"

clean:
	@cd cpp-hal && rm -rf build
	@cd rust-backend && cargo clean
	@cd node-api && rm -rf node_modules

test:
	@cd rust-backend && cargo test
	@cd node-api && npm test

docker-build:
	docker-compose build

docker-up:
	docker-compose up -d

docker-down:
	docker-compose down

docker-logs:
	docker-compose logs -f

status:
	@echo "Checking service status..."
	@ps aux | grep -E "(cpp-hal|rust-backend|node)" | grep -v grep || echo "No services running"

help:
	@echo "Available targets:"
	@echo "  install-cpp  - Install and build C++ HAL"
	@echo "  install-rust - Install and build Rust backend"
	@echo "  install-node - Install Node.js dependencies"
	@echo "  build        - Build all components"
	@echo "  run-cpp      - Run C++ HAL"
	@echo "  run-rust     - Run Rust backend"
	@echo "  run-node     - Run Node.js API"
	@echo "  run          - Run all services"
	@echo "  stop         - Stop all services"
	@echo "  clean        - Clean build artifacts"
	@echo "  test         - Run tests"
	@echo "  docker-build - Build Docker images"
	@echo "  docker-up    - Start Docker containers"
	@echo "  docker-down  - Stop Docker containers"