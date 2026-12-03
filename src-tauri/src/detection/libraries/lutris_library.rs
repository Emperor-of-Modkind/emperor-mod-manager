//! Uninstalled Lutris library discovery from `~/.local/share/lutris/pga.db` (Linux).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use super::{
    finish_library_game, LibraryGame, LibraryGameMeta, LibrarySection, LibrarySource,
};

#[cfg(target_os = "linux")]
pub fn scan_lutris_library() -> Option<LibrarySection> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let cache_home = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".cache"));

    let db_path = data_home.join("lutris").join("pga.db");
    let cover_dir = cache_home.join("lutris").join("coverart");
    scan_lutris_db(&db_path, &cover_dir)
}

pub fn scan_lutris_db(db_path: &Path, cover_dir: &Path) -> Option<LibrarySection> {
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;

    let total_owned: usize = conn
        .query_row("SELECT COUNT(*) FROM games WHERE slug IS NOT NULL AND name IS NOT NULL", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as usize;

    let columns = table_columns(&conn, "games");
    let col_year = if columns.contains("year") { "year" } else { "NULL" };
    let col_playtime = if columns.contains("playtime") { "playtime" } else { "NULL" };
    let col_lastplayed = if columns.contains("lastplayed") { "lastplayed" } else { "NULL" };
    let col_hidden = if columns.contains("hidden") { "COALESCE(hidden, 0)" } else { "0" };
    let col_id = if columns.contains("id") { "id" } else { "NULL" };

    let categories_by_game = load_lutris_categories(&conn);

    let sql = format!(
        "SELECT {col_id}, slug, name, service, platform, {col_year}, {col_playtime}, {col_lastplayed}, {col_hidden} \
         FROM games WHERE COALESCE(installed, 0) = 0 AND slug IS NOT NULL AND name IS NOT NULL"
    );
    let mut stmt = conn.prepare(&sql).ok()?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<f64>>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, i64>(8).unwrap_or(0),
            ))
        })
        .ok()?;

    let mut games: Vec<LibraryGame> = Vec::new();
    for row in rows.flatten() {
        let (row_id, slug, title, service, platform, year, playtime_hrs, lastplayed, hidden_col) = row;
        let slug = slug.trim().to_string();
        let title = title.trim().to_string();
        if slug.is_empty() || title.is_empty() {
            continue;
        }
        let cover_path = resolve_lutris_cover(cover_dir, &slug);
        let platforms = platform
            .map(|p| vec![p.to_ascii_lowercase()])
            .unwrap_or_else(|| vec!["linux".to_string()]);
        let metadata = LibraryGameMeta {
            lutris_slug: Some(slug.clone()),
            lutris_service: service.filter(|s| !s.trim().is_empty()),
            ..LibraryGameMeta::default()
        };
        let mut game = finish_library_game(
            LibrarySource::Lutris,
            slug.clone(),
            title,
            cover_path,
            None,
            None,
            platforms,
            false,
            metadata,
        );
        game.release_year = year
            .filter(|&y| (1970..=2100).contains(&y))
            .map(|y| y as u16);
        game.playtime_minutes = playtime_hrs
            .filter(|&h| h > 0.0)
            .map(|h| (h * 60.0).round() as u32);
        game.last_played = lastplayed.filter(|&ts| ts > 0);
        game.is_hidden = hidden_col != 0;
        game.store_url = Some(format!("https://lutris.net/games/{slug}"));
        if let Some(gid) = row_id {
            if let Some(cats) = categories_by_game.get(&gid) {
                for c in cats {
                    if c.eq_ignore_ascii_case("favorite") {
                        game.is_favorite = true;
                    } else if c.eq_ignore_ascii_case(".hidden") || c.eq_ignore_ascii_case("hidden") {
                        game.is_hidden = true;
                    } else if !c.starts_with('.') {
                        game.collections.push(c.clone());
                    }
                }
            }
        }
        games.push(game);
    }

    if total_owned == 0 && games.is_empty() {
        return None;
    }

    Some(LibrarySection {
        source: LibrarySource::Lutris,
        label: LibrarySource::Lutris.label().to_string(),
        total_owned: total_owned.max(games.len()),
        games,
        warning: None,
        free_disk_bytes: None,
    })
}

fn table_columns(conn: &Connection, table: &str) -> HashSet<String> {
    let mut cols = HashSet::new();
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) else {
        return cols;
    };
    if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) {
        for name in rows.flatten() {
            cols.insert(name.to_ascii_lowercase());
        }
    }
    cols
}

fn load_lutris_categories(conn: &Connection) -> HashMap<i64, Vec<String>> {
    let mut map: HashMap<i64, Vec<String>> = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT gc.game_id, c.name \
         FROM games_categories gc \
         JOIN categories c ON c.id = gc.category_id \
         WHERE c.name IS NOT NULL",
    ) else {
        return map;
    };
    if let Ok(rows) = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    }) {
        for (game_id, name) in rows.flatten() {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                let entry = map.entry(game_id).or_default();
                if !entry.iter().any(|e| e == trimmed) {
                    entry.push(trimmed.to_string());
                }
            }
        }
    }
    map
}

fn resolve_lutris_cover(cover_dir: &Path, slug: &str) -> Option<String> {
    for ext in ["jpg", "png", "webp"] {
        let p = cover_dir.join(format!("{slug}.{ext}"));
        if p.is_file() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_uninstalled_games_from_lutris_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("pga.db");
        let cover_dir = dir.path().join("coverart");
        fs::create_dir_all(&cover_dir).unwrap();
        fs::write(cover_dir.join("witcher-3.jpg"), b"fake").unwrap();

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, slug TEXT, name TEXT, service TEXT, platform TEXT, installed INTEGER, year INTEGER, playtime REAL, lastplayed INTEGER, hidden INTEGER)",
            [],
        )
        .unwrap();
        conn.execute(
            "CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games (id, slug, name, service, platform, installed, year, playtime, lastplayed, hidden) VALUES (1, 'witcher-3', 'The Witcher 3: Wild Hunt', 'gog', 'Windows', 0, 2015, 12.5, 1700000000, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games (id, slug, name, service, platform, installed) VALUES (2, 'hades', 'Hades', 'steam', 'Windows', 1)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO categories (id, name) VALUES (1, 'favorite'), (2, 'RPGs')", [])
            .unwrap();
        conn.execute("INSERT INTO games_categories (game_id, category_id) VALUES (1, 1), (1, 2)", [])
            .unwrap();
        drop(conn);

        let section = scan_lutris_db(&db_path, &cover_dir).unwrap();
        assert_eq!(section.total_owned, 2);
        assert_eq!(section.games.len(), 1);
        assert_eq!(section.games[0].title, "The Witcher 3: Wild Hunt");
        assert_eq!(section.games[0].external_id, "witcher-3");
        assert!(section.games[0].cover_path.is_some());
        assert_eq!(section.games[0].release_year, Some(2015));
        assert_eq!(section.games[0].playtime_minutes, Some(750));
        assert_eq!(section.games[0].last_played, Some(1700000000));
        assert!(section.games[0].is_favorite);
        assert_eq!(section.games[0].collections, vec!["RPGs"]);
    }
}
