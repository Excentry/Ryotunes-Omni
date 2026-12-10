//! Local SQLite state. `rusqlite` (bundled) sits behind a Mutex because the app uses one
//! low-write-volume database and does not need an async connection pool.

use std::sync::Mutex;

use rusqlite::Connection;

pub mod spotify_import;

const LYRICS_CACHE_MAX_ROWS: i64 = 5_000;
const SCHEMA_VERSION: i64 = 3;

pub struct Db(Mutex<Connection>);

/// Settings that hold credentials. They are sealed through [`crate::secrets`] before they reach
/// the file (DPAPI on Windows) and opened when read; `settings_for_keys` never serves them.
const SECRET_SETTINGS: [&str; 2] = ["session_cookie", "lastfm_session_key"];

/// The value to store for `key`: sealed when it is a credential, unchanged otherwise. Empty values
/// mean "signed out" and stay empty. If sealing fails the value is stored as before, so a broken
/// OS cipher costs confidentiality at rest, never the sign-in itself.
fn seal_setting(key: &str, value: &str) -> String {
    if value.is_empty() || !SECRET_SETTINGS.contains(&key) {
        return value.to_owned();
    }
    crate::secrets::seal(value).unwrap_or_else(|error| {
        tracing::warn!(setting_key = key, %error, "could not seal credential; storing it unsealed");
        value.to_owned()
    })
}

/// Seal credentials an older build stored as plaintext. Runs on every open and is a no-op once
/// everything is sealed (and always on platforms where sealing is the identity).
fn seal_legacy_secrets(conn: &Connection) {
    for key in SECRET_SETTINGS {
        let Ok(stored) = conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get::<_, String>(0)
        }) else {
            continue;
        };
        if stored.is_empty() || crate::secrets::is_sealed(&stored) {
            continue;
        }
        let sealed = seal_setting(key, &stored);
        if sealed != stored {
            let _ = conn
                .execute("UPDATE settings SET value = ?2 WHERE key = ?1", [key, sealed.as_str()]);
        }
    }
}

/// Unix seconds. Lives here because every wall-clock value in the app is a column in this file
/// (`expires_at`, `played_at`, `fetched_at`) or something stored alongside them.
pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A cached stream URL with its expiry. Never a source of truth — purely a latency cache.
pub struct CachedStream {
    pub url: String,
    pub itag: i64,
    pub expires_at: i64,
    /// Raw `loudnessDb` (main-client metadata) so a cache-hit replay still normalizes loudness.
    pub loudness_db: Option<f64>,
    /// YouTube's `musicVideoType` verdict, cached for the same reason: a hit skips `/player`, and
    /// without it a replay inside the cache window can't tell the player view whether the track
    /// has a music video. `None` on rows written before the column existed.
    pub is_video: Option<bool>,
    pub ping_url: Option<String>,
    pub ping_client: Option<String>,
}

