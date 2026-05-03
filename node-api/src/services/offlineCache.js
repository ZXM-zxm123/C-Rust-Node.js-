import Database from 'better-sqlite3';
import { v4 as uuidv4 } from 'uuid';
import logger from '../config/logger.js';

export class OfflineCache {
    constructor(dbPath = './data/offline_cache.db') {
        this.dbPath = dbPath;
        this.db = this.initDatabase();
    }

    initDatabase() {
        const dbDir = path.dirname(this.dbPath);
        if (!fs.existsSync(dbDir)) {
            fs.mkdirSync(dbDir, { recursive: true });
        }

        const db = new Database(this.dbPath);

        db.exec(`
            CREATE TABLE IF NOT EXISTS pending_uploads (
                id TEXT PRIMARY KEY,
                data TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                attempt_count INTEGER NOT NULL DEFAULT 0,
                last_attempt TEXT,
                status TEXT NOT NULL DEFAULT 'pending'
            );

            CREATE INDEX IF NOT EXISTS idx_status ON pending_uploads(status);
            CREATE INDEX IF NOT EXISTS idx_created_at ON pending_uploads(created_at);
        `);

        logger.info(`Offline cache initialized at ${this.dbPath}`);
        return db;
    }

    addBatch(data) {
        const id = uuidv4();
        const stmt = this.db.prepare(`
            INSERT INTO pending_uploads (id, data, status)
            VALUES (?, ?, 'pending')
        `);

        try {
            stmt.run(id, JSON.stringify(data));
            logger.debug(`Added batch ${id} to offline cache`);
            return id;
        } catch (error) {
            logger.error(`Failed to add batch to offline cache:`, error);
            throw error;
        }
    }

    getPendingBatches(limit = 100) {
        const stmt = this.db.prepare(`
            SELECT id, data, created_at, attempt_count, last_attempt
            FROM pending_uploads
            WHERE status = 'pending'
            ORDER BY created_at ASC
            LIMIT ?
        `);

        return stmt.all(limit).map(row => ({
            ...row,
            data: JSON.parse(row.data)
        }));
    }

    markAsSent(ids) {
        const placeholders = ids.map(() => '?').join(',');
        const stmt = this.db.prepare(`
            UPDATE pending_uploads
            SET status = 'sent'
            WHERE id IN (${placeholders})
        `);

        try {
            const result = stmt.run(...ids);
            logger.info(`Marked ${result.changes} batches as sent`);
            return result.changes;
        } catch (error) {
            logger.error(`Failed to mark batches as sent:`, error);
            throw error;
        }
    }

    markAsFailed(id, errorMessage = null) {
        const stmt = this.db.prepare(`
            UPDATE pending_uploads
            SET status = 'failed',
                attempt_count = attempt_count + 1,
                last_attempt = CURRENT_TIMESTAMP
            WHERE id = ?
        `);

        try {
            stmt.run(id);
            if (errorMessage) {
                logger.warn(`Batch ${id} marked as failed: ${errorMessage}`);
            }
        } catch (error) {
            logger.error(`Failed to mark batch as failed:`, error);
        }
    }

    getFailedBatches(maxAttempts = 3) {
        const stmt = this.db.prepare(`
            SELECT id, data, created_at, attempt_count, last_attempt
            FROM pending_uploads
            WHERE status = 'failed' AND attempt_count < ?
            ORDER BY created_at ASC
        `);

        return stmt.all(maxAttempts).map(row => ({
            ...row,
            data: JSON.parse(row.data)
        }));
    }

    retryFailed(maxAttempts = 3) {
        const stmt = this.db.prepare(`
            UPDATE pending_uploads
            SET status = 'pending'
            WHERE status = 'failed' AND attempt_count < ?
        `);

        try {
            const result = stmt.run(maxAttempts);
            logger.info(`Reset ${result.changes} failed batches for retry`);
            return result.changes;
        } catch (error) {
            logger.error(`Failed to retry failed batches:`, error);
            throw error;
        }
    }

    cleanup(olderThanDays = 7) {
        const cutoffDate = new Date();
        cutoffDate.setDate(cutoffDate.getDate() - olderThanDays);
        const cutoffStr = cutoffDate.toISOString();

        const stmt = this.db.prepare(`
            DELETE FROM pending_uploads
            WHERE status = 'sent' AND created_at < ?
        `);

        try {
            const result = stmt.run(cutoffStr);
            logger.info(`Cleaned up ${result.changes} old sent records`);
            return result.changes;
        } catch (error) {
            logger.error(`Failed to cleanup old records:`, error);
            throw error;
        }
    }

    getStats() {
        const stmt = this.db.prepare(`
            SELECT
                status,
                COUNT(*) as count,
                MAX(attempt_count) as max_attempts
            FROM pending_uploads
            GROUP BY status
        `);

        const rows = stmt.all();
        const stats = {
            pending: 0,
            sent: 0,
            failed: 0,
            total: 0
        };

        for (const row of rows) {
            stats[row.status] = row.count;
            stats.total += row.count;
        }

        return stats;
    }

    close() {
        if (this.db) {
            this.db.close();
            logger.info('Offline cache database closed');
        }
    }
}

import fs from 'fs';
import path from 'path';