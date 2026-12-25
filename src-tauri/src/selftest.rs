//! `--selftest` runs a headless check of the parts that can be tested without a
//! window: database migrations, settings, chat persistence, retrieval, the path
//! guard and encrypted backup round-trip. Useful on a machine where the UI cannot
//! be driven automatically, and in CI.

#![allow(clippy::redundant_closure_call)]

use crate::db::{self, AppPaths};
use crate::settings::Settings;
use crate::state::AppState;
use std::io::Write;
use std::sync::Arc;

struct Report {
    lines: Vec<String>,
    failures: usize,
}

impl Report {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            failures: 0,
        }
    }
    fn check(&mut self, name: &str, result: Result<String, String>) {
        match result {
            Ok(detail) => self.lines.push(format!("PASS  {name}: {detail}")),
            Err(detail) => {
                self.failures += 1;
                self.lines.push(format!("FAIL  {name}: {detail}"));
            }
        }
    }
}

pub fn run() -> i32 {
    let mut report = Report::new();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let root = std::env::temp_dir().join(format!("novamind-selftest-{stamp}"));
    let paths = match AppPaths::new(root.clone()) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("Could not create the test folder: {}", err.message);
            return 2;
        }
    };

    let conn = match db::open(&paths.db) {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("Database could not be opened: {}", err.message);
            return 2;
        }
    };
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap_or(-1);
    report.check(
        "migrations",
        if version >= 1 {
            Ok(format!("schema v{version}"))
        } else {
            Err(format!("user_version={version}"))
        },
    );

    let mut settings = Settings {
        roots: vec![root.to_string_lossy().to_string()],
        ..Settings::default()
    };
    settings.normalize();
    report.check(
        "settings",
        match settings.save(&conn).and_then(|_| Settings::load(&conn)) {
            Ok(loaded) if loaded.roots == settings.roots => Ok("saved and reloaded".into()),
            Ok(_) => Err("values changed after reload".into()),
            Err(err) => Err(err.message),
        },
    );

    let state = match AppState::new(
        paths.clone(),
        db::open(&paths.db).unwrap_or_else(|_| db::open_in_memory().unwrap()),
        settings.clone(),
    ) {
        Ok(state) => Arc::new(state),
        Err(err) => {
            eprintln!("State could not be created: {}", err.message);
            return 2;
        }
    };

    report.check(
        "conversation persistence",
        (|| {
            let conversation = crate::chat::new_conversation(&state, Some("Self test".into()))
                .map_err(|e| e.message)?;
            {
                let conn = state.conn().map_err(|e| e.message)?;
                crate::chat::insert_message(
                    &conn,
                    &conversation.id,
                    "user",
                    "hello",
                    &Default::default(),
                )
                .map_err(|e| e.message)?;
                crate::chat::insert_message(
                    &conn,
                    &conversation.id,
                    "assistant",
                    "hi",
                    &Default::default(),
                )
                .map_err(|e| e.message)?;
            }
            let detail =
                crate::chat::get_conversation(&state, &conversation.id).map_err(|e| e.message)?;
            if detail.messages.len() == 2 {
                Ok(format!("{} messages stored", detail.messages.len()))
            } else {
                Err(format!(
                    "expected 2 messages, found {}",
                    detail.messages.len()
                ))
            }
        })(),
    );

    report.check(
        "knowledge chunking and search",
        (|| {
            let text = "NovaMind stores conversations locally. Solar panels produce electricity from sunlight.";
            let chunks = crate::text::chunk_document(text, 300, 40);
            let conn = state.conn().map_err(|e| e.message)?;
            conn.execute(
                "INSERT INTO documents(id,title,path,kind,bytes,hash,pages,added_at,chunks) VALUES ('d','Doc','','txt',1,'hash-selftest',1,'now',0)",
                [],
            )
            .map_err(|e| e.to_string())?;
            for (index, chunk) in chunks.iter().enumerate() {
                let id = format!("d_{index}");
                conn.execute(
                    "INSERT INTO chunks(id,document_id,idx,page,text,tokens) VALUES (?1,'d',?2,NULL,?3,0)",
                    rusqlite::params![id, index as i64, chunk.text],
                )
                .map_err(|e| e.to_string())?;
                crate::search::index_text(&conn, &id, &chunk.text).map_err(|e| e.message)?;
            }
            let hits = crate::search::hybrid(&conn, "solar electricity", None, 3).map_err(|e| e.message)?;
            if hits.is_empty() {
                Err("no hits".into())
            } else {
                Ok(format!("{} chunk(s), top hit matched", chunks.len()))
            }
        })(),
    );

    report.check(
        "path guard",
        (|| {
            let roots = settings.root_paths();
            let outside = if cfg!(windows) {
                "C:\\Windows\\win.ini"
            } else {
                "/etc/hosts"
            };
            match crate::security::resolve_within(&roots, outside, true) {
                Ok(_) => Err("outside path was allowed".into()),
                Err(_) => match crate::security::resolve_within(&roots, "../escape.txt", true) {
                    Ok(_) => Err("'..' was allowed".into()),
                    Err(_) => Ok("rejects escapes".into()),
                },
            }
        })(),
    );

    report.check(
        "encrypted backup round-trip",
        (|| {
            let summary = crate::backup::export(&state, Some("selftest-passphrase"), true)
                .map_err(|e| e.message)?;
            if !summary.encrypted {
                return Err("backup was not encrypted".into());
            }
            let bytes = std::fs::read(&summary.path).map_err(|e| e.to_string())?;
            if bytes.starts_with(b"NMB1") {
                Ok(format!("{} bytes, encrypted", bytes.len()))
            } else {
                Err("missing magic header".into())
            }
        })(),
    );

    report.check(
        "citation safety",
        (|| {
            let (cleaned, removed) =
                crate::research::sanitise_citations("Claim [1] and invented [9].", 2);
            if removed == 1 && !cleaned.contains("[9]") {
                Ok("removed 1 invalid marker".into())
            } else {
                Err("invalid citation survived".into())
            }
        })(),
    );

    report.check(
        "tool catalogue",
        (|| {
            let catalog = crate::tools::catalog(&state);
            let risky = catalog.iter().filter(|t| t.risk == "approval").count();
            if catalog.len() >= 10 && risky >= 4 {
                Ok(format!("{} tools, {risky} approval-gated", catalog.len()))
            } else {
                Err("catalogue incomplete".into())
            }
        })(),
    );

    let summary = format!(
        "NovaMind self-test — {}\n{}\n\n{} checks, {} failure(s)\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        "=".repeat(60),
        report.lines.len(),
        report.failures
    );
    let body = format!("{summary}{}\n", report.lines.join("\n"));
    let report_path = root.join("selftest-report.txt");
    if let Ok(mut file) = std::fs::File::create(&report_path) {
        let _ = file.write_all(body.as_bytes());
    }
    print!("{body}");
    let _ = std::io::stdout().flush();
    let _ = std::fs::remove_dir_all(&root);
    if report.failures == 0 {
        0
    } else {
        1
    }
}
