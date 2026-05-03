import axios from 'axios';
import logger from '../config/logger.js';

export class RustCommunicator {
    constructor(rustEndpoint = 'http://localhost:3000') {
        this.rustEndpoint = rustEndpoint;
        this.lastFetchTimestamp = null;
        this.isConnected = false;
        this.errorCount = 0;
        this.maxErrors = 5;
    }

    async checkConnection() {
        try {
            const response = await axios.get(`${this.rustEndpoint}/health`, {
                timeout: 3000
            });
            this.isConnected = response.status === 200;
            this.errorCount = 0;
            return this.isConnected;
        } catch (error) {
            this.errorCount++;
            this.isConnected = false;

            if (this.errorCount >= this.maxErrors) {
                logger.error(`Rust backend connection issues: ${error.message}`);
            }

            return false;
        }
    }

    async getAggregatedData(fromTimestamp = null, toTimestamp = null) {
        try {
            let url = `${this.rustEndpoint}/api/aggregations`;

            if (fromTimestamp && toTimestamp) {
                url += `?from=${fromTimestamp}&to=${toTimestamp}`;
            }

            const response = await axios.get(url, {
                timeout: 10000
            });

            if (response.data && response.data.data) {
                this.lastFetchTimestamp = Date.now();
                return response.data.data;
            }

            return [];

        } catch (error) {
            logger.error('Failed to fetch aggregated data from Rust:', error.message);
            throw error;
        }
    }

    async getPendingAggregations() {
        try {
            const response = await axios.get(`${this.rustEndpoint}/api/pending`, {
                timeout: 5000
            });

            return response.data;

        } catch (error) {
            logger.error('Failed to fetch pending aggregations:', error.message);
            throw error;
        }
    }

    async getSystemStatus() {
        try {
            const response = await axios.get(`${this.rustEndpoint}/health`, {
                timeout: 5000
            });

            return response.data;

        } catch (error) {
            logger.error('Failed to fetch system status from Rust:', error.message);
            throw error;
        }
    }

    async getFilterConfig() {
        try {
            const response = await axios.get(`${this.rustEndpoint}/api/filter/config`, {
                timeout: 5000
            });

            return response.data;

        } catch (error) {
            logger.error('Failed to fetch filter config:', error.message);
            throw error;
        }
    }

    async updateFilterConfig(config) {
        try {
            const response = await axios.put(
                `${this.rustEndpoint}/api/filter/config`,
                config,
                {
                    timeout: 5000,
                    headers: { 'Content-Type': 'application/json' }
                }
            );

            logger.info('Filter config updated in Rust backend');
            return response.data;

        } catch (error) {
            logger.error('Failed to update filter config:', error.message);
            throw error;
        }
    }

    async getStats() {
        try {
            const response = await axios.get(`${this.rustEndpoint}/api/stats`, {
                timeout: 5000
            });

            return response.data;

        } catch (error) {
            logger.error('Failed to fetch stats:', error.message);
            throw error;
        }
    }

    async flushAggregations() {
        try {
            const response = await axios.post(`${this.rustEndpoint}/api/flush`, {}, {
                timeout: 5000
            });

            logger.info('Aggregations flushed');
            return response.data;

        } catch (error) {
            logger.error('Failed to flush aggregations:', error.message);
            throw error;
        }
    }

    async clearFilterWindow() {
        try {
            const response = await axios.post(`${this.rustEndpoint}/api/filter/clear`, {}, {
                timeout: 5000
            });

            logger.info('Filter window cleared');
            return response.data;

        } catch (error) {
            logger.error('Failed to clear filter window:', error.message);
            throw error;
        }
    }

    getStatus() {
        return {
            isConnected: this.isConnected,
            lastFetchTimestamp: this.lastFetchTimestamp,
            errorCount: this.errorCount,
            rustEndpoint: this.rustEndpoint
        };
    }
}

export default RustCommunicator;