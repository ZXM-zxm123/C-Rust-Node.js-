import axios from 'axios';
import mqtt from 'mqtt';
import logger from '../config/logger.js';
import { OfflineCache } from './offlineCache.js';
import { config } from '../config/deviceConfig.js';

export class CloudReporter {
    constructor() {
        this.offlineCache = new OfflineCache();
        this.mqttClient = null;
        this.isConnected = false;
        this.networkStatus = 'online';
        this.lastSuccessfulUpload = null;
        this.uploadQueue = [];
        this.processingQueue = false;
    }

    async initialize() {
        if (config.reportingProtocol === 'mqtt') {
            await this.initMqtt();
        }

        this.startNetworkMonitor();
        this.startPeriodicRetry();

        logger.info('Cloud reporter initialized');
    }

    async initMqtt() {
        return new Promise((resolve, reject) => {
            try {
                this.mqttClient = mqtt.connect(config.mqttBroker, {
                    clientId: `gateway-${config.deviceId}`,
                    clean: true,
                    connectTimeout: 5000,
                    reconnectPeriod: 5000
                });

                this.mqttClient.on('connect', () => {
                    this.isConnected = true;
                    logger.info('Connected to MQTT broker');
                    this.processOfflineCache();
                    resolve();
                });

                this.mqttClient.on('error', (error) => {
                    logger.error('MQTT error:', error.message);
                    this.isConnected = false;
                });

                this.mqttClient.on('close', () => {
                    this.isConnected = false;
                    logger.warn('MQTT connection closed');
                });

                this.mqttClient.on('reconnect', () => {
                    logger.info('Reconnecting to MQTT broker...');
                });

                setTimeout(() => {
                    if (!this.isConnected) {
                        logger.warn('MQTT connection timeout, proceeding without MQTT');
                        resolve();
                    }
                }, 6000);

            } catch (error) {
                logger.error('Failed to initialize MQTT:', error.message);
                resolve();
            }
        });
    }

    startNetworkMonitor() {
        setInterval(async () => {
            const previousStatus = this.networkStatus;
            this.networkStatus = await this.checkNetworkStatus();

            if (previousStatus === 'offline' && this.networkStatus === 'online') {
                logger.info('Network connection restored');
                this.lastSuccessfulUpload = new Date();
                await this.processOfflineCache();
            }
        }, 10000);
    }

    async checkNetworkStatus() {
        try {
            if (config.reportingProtocol === 'http') {
                await axios.get(config.cloudEndpoint, {
                    timeout: 5000,
                    method: 'HEAD'
                });
            }
            return 'online';
        } catch (error) {
            return 'offline';
        }
    }

    async reportData(data) {
        const payload = {
            deviceId: config.deviceId,
            timestamp: new Date().toISOString(),
            data: data
        };

        if (this.networkStatus === 'offline') {
            return this.queueForOfflineUpload(payload);
        }

        return this.sendToCloud(payload);
    }

    async sendToCloud(payload) {
        const maxRetries = config.retryAttempts;

        for (let attempt = 1; attempt <= maxRetries; attempt++) {
            try {
                if (config.reportingProtocol === 'mqtt' && this.isConnected) {
                    await this.sendViaMqtt(payload);
                } else {
                    await this.sendViaHttp(payload);
                }

                this.lastSuccessfulUpload = new Date();
                logger.debug('Data sent to cloud successfully');
                return { success: true, timestamp: this.lastSuccessfulUpload };

            } catch (error) {
                logger.warn(`Cloud upload attempt ${attempt}/${maxRetries} failed:`, error.message);

                if (attempt < maxRetries) {
                    await this.sleep(config.retryDelayMs);
                }
            }
        }

        logger.error('All cloud upload attempts failed, queuing for offline');
        return this.queueForOfflineUpload(payload);
    }

    async sendViaHttp(payload) {
        const response = await axios.post(config.cloudEndpoint, payload, {
            timeout: 10000,
            headers: {
                'Content-Type': 'application/json',
                'X-Device-ID': config.deviceId
            }
        });

        return response.data;
    }

    async sendViaMqtt(payload) {
        return new Promise((resolve, reject) => {
            const message = JSON.stringify(payload);

            this.mqttClient.publish(
                config.mqttTopic,
                message,
                { qos: 1 },
                (error) => {
                    if (error) {
                        reject(error);
                    } else {
                        resolve();
                    }
                }
            );
        });
    }

    queueForOfflineUpload(payload) {
        if (!config.enableOfflineCache) {
            logger.warn('Offline cache disabled, data will be lost');
            return { success: false, queued: false };
        }

        const batchId = this.offlineCache.addBatch(payload);
        logger.info(`Data queued for offline upload: ${batchId}`);

        return { success: false, queued: true, batchId };
    }

    async processOfflineCache() {
        if (this.processingQueue) {
            return;
        }

        this.processingQueue = true;

        try {
            const pendingBatches = this.offlineCache.getPendingBatches(50);

            for (const batch of pendingBatches) {
                if (this.networkStatus === 'offline') {
                    break;
                }

                try {
                    if (config.reportingProtocol === 'mqtt' && this.isConnected) {
                        await this.sendViaMqtt(batch.data);
                    } else {
                        await this.sendViaHttp(batch.data);
                    }

                    this.offlineCache.markAsSent([batch.id]);
                    logger.info(`Uploaded offline batch ${batch.id}`);

                } catch (error) {
                    logger.warn(`Failed to upload batch ${batch.id}:`, error.message);
                    this.offlineCache.markAsFailed(batch.id, error.message);
                }
            }

            this.offlineCache.retryFailed(config.retryAttempts);
            this.offlineCache.cleanup(7);

        } finally {
            this.processingQueue = false;
        }
    }

    startPeriodicRetry() {
        setInterval(async () => {
            if (this.networkStatus === 'online') {
                await this.processOfflineCache();
            }
        }, 60000);
    }

    getStatus() {
        const pendingStats = this.offlineCache.getStats();

        return {
            isConnected: this.isConnected,
            networkStatus: this.networkStatus,
            lastSuccessfulUpload: this.lastSuccessfulUpload,
            offlineCache: pendingStats,
            reportingProtocol: config.reportingProtocol,
            cloudEndpoint: config.cloudEndpoint
        };
    }

    async healthCheck() {
        try {
            if (config.reportingProtocol === 'http') {
                const response = await axios.get(`${config.cloudEndpoint}/health`, {
                    timeout: 5000
                });
                return { healthy: true, response: response.data };
            } else if (config.reportingProtocol === 'mqtt') {
                return { healthy: this.isConnected };
            }
        } catch (error) {
            return { healthy: false, error: error.message };
        }

        return { healthy: false, error: 'Unknown protocol' };
    }

    sleep(ms) {
        return new Promise(resolve => setTimeout(resolve, ms));
    }

    async shutdown() {
        this.offlineCache.close();

        if (this.mqttClient) {
            this.mqttClient.end();
        }

        logger.info('Cloud reporter shut down');
    }
}

import fs from 'fs';
import path from 'path';