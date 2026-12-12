-- Synthetic TrainerPro database schema at user_version 14: the schema released
-- before migration 15 removed the Intervals.icu integration. Frozen from the
-- migration history so upgrade scenarios start from what riders actually have.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE source_cache (
      source TEXT NOT NULL,
      key TEXT NOT NULL,
      content_hash TEXT,
      value TEXT NOT NULL,
      fetched_at INTEGER NOT NULL,
      PRIMARY KEY (source, key)
    );
CREATE TABLE workout_definitions (
      id TEXT PRIMARY KEY,
      tpw_json TEXT NOT NULL,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL,
      origin TEXT,
      origin_id INTEGER,
      origin_ref TEXT,
      retired_at_unix_ms INTEGER
    );
CREATE TABLE scheduled_workouts (
      id TEXT PRIMARY KEY,
      workout_definition_id TEXT NOT NULL
        REFERENCES workout_definitions(id) ON DELETE RESTRICT,
      scheduled_date_local TEXT NOT NULL,
      scheduled_time_local TEXT,
      scheduled_time_zone TEXT,
      removed_at_unix_ms INTEGER,
      created_at_unix_ms INTEGER NOT NULL,
      updated_at_unix_ms INTEGER NOT NULL,
      provider_connection_id TEXT REFERENCES provider_connections(id) ON DELETE RESTRICT,
      external_event_id TEXT,
      external_revision TEXT,
      last_synced_at_unix_ms INTEGER,
      CHECK (
        (scheduled_time_local IS NULL AND scheduled_time_zone IS NULL) OR
        (scheduled_time_local IS NOT NULL AND scheduled_time_zone IS NOT NULL)
      ),
      CHECK (
        (provider_connection_id IS NULL AND external_event_id IS NULL) OR
        (provider_connection_id IS NOT NULL AND external_event_id IS NOT NULL)
      ),
      CHECK (external_revision IS NULL OR external_event_id IS NOT NULL),
      CHECK (last_synced_at_unix_ms IS NULL OR external_event_id IS NOT NULL)
    );
CREATE INDEX scheduled_workouts_next_up
      ON scheduled_workouts(removed_at_unix_ms, scheduled_date_local,
                            scheduled_time_local);
CREATE UNIQUE INDEX scheduled_workouts_provider_event
      ON scheduled_workouts(provider_connection_id, external_event_id)
      WHERE provider_connection_id IS NOT NULL;
CREATE TABLE activities (
      id TEXT PRIMARY KEY,
      workout_definition_id TEXT REFERENCES workout_definitions(id) ON DELETE SET NULL,
      workout_name TEXT NOT NULL, started_at_unix_ms INTEGER NOT NULL,
      elapsed_s INTEGER NOT NULL, timer_s INTEGER NOT NULL,
      average_power_w INTEGER, max_power_w INTEGER, normalized_power_w INTEGER,
      intensity_factor REAL, training_stress_score REAL,
      average_heart_rate_bpm INTEGER, max_heart_rate_bpm INTEGER,
      average_cadence_rpm INTEGER, work_kj INTEGER,
      ftp_used_w INTEGER NOT NULL, final_intensity_multiplier REAL NOT NULL,
      fit_path TEXT NOT NULL, journal_path TEXT NOT NULL, completed_pct REAL NOT NULL,
      icu_activity_id TEXT,
      workout_session_id TEXT,
      workout_definition_snapshot_json TEXT,
      scheduled_workout_id TEXT REFERENCES scheduled_workouts(id) ON DELETE SET NULL
    );
CREATE UNIQUE INDEX activities_workout_session_id
      ON activities(workout_session_id);
CREATE TABLE "devices" (
      role TEXT PRIMARY KEY CHECK(role IN ('trainer','hrm','controller')),
      platform_id TEXT NOT NULL, name TEXT NOT NULL, last_connected_at INTEGER);
CREATE TABLE "provider_connections" (
      id TEXT PRIMARY KEY,
      provider TEXT NOT NULL CHECK(length(provider) > 0),
      external_account_id TEXT NOT NULL CHECK(length(external_account_id) > 0),
      display_name TEXT,
      time_zone TEXT CHECK(time_zone IS NULL OR length(time_zone) > 0),
      last_sync_succeeded_at_unix_ms INTEGER,
      last_sync_error TEXT,
      created_at_unix_ms INTEGER NOT NULL,
      updated_at_unix_ms INTEGER NOT NULL,
      disconnected_at_unix_ms INTEGER,
      UNIQUE(provider, external_account_id)
    );
CREATE UNIQUE INDEX provider_connections_one_active_account
      ON provider_connections(provider)
      WHERE disconnected_at_unix_ms IS NULL;
CREATE TABLE activity_uploads (
      activity_id TEXT NOT NULL REFERENCES activities(id) ON DELETE CASCADE,
      provider_connection_id TEXT NOT NULL REFERENCES provider_connections(id) ON DELETE RESTRICT,
      remote_activity_id TEXT NOT NULL CHECK(length(remote_activity_id) > 0),
      uploaded_at_unix_ms INTEGER NOT NULL,
      PRIMARY KEY(activity_id, provider_connection_id)
    );
PRAGMA user_version = 14;