impl Db {
    pub fn open(path: &std::path::Path) -> rusqlite::Result<Self> {
        let mut conn = Connection::open(path)?;
        let stored_schema =
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
        if stored_schema > SCHEMA_VERSION {
            return Err(rusqlite::Error::InvalidQuery);
        }
        // This file is a cache plus a little UI state, and it is written on every volume nudge,
        // pause, track change and queue edit. WAL keeps those off a full rollback journal, and
        // `synchronous=NORMAL` drops the fsync per commit: a power cut can lose the last few
        // seconds of "what was playing", which is the correct trade for a music player, and no
        // crash of ours can corrupt the file either way. `journal_mode` answers with a row, so it
        // is a query rather than a `pragma_update`.
        let _ = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0));
        let _ = conn.pragma_update(None, "synchronous", "NORMAL");
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS stream_url_cache (
                video_id    TEXT PRIMARY KEY,
                url         TEXT NOT NULL,
                itag        INTEGER NOT NULL,
                expires_at  INTEGER NOT NULL,
                loudness_db REAL,
                is_video    INTEGER,
                ping_url    TEXT,
                ping_client TEXT
            );
            CREATE TABLE IF NOT EXISTS lyrics_cache (
                video_id   TEXT PRIMARY KEY,
                lyrics     TEXT,
                fetched_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS lyrics_cache_fetched_at ON lyrics_cache(fetched_at);
            CREATE TABLE IF NOT EXISTS plays (
                id        INTEGER PRIMARY KEY,
                video_id  TEXT NOT NULL,
                played_at INTEGER NOT NULL,
                song_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS plays_played_at ON plays(played_at);
            CREATE TABLE IF NOT EXISTS local_tracks (
                path          TEXT PRIMARY KEY,
                title         TEXT NOT NULL,
                artist        TEXT NOT NULL,
                album         TEXT NOT NULL,
                album_key     TEXT NOT NULL,
                track_no      INTEGER NOT NULL,
                duration_secs INTEGER NOT NULL,
                cover         TEXT,
                mtime         INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS local_tracks_album ON local_tracks(album_key);
            CREATE TABLE IF NOT EXISTS playlist_track (
                playlist_id TEXT NOT NULL,
                video_id    TEXT NOT NULL,
                PRIMARY KEY (playlist_id, video_id)
            ) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS playlist_track_video ON playlist_track(video_id);

            -- Signed-out/persistent device playlists. These are deliberately separate from the
            -- YouTube membership index above: signing out or switching accounts must never erase
            -- a playlist the user created on this machine.
            CREATE TABLE IF NOT EXISTS local_playlists (
                id         TEXT PRIMARY KEY,
                title      TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS local_playlist_tracks (
                playlist_id TEXT NOT NULL,
                video_id    TEXT NOT NULL,
                position    INTEGER NOT NULL,
                song_json   TEXT NOT NULL,
                PRIMARY KEY (playlist_id, video_id)
            ) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS local_playlist_tracks_order
                ON local_playlist_tracks(playlist_id, position);
            CREATE TABLE IF NOT EXISTS radio_station_cache (
                station_id   TEXT PRIMARY KEY,
                station_json TEXT NOT NULL,
                updated_at   INTEGER NOT NULL
            );
            "#,
        )?;
        spotify_import::initialize(&mut conn)?;
        migrate_schema(&mut conn)?;
        // Local files are no longer recorded as plays (see `AppState::on_position`), but 0.3.1
        // recorded them for a while, so clear out anything already sitting in On Repeat's table.
        let _ = conn.execute("DELETE FROM plays WHERE video_id LIKE 'LOCAL:%'", []);
        // Sweep dead stream URLs here as well as on write. `put_stream` only runs on a cache miss,
        // so a session spent replaying cached tracks never triggers one, and the backlog that
        // built up before anything pruned at all (1803 rows, 1772 of them expired, on a real
        // install) would sit there until it happened to.
        let _ = conn.execute("DELETE FROM stream_url_cache WHERE expires_at <= ?1", [now_secs()]);
        seal_legacy_secrets(&conn);
        Ok(Db(Mutex::new(conn)))
    }

    // --- settings ---------------------------------------------------------------------------

    pub fn get_setting(&self, key: &str) -> Option<String> {
        let conn = self.0.lock().unwrap();
        let stored: String = conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .ok()?;
        if !SECRET_SETTINGS.contains(&key) {
            return Some(stored);
        }
        match crate::secrets::open(&stored) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(setting_key = key, %error, "stored credential cannot be opened; treating it as signed out");
                None
            }
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        if let Err(error) = self.try_set_setting(key, value) {
            tracing::warn!(setting_key = key, %error, "settings write failed");
        }
    }

    pub fn try_set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        let conn = self.0.lock().unwrap();
        conn.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, seal_setting(key, value).as_str()],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn fail_queue_json_writes_for_test(&self, fail: bool) -> rusqlite::Result<()> {
        let conn = self.0.lock().unwrap();
        if fail {
            conn.execute_batch(
                "CREATE TRIGGER reject_queue_json_write
                 BEFORE INSERT ON settings
                 WHEN NEW.key = 'queue_json'
                 BEGIN
                     SELECT RAISE(ABORT, 'injected queue_json write failure');
                 END;",
            )
        } else {
            conn.execute_batch("DROP TRIGGER IF EXISTS reject_queue_json_write;")
        }
    }

    pub fn delete_setting(&self, key: &str) {
        if let Err(error) = self.try_delete_setting(key) {
            tracing::warn!(setting_key = key, %error, "settings delete failed");
        }
    }

    pub fn try_delete_setting(&self, key: &str) -> rusqlite::Result<()> {
        let conn = self.0.lock().unwrap();
        conn.execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Persist the canonical selected identity and its two legacy projections atomically. Older
    /// releases still read `data_sync_id` / `account_json`; keeping all three in one transaction
    /// prevents a restart from pairing one channel's request delegation with another's display.
    pub fn set_auth_identity(
        &self,
        session_cookie: &str,
        selected_json: &str,
        data_sync_id: Option<&str>,
        account_json: &str,
    ) -> rusqlite::Result<()> {
        let session_cookie = seal_setting("session_cookie", session_cookie);
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO settings(key, value) VALUES('session_cookie', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [session_cookie.as_str()],
        )?;
        tx.execute(
            "INSERT INTO settings(key, value) VALUES('selected_identity_json', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [selected_json],
        )?;
        if let Some(id) = data_sync_id {
            tx.execute(
                "INSERT INTO settings(key, value) VALUES('data_sync_id', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [id],
            )?;
        } else {
            tx.execute("DELETE FROM settings WHERE key = 'data_sync_id'", [])?;
        }
        tx.execute(
            "INSERT INTO settings(key, value) VALUES('account_json', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [account_json],
        )?;
        tx.execute("DELETE FROM settings WHERE key = 'account_selection_pending'", [])?;
        tx.commit()
    }

    /// Persist an authenticated cookie while deliberately leaving the account unfinished. Keeping
    /// the marker and removal of stale identity projections in the same transaction means a crash
    /// during the required picker cannot restart into YouTube's default channel silently.
    pub fn set_pending_auth_selection(&self, session_cookie: &str) -> rusqlite::Result<()> {
        let session_cookie = seal_setting("session_cookie", session_cookie);
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO settings(key, value) VALUES('session_cookie', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [session_cookie.as_str()],
        )?;
        for key in ["selected_identity_json", "data_sync_id", "account_json"] {
            tx.execute("DELETE FROM settings WHERE key = ?1", [key])?;
        }
        tx.execute(
            "INSERT INTO settings(key, value) VALUES('account_selection_pending', 'true')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        )?;
        tx.commit()
    }

    pub fn clear_auth_identity(&self) -> rusqlite::Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        for key in [
            "session_cookie",
            "selected_identity_json",
            "data_sync_id",
            "account_json",
            "account_selection_pending",
        ] {
            tx.execute("DELETE FROM settings WHERE key = ?1", [key])?;
        }
        tx.commit()
    }

    pub fn settings_for_keys(&self, keys: &[&str]) -> Vec<(String, String)> {
        let keys: Vec<&str> =
            keys.iter().copied().filter(|key| !SECRET_SETTINGS.contains(key)).collect();
        if keys.is_empty() {
            return Vec::new();
        }
        let conn = self.0.lock().unwrap();
        let placeholders = std::iter::repeat_n("?", keys.len()).collect::<Vec<_>>().join(", ");
        let sql = format!("SELECT key, value FROM settings WHERE key IN ({placeholders})");
        let Ok(mut stmt) = conn.prepare(&sql) else { return Vec::new() };
        let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(keys.iter().copied()), |r| {
            Ok((r.get(0)?, r.get(1)?))
        }) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }

    // --- radio station cache -----------------------------------------------------------------

    /// Keep enough station metadata to resume a persisted live-radio queue after a restart.
    /// This is metadata only, not audio, and is bounded so browsing radio cannot grow the DB.
    pub fn put_radio_station(&self, station_id: &str, station_json: &str) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO radio_station_cache(station_id, station_json, updated_at)
             VALUES(?1, ?2, ?3)
             ON CONFLICT(station_id) DO UPDATE SET
                station_json = excluded.station_json,
                updated_at = excluded.updated_at",
            rusqlite::params![station_id, station_json, now_secs()],
        );
        let _ = conn.execute(
            "DELETE FROM radio_station_cache
             WHERE station_id NOT IN (
                SELECT station_id FROM radio_station_cache ORDER BY updated_at DESC LIMIT 64
             )",
            [],
        );
    }

    pub fn get_radio_station(&self, station_id: &str) -> Option<String> {
        let conn = self.0.lock().unwrap();
        conn.query_row(
            "SELECT station_json FROM radio_station_cache WHERE station_id = ?1",
            [station_id],
            |r| r.get(0),
        )
        .ok()
    }

    // --- stream url cache -------------------------------------------------------------------

    /// Return the cached URL only if still valid (`expires_at` in the future). UI state.
    pub fn get_stream(&self, video_id: &str, now: i64) -> Option<CachedStream> {
        let conn = self.0.lock().unwrap();
        conn.query_row(
            "SELECT url, itag, expires_at, loudness_db, is_video, ping_url, ping_client FROM stream_url_cache WHERE video_id = ?1 AND expires_at > ?2",
            rusqlite::params![video_id, now],
            |r| {
                Ok(CachedStream {
                    url: r.get(0)?,
                    itag: r.get(1)?,
                    expires_at: r.get(2)?,
                    loudness_db: r.get(3)?,
                    is_video: r.get(4)?,
                    ping_url: r.get(5)?,
                    ping_client: r.get(6)?,
                })
            },
        )
        .ok()
    }

    /// Drop a cached URL (e.g. it 403'd on the real GET). stream selection §2.
    pub fn evict_stream(&self, video_id: &str) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute("DELETE FROM stream_url_cache WHERE video_id = ?1", [video_id]);
    }

    /// Cache one resolved URL, and drop every entry that has already expired.
    ///
    /// The prune rides along with the insert (same shape as [`Db::record_play`]) because nothing
    /// else ever deleted a dead row: `get_stream` filters them out but leaves them, so the table
    /// only ever grew. Measured on a real install before this: 1803 rows / 2.5 MB, nearly all of
    /// them URLs that expired hours or weeks ago.
    pub fn put_stream(&self, video_id: &str, row: &CachedStream, now: i64) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO stream_url_cache(video_id, url, itag, expires_at, loudness_db, is_video, ping_url, ping_client) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(video_id) DO UPDATE SET url = excluded.url, itag = excluded.itag, expires_at = excluded.expires_at, loudness_db = excluded.loudness_db, is_video = excluded.is_video, ping_url = excluded.ping_url, ping_client = excluded.ping_client",
            rusqlite::params![video_id, row.url, row.itag, row.expires_at, row.loudness_db, row.is_video, row.ping_url, row.ping_client],
        );
        let _ = conn.execute("DELETE FROM stream_url_cache WHERE expires_at <= ?1", [now]);
    }

    /// Wipe the whole URL cache (settings "Clear caches"). UI state.
    pub fn clear_stream_cache(&self) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute("DELETE FROM stream_url_cache", []);
        let _ = conn.execute("DELETE FROM lyrics_cache", []);
    }

    /// Drop cached lyrics only, leaving stream URLs alone. Changing which providers are allowed
    /// has to invalidate what earlier ones already answered, or the setting appears to do nothing
    /// on every track whose lyrics were already fetched (cache hits never expire).
    pub fn clear_lyrics_cache(&self) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute("DELETE FROM lyrics_cache", []);
    }

    // --- lyrics cache -----------------------------------------------------------------------

    /// Cached lyrics JSON for a track. `Some(None)` = a cached "no lyrics" verdict (NULL row),
    /// still valid; misses expire after `miss_ttl` secs while hits live forever.
    pub fn get_lyrics(&self, video_id: &str, now: i64, miss_ttl: i64) -> Option<Option<String>> {
        let conn = self.0.lock().unwrap();
        let (lyrics, fetched_at): (Option<String>, i64) = conn
            .query_row(
                "SELECT lyrics, fetched_at FROM lyrics_cache WHERE video_id = ?1",
                [video_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        if lyrics.is_none() && now - fetched_at > miss_ttl {
            return None; // stale negative result → refetch
        }
        Some(lyrics)
    }

    /// `lyrics = None` records a "no lyrics found" verdict.
    pub fn put_lyrics(&self, video_id: &str, lyrics: Option<&str>, now: i64) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO lyrics_cache(video_id, lyrics, fetched_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(video_id) DO UPDATE SET lyrics = excluded.lyrics, fetched_at = excluded.fetched_at",
            rusqlite::params![video_id, lyrics, now],
        );
        let _ = conn.execute(
            "DELETE FROM lyrics_cache WHERE video_id IN (
                SELECT video_id FROM lyrics_cache
                ORDER BY fetched_at DESC, video_id DESC
                LIMIT -1 OFFSET ?1
            )",
            [LYRICS_CACHE_MAX_ROWS],
        );
    }

    // --- play history (the On Repeat playlist) ------------------------------------------------

    /// Record one completed play and drop everything that has fallen out of the window, so the
    /// table stays bounded at roughly a month of listening whether or not anyone opens the
    /// playlist. `song_json` is the serialized `SongItem`, kept per row so the playlist can be
    /// rebuilt without asking YouTube for metadata it already gave us.
    pub fn record_play(&self, video_id: &str, song_json: &str, now: i64, window: i64) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO plays(video_id, played_at, song_json) VALUES(?1, ?2, ?3)",
            rusqlite::params![video_id, now, song_json],
        );
        let _ = conn.execute("DELETE FROM plays WHERE played_at < ?1", [now - window]);
    }

    /// The most-played songs since `since`, as `(song_json, play_count)` ranked by plays and then
    /// by recency. Each row's JSON comes from that song's latest play: SQLite resolves a bare
    /// column against the row matching the single `max()` in the query.
    pub fn top_plays(&self, since: i64, limit: usize) -> Vec<(String, i64)> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT song_json, COUNT(*) AS plays, MAX(played_at) AS last FROM plays
             WHERE played_at >= ?1
             GROUP BY video_id
             ORDER BY plays DESC, last DESC
             LIMIT ?2",
        ) {
            if let Ok(rows) = stmt
                .query_map(rusqlite::params![since, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))
            {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Latest metadata row for each distinct song played since `since`, newest first. Used by the
    /// local Recently Played smart playlist without a YouTube round-trip.
    pub fn recent_unique_plays(&self, since: i64, limit: usize) -> Vec<String> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT p.song_json FROM plays p
             JOIN (SELECT video_id, MAX(played_at) AS last FROM plays WHERE played_at >= ?1 GROUP BY video_id) x
               ON x.video_id = p.video_id AND x.last = p.played_at
             GROUP BY p.video_id
             ORDER BY x.last DESC
             LIMIT ?2",
        ) {
            if let Ok(rows) = stmt.query_map(rusqlite::params![since, limit as i64], |r| r.get(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Songs whose most recent play falls between `newer_than` and `older_than`, oldest first.
    /// The plays table itself is month-bounded, which makes this a cheap "Rediscover" view.
    pub fn rediscover_plays(&self, newer_than: i64, older_than: i64, limit: usize) -> Vec<String> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT p.song_json FROM plays p
             JOIN (SELECT video_id, MAX(played_at) AS last FROM plays GROUP BY video_id) x
               ON x.video_id = p.video_id AND x.last = p.played_at
             WHERE x.last >= ?1 AND x.last <= ?2
             GROUP BY p.video_id
             ORDER BY x.last ASC
             LIMIT ?3",
        ) {
            if let Ok(rows) = stmt
                .query_map(rusqlite::params![newer_than, older_than, limit as i64], |r| r.get(0))
            {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Raw play metadata rows since `since`, newest first. Listening Insights aggregates this in
    /// Rust so the webview receives a tiny summary instead of an unbounded history list.
    pub fn play_rows(&self, since: i64) -> Vec<String> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn
            .prepare("SELECT song_json FROM plays WHERE played_at >= ?1 ORDER BY played_at DESC")
        {
            if let Ok(rows) = stmt.query_map([since], |r| r.get(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Play count per videoId since `since`. [`Db::top_plays`] answers "what are my 20 most played
    /// songs"; this answers "how many times have I played each of these", which is what sorting an
    /// arbitrary playlist by plays needs. Same table, so the same trailing window applies.
    pub fn play_counts(&self, since: i64) -> Vec<(String, i64)> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn
            .prepare("SELECT video_id, COUNT(*) FROM plays WHERE played_at >= ?1 GROUP BY video_id")
        {
            if let Ok(rows) = stmt.query_map([since], |r| Ok((r.get(0)?, r.get(1)?))) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    // --- playlist membership index (which of your playlists hold a track) ----------------------
    // Populated by `commands::sync_playlist_index`, which walks the library's owned playlists.
    // Nothing here talks to YouTube; it is the answer, cached, so a track list can draw the
    // "saved" mark on its first row instead of after a round-trip per song.

    /// Replace one playlist's tracks. Delete-then-insert, not an upsert: a removal made on another
    /// device only disappears if the rows the crawl no longer saw go away with it.
    pub fn set_playlist_tracks(&self, playlist_id: &str, video_ids: &[String]) {
        let mut conn = self.0.lock().unwrap();
        let Ok(tx) = conn.transaction() else { return };
        let _ = tx.execute("DELETE FROM playlist_track WHERE playlist_id = ?1", [playlist_id]);
        for video_id in video_ids {
            let _ = tx.execute(
                "INSERT OR IGNORE INTO playlist_track(playlist_id, video_id) VALUES(?1, ?2)",
                [playlist_id, video_id.as_str()],
            );
        }
        let _ = tx.commit();
    }

    /// One track added to one playlist, so an add made here shows its mark without a re-crawl.
    pub fn add_playlist_track(&self, playlist_id: &str, video_id: &str) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "INSERT OR IGNORE INTO playlist_track(playlist_id, video_id) VALUES(?1, ?2)",
            [playlist_id, video_id],
        );
    }

    pub fn remove_playlist_track(&self, playlist_id: &str, video_id: &str) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute(
            "DELETE FROM playlist_track WHERE playlist_id = ?1 AND video_id = ?2",
            [playlist_id, video_id],
        );
    }

    pub fn forget_playlist(&self, playlist_id: &str) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute("DELETE FROM playlist_track WHERE playlist_id = ?1", [playlist_id]);
    }

    /// Drop every playlist the crawl no longer saw: deleted, unsaved, or no longer owned. An
    /// empty list means nothing was indexed, which is the same thing as an empty index.
    pub fn retain_playlists(&self, keep: &[String]) {
        let conn = self.0.lock().unwrap();
        if keep.is_empty() {
            let _ = conn.execute("DELETE FROM playlist_track", []);
            return;
        }
        let holes = vec!["?"; keep.len()].join(",");
        let params = rusqlite::params_from_iter(keep.iter());
        let _ = conn.execute(
            &format!("DELETE FROM playlist_track WHERE playlist_id NOT IN ({holes})"),
            params,
        );
    }

    /// videoId → the playlists holding it. Note: the whole table in one go, like
    /// `local_tracks`, since an owned-playlist library is thousands of rows and the UI needs random
    /// access to it on every row it draws.
    pub fn playlist_memberships(&self) -> std::collections::HashMap<String, Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut out: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT video_id, playlist_id FROM playlist_track") {
            if let Ok(rows) =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            {
                for (video_id, playlist_id) in rows.flatten() {
                    out.entry(video_id).or_default().push(playlist_id);
                }
            }
        }
        drop(conn);
        for (video_id, playlist_ids) in self.local_playlist_memberships() {
            out.entry(video_id).or_default().extend(playlist_ids);
        }
        out
    }

    /// Only the YouTube-derived portion is per-account. Device playlists survive sign-out and
    /// account changes and are merged back by playlist_memberships.
    pub fn clear_playlist_index(&self) {
        let conn = self.0.lock().unwrap();
        let _ = conn.execute("DELETE FROM playlist_track", []);
    }

    // --- local/device playlists ---------------------------------------------------------------

    /// Playlists created without a YouTube Music account. They live in this database and remain
    /// visible across sign-out/account changes. Track metadata is stored as the same serialized
    /// SongItem the queue already understands, so opening one never needs a network round trip.
    pub fn local_playlists(&self) -> Vec<LocalPlaylist> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT p.id, p.title, p.created_at, p.updated_at,
                    CASE WHEN EXISTS(SELECT 1 FROM local_playlist_imports i WHERE i.playlist_id = p.id)
                    THEN (SELECT COUNT(*) FROM local_playlist_import_entries t WHERE t.playlist_id = p.id)
                    ELSE (SELECT COUNT(*) FROM local_playlist_tracks t WHERE t.playlist_id = p.id) END
             FROM local_playlists p
             ORDER BY p.updated_at DESC, p.created_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(LocalPlaylist {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created_at: r.get(2)?,
                    updated_at: r.get(3)?,
                    track_count: r.get(4)?,
                })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn local_playlist(&self, id: &str) -> Option<LocalPlaylist> {
        let conn = self.0.lock().unwrap();
        conn.query_row(
            "SELECT p.id, p.title, p.created_at, p.updated_at,
                    CASE WHEN EXISTS(SELECT 1 FROM local_playlist_imports i WHERE i.playlist_id = p.id)
                    THEN (SELECT COUNT(*) FROM local_playlist_import_entries t WHERE t.playlist_id = p.id)
                    ELSE (SELECT COUNT(*) FROM local_playlist_tracks t WHERE t.playlist_id = p.id) END
             FROM local_playlists p WHERE p.id = ?1",
            [id],
            |r| {
                Ok(LocalPlaylist {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    created_at: r.get(2)?,
                    updated_at: r.get(3)?,
                    track_count: r.get(4)?,
                })
            },
        )
        .ok()
    }

    pub fn create_local_playlist(&self, id: &str, title: &str) -> rusqlite::Result<()> {
        let conn = self.0.lock().unwrap();
        let now = now_secs();
        conn.execute(
            "INSERT INTO local_playlists(id, title, created_at, updated_at) VALUES(?1, ?2, ?3, ?3)",
            rusqlite::params![id, title, now],
        )?;
        Ok(())
    }

    pub fn rename_local_playlist(&self, id: &str, title: &str) -> rusqlite::Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE local_playlists SET title = ?2, updated_at = ?3 WHERE id = ?1",
            rusqlite::params![id, title, now_secs()],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute(
            "UPDATE local_playlist_imports SET revision = revision + 1 WHERE playlist_id = ?1",
            [id],
        )?;
        tx.commit()
    }

    pub fn delete_local_playlist(&self, id: &str) -> rusqlite::Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM local_playlist_tracks WHERE playlist_id = ?1", [id])?;
        tx.execute("DELETE FROM local_playlist_import_entries WHERE playlist_id = ?1", [id])?;
        tx.execute("DELETE FROM local_playlist_imports WHERE playlist_id = ?1", [id])?;
        let changed = tx.execute("DELETE FROM local_playlists WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.commit()
    }

    /// Add one track at the tail. False means this playlist already contains that video/file id.
    pub fn add_local_playlist_track(
        &self,
        playlist_id: &str,
        video_id: &str,
        song_json: &str,
    ) -> rusqlite::Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let imported: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_playlist_imports WHERE playlist_id = ?1)",
            [playlist_id],
            |row| row.get(0),
        )?;
        if imported {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_playlists WHERE id = ?1)",
            [playlist_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let position: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM local_playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |r| r.get(0),
        )?;
        let changed = tx.execute(
            "INSERT OR IGNORE INTO local_playlist_tracks(playlist_id, video_id, position, song_json)
             VALUES(?1, ?2, ?3, ?4)",
            rusqlite::params![playlist_id, video_id, position, song_json],
        )?;
        if changed > 0 {
            tx.execute(
                "UPDATE local_playlists SET updated_at = ?2 WHERE id = ?1",
                rusqlite::params![playlist_id, now_secs()],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    pub fn remove_local_playlist_track(
        &self,
        playlist_id: &str,
        video_id: &str,
    ) -> rusqlite::Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let imported: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_playlist_imports WHERE playlist_id = ?1)",
            [playlist_id],
            |row| row.get(0),
        )?;
        if imported {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let changed = tx.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1 AND video_id = ?2",
            [playlist_id, video_id],
        )?;
        if changed > 0 {
            tx.execute(
                "UPDATE local_playlists SET updated_at = ?2 WHERE id = ?1",
                rusqlite::params![playlist_id, now_secs()],
            )?;
        }
        tx.commit()
    }

    pub fn local_playlist_track_json(&self, playlist_id: &str) -> Vec<String> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT song_json, position FROM local_playlist_tracks
             WHERE playlist_id = ?1 AND NOT EXISTS(
                 SELECT 1 FROM local_playlist_imports WHERE playlist_id = ?1)
             UNION ALL
             SELECT song_json, position FROM local_playlist_import_entries
             WHERE playlist_id = ?1 ORDER BY position ASC",
        ) {
            if let Ok(rows) = stmt.query_map([playlist_id], |r| r.get(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// The first four distinct, nonempty artwork URLs in playlist order. Extract only the
    /// thumbnail field and bound the result in SQL so library cards never allocate every
    /// song's artwork just to draw one cover.
    pub fn local_playlist_track_thumbnails(&self, playlist_id: &str) -> Vec<String> {
        let conn = self.0.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT trim(json_extract(song_json, '$.thumbnail')) AS thumbnail
              FROM (
                SELECT song_json, position FROM local_playlist_tracks
                WHERE playlist_id = ?1 AND NOT EXISTS(
                    SELECT 1 FROM local_playlist_imports WHERE playlist_id = ?1)
                UNION ALL SELECT song_json, position FROM local_playlist_import_entries WHERE playlist_id = ?1
              )
             WHERE json_type(song_json, '$.thumbnail') = 'text'
               AND length(trim(json_extract(song_json, '$.thumbnail'))) > 0
             GROUP BY thumbnail ORDER BY MIN(position) ASC LIMIT 4",
        ) {
            if let Ok(rows) = stmt.query_map([playlist_id], |r| r.get::<_, Option<String>>(0)) {
                out.extend(rows.flatten().flatten());
            }
        }
        out
    }

    fn local_playlist_memberships(&self) -> std::collections::HashMap<String, Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut out: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        if let Ok(mut stmt) =
            conn.prepare(
                "SELECT video_id, playlist_id FROM local_playlist_tracks t
                 WHERE NOT EXISTS(SELECT 1 FROM local_playlist_imports i WHERE i.playlist_id = t.playlist_id)
                 UNION SELECT video_id, playlist_id FROM local_playlist_import_entries"
            )
        {
            if let Ok(rows) =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            {
                for (video_id, playlist_id) in rows.flatten() {
                    out.entry(video_id).or_default().push(playlist_id);
                }
            }
        }
        out
    }

    // --- local music library (local.rs) -------------------------------------------------------

    /// Every known file with its recorded mtime — the scanner re-reads tags only where it differs.
    pub fn local_mtimes(&self) -> std::collections::HashMap<String, i64> {
        let conn = self.0.lock().unwrap();
        let mut out = std::collections::HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT path, mtime FROM local_tracks") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Upsert a batch in one transaction. SQLite fsyncs per statement otherwise, which is the
    /// difference between a first scan taking a second and taking minutes.
    pub fn put_local_tracks(&self, tracks: &[LocalTrack]) {
        if tracks.is_empty() {
            return;
        }
        let mut conn = self.0.lock().unwrap();
        let Ok(tx) = conn.transaction() else { return };
        for t in tracks {
            let _ = tx.execute(
                LOCAL_TRACK_UPSERT,
                rusqlite::params![
                    t.path,
                    t.title,
                    t.artist,
                    t.album,
                    t.album_key,
                    t.track_no,
                    t.duration_secs,
                    t.cover,
                    t.mtime
                ],
            );
        }
        let _ = tx.commit();
    }

    /// Forget files that are no longer on disk (the user deleted or moved them).
    pub fn delete_local_tracks(&self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        let mut conn = self.0.lock().unwrap();
        let Ok(tx) = conn.transaction() else { return };
        for p in paths {
            let _ = tx.execute("DELETE FROM local_tracks WHERE path = ?1", [p]);
        }
        let _ = tx.commit();
    }

    /// A local-media id is allowed to become a native file path only when that exact path was
    /// discovered by the user's library scan and still exists in the local_tracks table.
    pub fn has_local_track(&self, path: &str) -> bool {
        let conn = self.0.lock().unwrap();
        conn.query_row("SELECT EXISTS(SELECT 1 FROM local_tracks WHERE path = ?1)", [path], |row| {
            row.get::<_, bool>(0)
        })
        .unwrap_or(false)
    }

    /// All tracks, or one album's, in album order. Note: loads the whole table — a personal
    /// collection is thousands of rows, so paging it would buy nothing.
    pub fn local_tracks(&self, album_key: Option<&str>) -> Vec<LocalTrack> {
        let conn = self.0.lock().unwrap();
        let sql =
            "SELECT path, title, artist, album, album_key, track_no, duration_secs, cover, mtime
                   FROM local_tracks {WHERE} ORDER BY album, track_no, title";
        let sql =
            sql.replace("{WHERE}", if album_key.is_some() { "WHERE album_key = ?1" } else { "" });
        let mut out = Vec::new();
        let row = |r: &rusqlite::Row| {
            Ok(LocalTrack {
                path: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                album: r.get(3)?,
                album_key: r.get(4)?,
                track_no: r.get(5)?,
                duration_secs: r.get(6)?,
                cover: r.get(7)?,
                mtime: r.get(8)?,
            })
        };
        if let Ok(mut stmt) = conn.prepare(&sql) {
            let rows = match album_key {
                Some(k) => stmt.query_map([k], row),
                None => stmt.query_map([], row),
            };
            if let Ok(rows) = rows {
                out.extend(rows.flatten());
            }
        }
        out
    }
}

fn migrate_schema(conn: &mut Connection) -> rusqlite::Result<()> {
    let current = conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
    if current > SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let tx = conn.transaction()?;
    let mut version = current;
    if version < 1 {
        if !has_column(&tx, "loudness_db")? {
            tx.execute("ALTER TABLE stream_url_cache ADD COLUMN loudness_db REAL", [])?;
        }
        version = 1;
        tx.pragma_update(None, "user_version", version)?;
    }
    if version < 2 {
        if !has_column(&tx, "is_video")? {
            tx.execute("ALTER TABLE stream_url_cache ADD COLUMN is_video INTEGER", [])?;
            tx.execute("DELETE FROM stream_url_cache", [])?;
        }
        version = 2;
        tx.pragma_update(None, "user_version", version)?;
    }
    if version < 3 {
        if !has_column(&tx, "ping_url")? {
            tx.execute("ALTER TABLE stream_url_cache ADD COLUMN ping_url TEXT", [])?;
        }
        if !has_column(&tx, "ping_client")? {
            tx.execute("ALTER TABLE stream_url_cache ADD COLUMN ping_client TEXT", [])?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    tx.commit()
}

fn has_column(conn: &Connection, column: &str) -> rusqlite::Result<bool> {
    let mut statement = conn.prepare("PRAGMA table_info(stream_url_cache)")?;
    let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
    for name in columns {
        if name? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

const LOCAL_TRACK_UPSERT: &str =
    "INSERT INTO local_tracks(path, title, artist, album, album_key, track_no, duration_secs, cover, mtime)
     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
     ON CONFLICT(path) DO UPDATE SET title = excluded.title, artist = excluded.artist,
        album = excluded.album, album_key = excluded.album_key, track_no = excluded.track_no,
        duration_secs = excluded.duration_secs, cover = excluded.cover, mtime = excluded.mtime";

/// One file in the local library. Tag data as read at scan time; `mtime` is the change detector.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylist {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub track_count: i64,
}

#[derive(Debug, Clone)]
pub struct LocalTrack {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Stable, human-readable album id fragment (`artist--album`, sanitized). See `local.rs`.
    pub album_key: String,
    pub track_no: i64,
    pub duration_secs: i64,
    /// Absolute path to the cover image (extracted or found next to the files).
    pub cover: Option<String>,
    pub mtime: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::open(std::path::Path::new(":memory:")).unwrap()
    }

    #[test]
    fn legacy_stream_cache_runs_ordered_schema_migrations() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("legacy.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE stream_url_cache (
                    video_id TEXT PRIMARY KEY,
                    url TEXT NOT NULL,
                    itag INTEGER NOT NULL,
                    expires_at INTEGER NOT NULL
                );
                INSERT INTO stream_url_cache(video_id, url, itag, expires_at)
                VALUES('old', 'https://example.invalid', 1, 1);",
            )
            .unwrap();
        }

        let db = Db::open(&path).unwrap();
        let conn = db.0.lock().unwrap();
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        for column in ["loudness_db", "is_video", "ping_url", "ping_client"] {
            assert!(has_column(&conn, column).unwrap(), "missing migrated column {column}");
        }
        let cached_rows: i64 =
            conn.query_row("SELECT COUNT(*) FROM stream_url_cache", [], |row| row.get(0)).unwrap();
        assert_eq!(cached_rows, 0);
    }

    #[test]
    fn newer_schema_versions_are_rejected_before_schema_changes() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("future.sqlite");
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
        drop(conn);

        assert!(Db::open(&path).is_err());

        let conn = Connection::open(&path).unwrap();
        let tables: i64 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(tables, 0);
    }

    #[test]
    fn setting_write_methods_report_read_only_database_errors() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("readonly.sqlite");
        {
            let db = Db::open(&path).unwrap();
            db.set_setting("existing", "value");
        }
        let conn =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let db = Db(Mutex::new(conn));

        assert!(db.try_set_setting("new", "value").is_err());
        assert!(db.try_delete_setting("existing").is_err());
    }

    #[test]
    fn top_plays_ranks_by_count_then_recency_and_carries_the_latest_metadata() {
        let d = db();
        // "a" twice, "b" three times, "c" once but most recently, "old" outside the window.
        for (id, json, at) in [
            ("old", "{\"old\":1}", 100),
            ("a", "{\"a\":1}", 1_000),
            ("a", "{\"a\":2}", 1_100),
            ("b", "{\"b\":1}", 1_000),
            ("b", "{\"b\":2}", 1_050),
            ("b", "{\"b\":3}", 1_060),
            ("c", "{\"c\":1}", 2_000),
        ] {
            // A window wide enough that inserting doesn't prune what the next row needs; the
            // "old" row is excluded by `since` below instead.
            d.record_play(id, json, at, 10_000);
        }

        let top = d.top_plays(900, 20);
        assert_eq!(
            top,
            vec![
                ("{\"b\":3}".into(), 3), // most plays
                ("{\"a\":2}".into(), 2), // latest json wins for a song, not the first
                ("{\"c\":1}".into(), 1), // ties on count break toward the recent play
            ],
            "'old' is outside the window and must not appear"
        );
        assert_eq!(d.top_plays(900, 2).len(), 2, "limit applies");

        // Same rows through `play_counts`: every song, not a top N, and no metadata.
        let mut counts = d.play_counts(900);
        counts.sort();
        assert_eq!(counts, vec![("a".into(), 2), ("b".into(), 3), ("c".into(), 1)]);
        assert!(
            d.play_counts(1_500) == vec![("c".into(), 1)],
            "`since` cuts the same way it does for top_plays"
        );
    }

    #[test]
    fn lyrics_cache_keeps_only_the_most_recent_rows() {
        let d = db();
        {
            let conn = d.0.lock().unwrap();
            conn.execute(
                "WITH RECURSIVE rows(n) AS (
                    VALUES(1)
                    UNION ALL
                    SELECT n + 1 FROM rows WHERE n < ?1
                )
                INSERT INTO lyrics_cache(video_id, lyrics, fetched_at)
                SELECT printf('track-%05d', n), 'lyrics', n FROM rows",
                [LYRICS_CACHE_MAX_ROWS + 2],
            )
            .unwrap();
        }

        d.put_lyrics("newest", Some("lyrics"), LYRICS_CACHE_MAX_ROWS + 3);

        let conn = d.0.lock().unwrap();
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM lyrics_cache", [], |row| row.get(0)).unwrap();
        assert_eq!(count, LYRICS_CACHE_MAX_ROWS);
        let oldest: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM lyrics_cache WHERE video_id = 'track-00001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(oldest, 0);
        let newest: i64 = conn
            .query_row("SELECT COUNT(*) FROM lyrics_cache WHERE video_id = 'newest'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(newest, 1);
    }

    #[test]
    fn playlist_index_replaces_patches_and_prunes() {
        let d = db();
        d.set_playlist_tracks("VL1", &["a".into(), "b".into()]);
        d.set_playlist_tracks("VL2", &["b".into()]);

        let m = d.playlist_memberships();
        assert_eq!(m["a"], vec!["VL1"]);
        let mut b = m["b"].clone();
        b.sort();
        assert_eq!(b, vec!["VL1", "VL2"], "one track can sit in several playlists");

        // A re-crawl is the whole list, so a track it no longer saw has to disappear with it.
        d.set_playlist_tracks("VL1", &["a".into()]);
        assert_eq!(d.playlist_memberships()["b"], vec!["VL2"]);

        // Single-track patches, the path an add or a remove made inside the app takes.
        d.add_playlist_track("VL2", "a");
        d.add_playlist_track("VL2", "a"); // idempotent: the index may already know
        let mut a = d.playlist_memberships()["a"].clone();
        a.sort();
        assert_eq!(a, vec!["VL1", "VL2"]);
        d.remove_playlist_track("VL2", "a");
        assert_eq!(d.playlist_memberships()["a"], vec!["VL1"]);

        d.forget_playlist("VL2");
        assert!(!d.playlist_memberships().contains_key("b"), "VL2 held b alone");

        // Retain keeps the named playlists and drops everything else, including on an empty list.
        d.set_playlist_tracks("VL3", &["c".into()]);
        d.retain_playlists(&["VL3".into()]);
        assert_eq!(d.playlist_memberships().keys().collect::<Vec<_>>(), vec!["c"]);
        d.retain_playlists(&[]);
        assert!(d.playlist_memberships().is_empty());
    }

    #[test]
    fn device_playlists_survive_account_index_clears_and_keep_order() {
        let d = db();
        let id = "RYOTUNES_LOCAL_PLAYLIST:test";
        d.create_local_playlist(id, "Offline mix").unwrap();

        assert!(d.add_local_playlist_track(id, "a", r#"{"video_id":"a"}"#).unwrap());
        assert!(d.add_local_playlist_track(id, "b", r#"{"video_id":"b"}"#).unwrap());
        assert!(
            !d.add_local_playlist_track(id, "a", r#"{"video_id":"a"}"#).unwrap(),
            "device playlists refuse duplicate track ids"
        );
        assert_eq!(
            d.local_playlist_track_json(id),
            vec![r#"{"video_id":"a"}"#.to_string(), r#"{"video_id":"b"}"#.to_string()],
            "insertion order is stable"
        );

        d.set_playlist_tracks("VLACCOUNT", &["a".into()]);
        let before = d.playlist_memberships();
        assert!(before["a"].contains(&id.to_string()));
        assert!(before["a"].contains(&"VLACCOUNT".to_string()));

        d.clear_playlist_index();
        let after = d.playlist_memberships();
        assert_eq!(
            after["a"],
            vec![id.to_string()],
            "sign-out/account reset clears only the YouTube-derived index"
        );

        d.rename_local_playlist(id, "Renamed").unwrap();
        assert_eq!(d.local_playlist(id).unwrap().title, "Renamed");
        d.remove_local_playlist_track(id, "a").unwrap();
        assert_eq!(d.local_playlist_track_json(id), vec![r#"{"video_id":"b"}"#.to_string()]);
        d.delete_local_playlist(id).unwrap();
        assert!(d.local_playlist(id).is_none());
        assert!(!d.playlist_memberships().contains_key("b"));
    }

    #[test]
    fn device_playlist_thumbnails_extract_in_order_and_skip_missing() {
        let d = db();
        let id = "RYOTUNES_LOCAL_PLAYLIST:art";
        d.create_local_playlist(id, "Art mix").unwrap();
        d.add_local_playlist_track(id, "a", r#"{"video_id":"a","thumbnail":"https://img/a"}"#)
            .unwrap();
        // A track whose SongItem carried no thumbnail is skipped, never surfaced as an empty slot.
        d.add_local_playlist_track(id, "b", r#"{"video_id":"b"}"#).unwrap();
        d.add_local_playlist_track(id, "c", r#"{"video_id":"c","thumbnail":"https://img/c"}"#)
            .unwrap();
        assert_eq!(
            d.local_playlist_track_thumbnails(id),
            vec!["https://img/a".to_string(), "https://img/c".to_string()],
            "json_extract pulls thumbnails in playlist order and drops tracks without one"
        );
    }

    #[test]
    fn settings_for_keys_does_not_return_large_internal_queue_blobs() {
        let d = db();
        d.set_setting("volume", "0.75");
        d.set_setting("queue_json", &"x".repeat(5_000_000));

        assert_eq!(
            d.settings_for_keys(&["volume"]),
            vec![("volume".to_string(), "0.75".to_string())]
        );
        assert!(d.settings_for_keys(&[]).is_empty());
    }

    #[test]
    fn opening_the_db_clears_local_files_out_of_on_repeat() {
        // 0.3.1 counted local plays before On Repeat excluded them; opening the db drops the rows.
        let path = std::env::temp_dir().join("ryotunes-plays-purge-test.sqlite");
        std::fs::remove_file(&path).ok();
        {
            let d = Db::open(&path).unwrap();
            // Piggybacking on the one file-backed test: `journal_mode` answers with a row, so
            // setting it via `pragma_update` would silently do nothing (and `:memory:` cannot be
            // WAL at all, which is why this can't live in its own in-memory test).
            let mode: String =
                d.0.lock().unwrap().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
            assert_eq!(mode, "wal");
            d.record_play("LOCAL:/music/a.mp3", "{\"local\":1}", 1_000, 10_000);
            d.record_play("dQw4w9WgXcQ", "{\"yt\":1}", 1_000, 10_000);
            assert_eq!(d.top_plays(0, 20).len(), 2, "both were recorded");
        }
        let d = Db::open(&path).unwrap();
        assert_eq!(
            d.top_plays(0, 20),
            vec![("{\"yt\":1}".to_string(), 1)],
            "only the YouTube play survives"
        );
        drop(d);
        std::fs::remove_file(&path).ok();
    }

    fn cached(url: &str, expires_at: i64) -> CachedStream {
        CachedStream {
            url: url.to_owned(),
            itag: 251,
            expires_at,
            loudness_db: None,
            is_video: None,
            ping_url: None,
            ping_client: None,
        }
    }

    #[test]
    fn put_stream_drops_entries_that_have_already_expired() {
        let d = db();
        d.put_stream("stale", &cached("https://x/1", 1_000), 900);
        d.put_stream("live", &cached("https://x/2", 9_000), 900);
        assert!(d.get_stream("stale", 900).is_some(), "not expired yet at t=900");

        // t=2000: "stale" expired at 1_000, so writing anything now sweeps it.
        d.put_stream("fresh", &cached("https://x/3", 8_000), 2_000);
        assert!(d.get_stream("stale", 2_000).is_none());
        assert!(d.get_stream("live", 2_000).is_some(), "unexpired rows survive the sweep");
        assert!(d.get_stream("fresh", 2_000).is_some(), "the row just written survives it");
    }

    /// A cache hit skips `/player`, so stream metadata used after the resolve has to survive too.
    #[test]
    fn put_stream_round_trips_metadata() {
        let d = db();
        let mut mv = cached("https://x/1", 9_000);
        mv.is_video = Some(true);
        mv.ping_url = Some("https://s.youtube.com/api/stats/playback".into());
        mv.ping_client = Some("ANDROID_VR_1_65_10".into());
        let mut song = cached("https://x/2", 9_000);
        song.is_video = Some(false);
        d.put_stream("mv", &mv, 900);
        d.put_stream("song", &song, 900);
        d.put_stream("unknown", &cached("https://x/3", 9_000), 900);
        let got = d.get_stream("mv", 900).unwrap();
        assert_eq!(got.is_video, Some(true));
        assert_eq!(got.ping_client.as_deref(), Some("ANDROID_VR_1_65_10"));
        assert!(got.ping_url.is_some());
        assert_eq!(d.get_stream("song", 900).unwrap().is_video, Some(false));
        assert_eq!(d.get_stream("unknown", 900).unwrap().is_video, None);
    }

    #[test]
    fn record_play_prunes_outside_the_window() {
        let d = db();
        d.record_play("stale", "{}", 1_000, 60);
        d.record_play("fresh", "{}", 5_000, 60); // prunes anything before 4_940
        assert_eq!(d.top_plays(0, 20), vec![("{}".to_string(), 1)]);
    }

    #[test]
    fn auth_identity_projections_are_updated_and_cleared_together() {
        let d = db();
        d.set_auth_identity(
            "SAPISID=cookie-a",
            r#"{"data_sync_id":"channel-a"}"#,
            Some("channel-a"),
            r#"{"name":"Channel A"}"#,
        )
        .unwrap();
        assert_eq!(d.get_setting("data_sync_id").as_deref(), Some("channel-a"));
        assert_eq!(
            d.get_setting("selected_identity_json").as_deref(),
            Some(r#"{"data_sync_id":"channel-a"}"#)
        );
        assert_eq!(d.get_setting("account_json").as_deref(), Some(r#"{"name":"Channel A"}"#));
        assert_eq!(d.get_setting("session_cookie").as_deref(), Some("SAPISID=cookie-a"));

        d.set_pending_auth_selection("SAPISID=cookie-b").unwrap();
        assert_eq!(d.get_setting("session_cookie").as_deref(), Some("SAPISID=cookie-b"));
        assert_eq!(d.get_setting("selected_identity_json"), None);
        assert_eq!(d.get_setting("data_sync_id"), None);
        assert_eq!(d.get_setting("account_json"), None);
        assert_eq!(d.get_setting("account_selection_pending").as_deref(), Some("true"));

        d.set_auth_identity(
            "SAPISID=cookie-b",
            r#"{"data_sync_id":null}"#,
            None,
            r#"{"name":"Single channel"}"#,
        )
        .unwrap();
        assert_eq!(d.get_setting("data_sync_id"), None, "a stale delegated id must be deleted");
        assert_eq!(d.get_setting("account_selection_pending"), None);

        d.clear_auth_identity().unwrap();
        assert_eq!(d.get_setting("session_cookie"), None);
        assert_eq!(d.get_setting("selected_identity_json"), None);
        assert_eq!(d.get_setting("data_sync_id"), None);
        assert_eq!(d.get_setting("account_json"), None);
    }

    fn raw_setting(d: &Db, key: &str) -> Option<String> {
        let conn = d.0.lock().unwrap();
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).ok()
    }

    #[test]
    fn credentials_are_sealed_at_rest_and_read_back_plain() {
        let d = db();
        d.set_setting("lastfm_session_key", "lastfm-secret-1");
        d.set_auth_identity("SAPISID=cookie-secret", "{}", None, "{}").unwrap();
        d.set_setting("volume", "42");
        assert_eq!(d.get_setting("lastfm_session_key").as_deref(), Some("lastfm-secret-1"));
        assert_eq!(d.get_setting("session_cookie").as_deref(), Some("SAPISID=cookie-secret"));
        assert_eq!(
            raw_setting(&d, "volume").as_deref(),
            Some("42"),
            "ordinary settings stay plain"
        );
        assert!(d
            .settings_for_keys(&["session_cookie", "volume"])
            .iter()
            .all(|(k, _)| k == "volume"));
        if cfg!(windows) {
            for (key, secret) in
                [("lastfm_session_key", "lastfm-secret-1"), ("session_cookie", "cookie-secret")]
            {
                let raw = raw_setting(&d, key).unwrap();
                assert!(crate::secrets::is_sealed(&raw), "{key} sealed at rest");
                assert!(!raw.contains(secret), "{key} plaintext absent from the file");
            }
        }
        d.set_setting("lastfm_session_key", "");
        assert_eq!(
            raw_setting(&d, "lastfm_session_key").as_deref(),
            Some(""),
            "signing out stays empty"
        );
    }

    #[test]
    fn legacy_plaintext_credentials_are_sealed_on_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.sqlite");
        {
            let d = Db::open(&path).unwrap();
            let conn = d.0.lock().unwrap();
            conn.execute(
                "INSERT INTO settings(key, value) VALUES('session_cookie', 'SAPISID=legacy')",
                [],
            )
            .unwrap();
        }
        let d = Db::open(&path).unwrap();
        assert_eq!(d.get_setting("session_cookie").as_deref(), Some("SAPISID=legacy"));
        let raw = raw_setting(&d, "session_cookie").unwrap();
        assert_eq!(crate::secrets::is_sealed(&raw), cfg!(windows));
    }

    #[test]
    fn an_unreadable_credential_reads_as_signed_out() {
        let d = db();
        {
            let conn = d.0.lock().unwrap();
            conn.execute(
                "INSERT INTO settings(key, value) VALUES('session_cookie', 'dpapi:v1:AAAA')",
                [],
            )
            .unwrap();
        }
        assert_eq!(d.get_setting("session_cookie"), None);
    }
}

// Queue persistence lives in the `settings` KV as a JSON blob (`queue_json`) + `queue_position`,
// so restore round-trips the full SongItem losslessly via serde (UI state §state).
