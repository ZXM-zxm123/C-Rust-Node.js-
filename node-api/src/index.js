import express from 'express';
import { config } from './config/deviceConfig.js';
import logger from './config/logger.js';
import { GatewayMonitor } from './services/gatewayMonitor.js';
import { CloudReporter } from './services/cloudReporter.js';
import { RustCommunicator } from './services/rustCommunicator.js';
import gatewayRoutes, { initializeRoutes } from './routes/gateway.js';

const PORT = process.env.PORT || 8080;

const app = express();

app.use(express.json());
app.use(express.urlencoded({ extended: true }));

app.use((req, res, next) => {
    const start = Date.now();
    res.on('finish', () => {
        const duration = Date.now() - start;
        logger.debug(`${req.method} ${req.path} ${res.statusCode} ${duration}ms`);
    });
    next();
});

app.get('/', (req, res) => {
    res.json({
        service: 'IoT Gateway Node.js API',
        version: '1.0.0',
        endpoints: {
            health: 'GET /api/health',
            config: 'GET/PUT /api/config',
            status: 'GET /api/status',
            rustStatus: 'GET /api/status/rust',
            cloudStatus: 'GET /api/status/cloud',
            aggregations: 'GET /api/data/aggregations',
            pending: 'GET /api/data/pending',
            flush: 'POST /api/data/flush',
            filterConfig: 'GET/PUT /api/filter/config',
            filterClear: 'POST /api/filter/clear',
            stats: 'GET /api/stats',
            networkHealth: 'GET /api/network/health',
            reconnect: 'POST /api/reconnect'
        }
    });
});

app.use('/api', gatewayRoutes);

app.use((err, req, res, next) => {
    logger.error('Unhandled error:', err);
    res.status(500).json({ error: 'Internal server error' });
});

app.use((req, res) => {
    res.status(404).json({ error: 'Not found' });
});

async function main() {
    logger.info('Starting IoT Gateway Node.js API');

    const configPath = process.env.CONFIG_FILE || './config/gateway.yaml';
    if (config.loadFromFile(configPath)) {
        logger.info(`Loaded config from ${configPath}`);
    }

    logger.info('Initializing services...');

    const cloudReporter = new CloudReporter();
    await cloudReporter.initialize();

    const rustCommunicator = new RustCommunicator('http://localhost:3000');

    const gatewayMonitor = new GatewayMonitor();
    await gatewayMonitor.initialize();

    initializeRoutes(gatewayMonitor, cloudReporter, rustCommunicator);

    const server = app.listen(PORT, () => {
        logger.info(`Server listening on port ${PORT}`);
        logger.info(`API documentation: http://localhost:${PORT}/`);
    });

    gatewayMonitor.start();

    const shutdown = async (signal) => {
        logger.info(`Received ${signal}, shutting down gracefully...`);

        gatewayMonitor.stop();
        await cloudReporter.shutdown();

        server.close(() => {
            logger.info('Server closed');
            process.exit(0);
        });

        setTimeout(() => {
            logger.error('Forced shutdown after timeout');
            process.exit(1);
        }, 10000);
    };

    process.on('SIGTERM', () => shutdown('SIGTERM'));
    process.on('SIGINT', () => shutdown('SIGINT'));

    process.on('uncaughtException', (error) => {
        logger.error('Uncaught exception:', error);
        shutdown('uncaughtException');
    });

    process.on('unhandledRejection', (reason, promise) => {
        logger.error('Unhandled rejection at:', promise, 'reason:', reason);
    });

    logger.info('IoT Gateway started successfully');
}

main().catch((error) => {
    logger.error('Failed to start:', error);
    process.exit(1);
});