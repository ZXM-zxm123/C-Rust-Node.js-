import { RustCommunicator } from './rustCommunicator.js';
import { CloudReporter } from './cloudReporter.js';
import { config } from '../config/deviceConfig.js';
import logger from '../config/logger.js';

export class GatewayMonitor {
    constructor() {
        this.rustCommunicator = new RustCommunicator('http://localhost:3000');
        this.cloudReporter = new CloudReporter();
        this.isRunning = false;
        this.reportingInterval = null;
        this.healthCheckInterval = null;
        this.lastAggregationFetch = null;
    }

    async initialize() {
        await this.cloudReporter.initialize();
        logger.info('Gateway monitor initialized');
    }

    start() {
        if (this.isRunning) {
            logger.warn('Gateway monitor already running');
            return;
        }

        this.isRunning = true;

        this.reportingInterval = setInterval(
            () => this.processReportingCycle(),
            config.reportingIntervalMs
        );

        this.healthCheckInterval = setInterval(
            () => this.performHealthCheck(),
            30000
        );

        this.processReportingCycle();

        logger.info(`Gateway monitor started (reporting every ${config.reportingIntervalMs}ms)`);
    }

    stop() {
        if (!this.isRunning) {
            return;
        }

        this.isRunning = false;

        if (this.reportingInterval) {
            clearInterval(this.reportingInterval);
            this.reportingInterval = null;
        }

        if (this.healthCheckInterval) {
            clearInterval(this.healthCheckInterval);
            this.healthCheckInterval = null;
        }

        logger.info('Gateway monitor stopped');
    }

    async processReportingCycle() {
        try {
            const rustConnected = await this.rustCommunicator.checkConnection();

            if (!rustConnected) {
                logger.warn('Rust backend not connected, skipping reporting cycle');
                return;
            }

            const pendingData = await this.rustCommunicator.getPendingAggregations();
            logger.debug(`Pending: ${pendingData.pending_aggregations} aggregations, ${pendingData.pending_uploads} uploads`);

            const aggregations = await this.rustCommunicator.getAggregatedData(
                this.lastAggregationFetch
            );

            if (aggregations.length > 0) {
                logger.info(`Fetched ${aggregations.length} aggregations from Rust`);

                const result = await this.cloudReporter.reportData(aggregations);

                if (result.success) {
                    this.lastAggregationFetch = Date.now();
                }

                logger.info(`Cloud reporting result: success=${result.success}, queued=${result.queued || false}`);
            }

            const status = this.getCombinedStatus();
            logger.debug('Gateway status:', status);

        } catch (error) {
            logger.error('Error in reporting cycle:', error.message);
        }
    }

    async performHealthCheck() {
        try {
            const rustHealth = await this.rustCommunicator.checkConnection();
            const cloudHealth = await this.cloudReporter.healthCheck();
            const rustStatus = rustHealth ? await this.rustCommunicator.getSystemStatus() : null;

            const healthReport = {
                timestamp: new Date().toISOString(),
                rustBackend: {
                    connected: rustHealth,
                    status: rustStatus
                },
                cloudReporter: cloudHealth,
                networkStatus: this.cloudReporter.networkStatus,
                mqttConnected: this.cloudReporter.isConnected
            };

            if (!rustHealth || !cloudHealth.healthy) {
                logger.warn('Health check issues detected:', healthReport);
            }

            return healthReport;

        } catch (error) {
            logger.error('Health check failed:', error.message);
            return {
                timestamp: new Date().toISOString(),
                error: error.message
            };
        }
    }

    getCombinedStatus() {
        return {
            gateway: {
                isRunning: this.isRunning,
                deviceId: config.deviceId,
                samplingInterval: config.samplingIntervalMs,
                reportingInterval: config.reportingIntervalMs
            },
            rustBackend: this.rustCommunicator.getStatus(),
            cloudReporter: this.cloudReporter.getStatus(),
            lastAggregationFetch: this.lastAggregationFetch
        };
    }

    async updateConfig(updates) {
        config.updateFromObject(updates);

        if (updates.reportingIntervalMs && this.isRunning) {
            this.stop();
            this.start();
        }

        logger.info('Gateway config updated');
    }

    async shutdown() {
        this.stop();
        await this.cloudReporter.shutdown();
        logger.info('Gateway monitor shut down');
    }
}

export default GatewayMonitor;