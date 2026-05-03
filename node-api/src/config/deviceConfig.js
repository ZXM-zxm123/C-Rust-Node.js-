import fs from 'fs';
import path from 'path';
import yaml from 'js-yaml';

export class DeviceConfig {
    constructor() {
        this.deviceId = 'gateway-001';
        this.samplingIntervalMs = 1000;
        this.reportingIntervalMs = 60000;
        this.cloudEndpoint = 'http://localhost:8080/api/data';
        this.mqttBroker = 'mqtt://localhost:1883';
        this.mqttTopic = 'iot/gateway/data';
        this.reportingProtocol = 'http';
        this.enableOfflineCache = true;
        this.maxOfflineBatches = 1000;
        this.retryAttempts = 3;
        this.retryDelayMs = 5000;
    }

    loadFromFile(filepath) {
        try {
            const content = fs.readFileSync(filepath, 'utf8');
            const data = yaml.load(content);
            Object.assign(this, data);
            return true;
        } catch (error) {
            console.error(`Failed to load config from ${filepath}:`, error.message);
            return false;
        }
    }

    saveToFile(filepath) {
        try {
            const data = {
                deviceId: this.deviceId,
                samplingIntervalMs: this.samplingIntervalMs,
                reportingIntervalMs: this.reportingIntervalMs,
                cloudEndpoint: this.cloudEndpoint,
                mqttBroker: this.mqttBroker,
                mqttTopic: this.mqttTopic,
                reportingProtocol: this.reportingProtocol,
                enableOfflineCache: this.enableOfflineCache,
                maxOfflineBatches: this.maxOfflineBatches,
                retryAttempts: this.retryAttempts,
                retryDelayMs: this.retryDelayMs
            };
            const yamlContent = yaml.dump(data, { indent: 2 });
            fs.writeFileSync(filepath, yamlContent, 'utf8');
            return true;
        } catch (error) {
            console.error(`Failed to save config to ${filepath}:`, error.message);
            return false;
        }
    }

    updateFromObject(updates) {
        const allowedFields = [
            'samplingIntervalMs',
            'reportingIntervalMs',
            'cloudEndpoint',
            'mqttBroker',
            'mqttTopic',
            'reportingProtocol',
            'enableOfflineCache',
            'maxOfflineBatches',
            'retryAttempts',
            'retryDelayMs'
        ];

        for (const field of allowedFields) {
            if (updates[field] !== undefined) {
                this[field] = updates[field];
            }
        }
    }

    toJSON() {
        return {
            deviceId: this.deviceId,
            samplingIntervalMs: this.samplingIntervalMs,
            reportingIntervalMs: this.reportingIntervalMs,
            cloudEndpoint: this.cloudEndpoint,
            mqttBroker: this.mqttBroker,
            mqttTopic: this.mqttTopic,
            reportingProtocol: this.reportingProtocol,
            enableOfflineCache: this.enableOfflineCache,
            maxOfflineBatches: this.maxOfflineBatches,
            retryAttempts: this.retryAttempts,
            retryDelayMs: this.retryDelayMs
        };
    }
}

export const config = new DeviceConfig();