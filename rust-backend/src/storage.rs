use crate::sensor::{AggregatedData, SensorReading, SystemStatus};
use parking_lot::Mutex;
use rusqlite::{params, Connection, Result as SqliteResult};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};

pub struct Storage {
    conn: Arc<Mutex<Connection>>,
    db_path: String,
    start_time: Instant,
}

impl Storage {
    pub fn new(db_path: &str) -> Result<Self, StorageError> {
        let conn = Connection::open(db_path)
            .map_err(|e| StorageError::ConnectionFailed(e.to_string()))?;

        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path: db_path.to_string(),
            start_time: Instant::now(),
        };

        storage.init_schema()?;

        info!("Storage initialized at {}", db_path);
        Ok(storage)
    }

    pub fn new_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| StorageError::ConnectionFailed(e.to_string()))?;

        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path: ":memory:".to_string(),
            start_time: Instant::now(),
        };

        storage.init_schema()?;

        Ok(storage)
    }

    fn init_schema(&self) -> Result<(), StorageError> {
        let conn = self.conn.lock();

        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS raw_readings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sensor_id INTEGER NOT NULL,
                timestamp_ms INTEGER NOT NULL,
                value REAL NOT NULL,
                quality INTEGER NOT NULL,
                validated INTEGER NOT NULL DEFAULT 0,
                filtered_value REAL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );

            CREATE INDEX IF NOT EXISTS idx_raw_readings_sensor_time
            ON raw_readings(sensor_id, timestamp_ms);

            CREATE TABLE IF NOT EXISTS aggregated_data (
                id TEXT PRIMARY KEY,
                sensor_id INTEGER NOT NULL,
                minute_bucket INTEGER NOT NULL,
                count INTEGER NOT NULL,
                min_value REAL NOT NULL,
                max_value REAL NOT NULL,
                avg_value REAL NOT NULL,
                std_dev REAL NOT NULL,
                quality_avg REAL NOT NULL,
                created_at TEXT NOT NULL,
                synced INTEGER NOT NULL DEFAULT 0,
                synced_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_aggregated_sensor_bucket
            ON aggregated_data(sensor_id, minute_bucket);

            CREATE INDEX IF NOT EXISTS idx_aggregated_synced
            ON aggregated_data(synced);

            CREATE TABLE IF NOT EXISTS pending_upload (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                aggregated_id TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(aggregated_id)
            );

            CREATE TABLE IF NOT EXISTS system_stats (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                total_readings_received INTEGER NOT NULL DEFAULT 0,
                total_readings_validated INTEGER NOT NULL DEFAULT 0,
                total_readings_filtered INTEGER NOT NULL DEFAULT 0,
                total_aggregations INTEGER NOT NULL DEFAULT 0,
                last_reading_timestamp INTEGER,
                last_aggregation_timestamp INTEGER,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );

            INSERT OR IGNORE INTO system_stats (id) VALUES (1);
            "#,
        )
        .map_err(|e| StorageError::SchemaInitFailed(e.to_string()))?;

        debug!("Database schema initialized");
        Ok(())
    }

    pub fn store_reading(&self, reading: &SensorReading) -> Result<(), StorageError> {
        let conn = self.conn.lock();

        conn.execute(
            "INSERT INTO raw_readings (sensor_id, timestamp_ms, value, quality, validated, filtered_value) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                reading.sensor_id,
                reading.timestamp_ms,
                reading.value,
                reading.quality,
                reading.validated as i32,
                reading.filtered_value,
            ],
        )
        .map_err(|e| StorageError::InsertFailed(e.to_string()))?;

        self.increment_stat(&conn, "total_readings_received")?;

        if reading.validated {
            self.increment_stat(&conn, "total_readings_validated")?;
        }

        if reading.filtered_value.is_some() {
            self.increment_stat(&conn, "total_readings_filtered")?;
        }

        Ok(())
    }

    pub fn store_readings(&self, readings: &[SensorReading]) -> Result<usize, StorageError> {
        let conn = self.conn.lock();
        let mut count = 0;

        for reading in readings {
            conn.execute(
                "INSERT INTO raw_readings (sensor_id, timestamp_ms, value, quality, validated, filtered_value) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    reading.sensor_id,
                    reading.timestamp_ms,
                    reading.value,
                    reading.quality,
                    reading.validated as i32,
                    reading.filtered_value,
                ],
            )
            .map_err(|e| StorageError::InsertFailed(e.to_string()))?;
            count += 1;
        }

        self.increment_stat(&conn, "total_readings_received")?;

        Ok(count)
    }

    pub fn store_aggregation(&self, data: &AggregatedData) -> Result<(), StorageError> {
        let conn = self.conn.lock();

        conn.execute(
            "INSERT OR REPLACE INTO aggregated_data (id, sensor_id, minute_bucket, count, min_value, max_value, avg_value, std_dev, quality_avg, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                data.id,
                data.sensor_id,
                data.minute_bucket,
                data.count,
                data.min_value,
                data.max_value,
                data.avg_value,
                data.std_dev,
                data.quality_avg,
                data.created_at.to_rfc3339(),
            ],
        )
        .map_err(|e| StorageError::InsertFailed(e.to_string()))?;

        conn.execute(
            "INSERT INTO pending_upload (aggregated_id) VALUES (?1)",
            params![data.id],
        )
        .map_err(|e| StorageError::InsertFailed(e.to_string()))?;

        self.increment_stat(&conn, "total_aggregations")?;

        Ok(())
    }

    pub fn get_unsynced_aggregations(&self, limit: usize) -> Result<Vec<AggregatedData>, StorageError> {
        let conn = self.conn.lock();

        let mut stmt = conn
            .prepare(
                "SELECT id, sensor_id, minute_bucket, count, min_value, max_value, avg_value, std_dev, quality_avg, created_at FROM aggregated_data WHERE synced = 0 ORDER BY minute_bucket ASC LIMIT ?1",
            )
            .map_err(|e| StorageError::QueryFailed(e.to_string()))?;

        let rows = stmt
            .query_map([limit], |row| {
                Ok(AggregatedData {
                    id: row.get(0)?,
                    sensor_id: row.get(1)?,
                    minute_bucket: row.get(2)?,
                    count: row.get(3)?,
                    min_value: row.get(4)?,
                    max_value: row.get(5)?,
                    avg_value: row.get(6)?,
                    std_dev: row.get(7)?,
                    quality_avg: row.get(8)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(9)?)
                        .unwrap_or_else(|_| chrono::Utc::now().into())
                        .with_timezone(&chrono::Utc),
                })
            })
            .map_err(|e| StorageError::QueryFailed(e.to_string()))?;

        let mut results = Vec::new();
        for row in rows {
            if let Ok(data) = row {
                results.push(data);
            }
        }

        Ok(results)
    }

    pub fn mark_as_synced(&self, ids: &[String]) -> Result<usize, StorageError> {
        let conn = self.conn.lock();
        let mut count = 0;

        for id in ids {
            let affected = conn
                .execute(
                    "UPDATE aggregated_data SET synced = 1, synced_at = CURRENT_TIMESTAMP WHERE id = ?1 AND synced = 0",
                    params![id],
                )
                .map_err(|e| StorageError::UpdateFailed(e.to_string()))?;
            count += affected;
        }

        Ok(count)
    }

    pub fn get_pending_upload_count(&self) -> Result<usize, StorageError> {
        let conn = self.conn.lock();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_upload", [], |row| row.get(0))
            .map_err(|e| StorageError::QueryFailed(e.to_string()))?;

        Ok(count as usize)
    }

    fn increment_stat(&self, conn: &Connection, stat_name: &str) -> Result<(), StorageError> {
        let column = match stat_name {
            "total_readings_received" => "total_readings_received",
            "total_readings_validated" => "total_readings_validated",
            "total_readings_filtered" => "total_readings_filtered",
            "total_aggregations" => "total_aggregations",
            _ => return Ok(()),
        };

        conn.execute(
            &format!("UPDATE system_stats SET {} = {} + 1, updated_at = CURRENT_TIMESTAMP WHERE id = 1", column, column),
            [],
        )
        .map_err(|e| StorageError::UpdateFailed(e.to_string()))?;

        Ok(())
    }

    pub fn get_system_status(&self, zmq_connected: bool) -> Result<SystemStatus, StorageError> {
        let conn = self.conn.lock();

        let row = conn
            .query_row(
                "SELECT total_readings_received, total_readings_validated, total_readings_filtered, total_aggregations, last_reading_timestamp, last_aggregation_timestamp FROM system_stats WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                    ))
                },
            )
            .map_err(|e| StorageError::QueryFailed(e.to_string()))?;

        Ok(SystemStatus {
            uptime_seconds: self.start_time.elapsed().as_secs(),
            total_readings_received: row.0 as u64,
            total_readings_validated: row.1 as u64,
            total_readings_filtered: row.2 as u64,
            total_aggregations: row.3 as u64,
            zmq_connected,
            storage_healthy: true,
            last_reading_timestamp: row.4,
            last_aggregation_timestamp: row.5,
        })
    }

    pub fn cleanup_old_data(&self, max_age_days: i64) -> Result<(usize, usize), StorageError> {
        let conn = self.conn.lock();

        let cutoff_ms = chrono::Utc::now().timestamp_millis() - (max_age_days * 24 * 60 * 60 * 1000);

        let raw_deleted = conn
            .execute("DELETE FROM raw_readings WHERE timestamp_ms < ?1", params![cutoff_ms])
            .map_err(|e| StorageError::DeleteFailed(e.to_string()))?;

        let aggregated_deleted = conn
            .execute("DELETE FROM aggregated_data WHERE minute_bucket < ?1 AND synced = 1", params![cutoff_ms])
            .map_err(|e| StorageError::DeleteFailed(e.to_string()))?;

        info!("Cleaned up {} raw readings and {} aggregated data", raw_deleted, aggregated_deleted);

        Ok((raw_deleted, aggregated_deleted))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Failed to connect to database: {0}")]
    ConnectionFailed(String),

    #[error("Failed to initialize schema: {0}")]
    SchemaInitFailed(String),

    #[error("Failed to insert data: {0}")]
    InsertFailed(String),

    #[error("Failed to query data: {0}")]
    QueryFailed(String),

    #[error("Failed to update data: {0}")]
    UpdateFailed(String),

    #[error("Failed to delete data: {0}")]
    DeleteFailed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_storage_in_memory() {
        let storage = Storage::new_in_memory().unwrap();
        let reading = SensorReading::new(0, 1000000, 25.0, 100);
        storage.store_reading(&reading).unwrap();
    }
}