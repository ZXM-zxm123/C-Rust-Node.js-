import express from 'express';
import { config, DeviceConfig } from '../config/deviceConfig.js';
import { GatewayMonitor } from '../services/gatewayMonitor.js';
import { CloudReporter } from '../services/cloudReporter.js';
import { RustCommunicator } from '../services/rustCommunicator.js';
import logger from '../config/logger.js';

const router = express.Router();

let gatewayMonitor = null;
let cloudReporter = null;
let rustCommunicator = null;

export function initializeRoutes(gm, cr, rc) {
    gatewayMonitor = gm;
    cloudReporter = cr;
    rustCommunicator = rc;
}

router.get('/health', (req, res) => {
    const status = gatewayMonitor ? gatewayMonitor.getCombinedStatus() : {
        gateway: { isRunning: false },
        error: 'Gateway not initialized'
    };

    res.json(status);
});

router.get('/config', (req, res) => {
    res.json(config.toJSON());
});

router.put('/config', (req, res) => {
    try {
        const updates = req.body;

        if (updates.samplingIntervalMs !== undefined) {
            if (typeof updates.samplingIntervalMs !== 'number' || updates.samplingIntervalMs < 100) {
                return res.status(400).json({ error: 'Invalid samplingIntervalMs' });
            }
        }

        if (updates.reportingIntervalMs !== undefined) {
            if (typeof updates.reportingIntervalMs !== 'number' || updates.reportingIntervalMs < 1000) {
                return res.status(400).json({ error: 'Invalid reportingIntervalMs' });
            }
        }

        config.updateFromObject(updates);

        if (gatewayMonitor) {
            gatewayMonitor.updateConfig(updates);
        }

        logger.info('Device config updated via API');

        res.json({
            status: 'updated',
            config: config.toJSON()
        });

    } catch (error) {
        logger.error('Failed to update config:', error);
        res.status(500).json({ error: error.message });
    }
});

router.get('/status', (req, res) => {
    if (!gatewayMonitor) {
        return res.status(503).json({ error: 'Gateway not initialized' });
    }

    res.json(gatewayMonitor.getCombinedStatus());
});

router.get('/status/rust', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const status = await rustCommunicator.getSystemStatus();
        res.json(status);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.get('/status/cloud', async (req, res) => {
    if (!cloudReporter) {
        return res.status(503).json({ error: 'Cloud reporter not initialized' });
    }

    try {
        const status = cloudReporter.getStatus();
        const health = await cloudReporter.healthCheck();
        res.json({ ...status, health });
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.get('/data/aggregations', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const { from, to } = req.query;
        const fromTimestamp = from ? parseInt(from) : null;
        const toTimestamp = to ? parseInt(to) : null;

        const data = await rustCommunicator.getAggregatedData(fromTimestamp, toTimestamp);

        res.json({
            count: data.length,
            data: data
        });

    } catch (error) {
        logger.error('Failed to fetch aggregations:', error);
        res.status(500).json({ error: error.message });
    }
});

router.get('/data/pending', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const pending = await rustCommunicator.getPendingAggregations();
        res.json(pending);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.post('/data/flush', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const result = await rustCommunicator.flushAggregations();
        res.json(result);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.get('/filter/config', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const filterConfig = await rustCommunicator.getFilterConfig();
        res.json(filterConfig);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.put('/filter/config', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const config = req.body;
        const result = await rustCommunicator.updateFilterConfig(config);
        res.json(result);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.post('/filter/clear', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const result = await rustCommunicator.clearFilterWindow();
        res.json(result);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.get('/stats', async (req, res) => {
    if (!rustCommunicator) {
        return res.status(503).json({ error: 'Rust communicator not initialized' });
    }

    try {
        const stats = await rustCommunicator.getStats();
        res.json(stats);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.get('/network/health', async (req, res) => {
    if (!cloudReporter) {
        return res.status(503).json({ error: 'Cloud reporter not initialized' });
    }

    try {
        const health = await cloudReporter.healthCheck();
        res.json(health);
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

router.post('/reconnect', async (req, res) => {
    if (!cloudReporter) {
        return res.status(503).json({ error: 'Cloud reporter not initialized' });
    }

    try {
        cloudReporter.networkStatus = await cloudReporter.checkNetworkStatus();
        if (cloudReporter.networkStatus === 'online') {
            await cloudReporter.processOfflineCache();
        }
        res.json({ status: 'reconnected', networkStatus: cloudReporter.networkStatus });
    } catch (error) {
        res.status(500).json({ error: error.message });
    }
});

export default router;