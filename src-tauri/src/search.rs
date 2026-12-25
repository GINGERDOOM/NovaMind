//! Hybrid retrieval over the local knowledge base.
//!
//! * **Keyword**: BM25 over an inverted index kept in SQLite (`terms` table).
//! * **Semantic**: cosine similarity over embeddings produced by a local
//!   embedding model, when one is configured. Purely optional — without it,
//!   keyword search still works offline.
//!
//! Results are merged with a weighted score so either signal can surface a chunk.

use crate::error::AppResult;
use rusqlite::{params, Connection};
use std::collections::HashMap;

const K1: f64 = 1.2;
const B: f64 = 0.75;

#[derive(Debug, Clone)]
pub struct ScoredChunk {
    pub chunk_id: String,
    pub document_id: String,
    pub page: Option<i64>,
    pub text: String,
    pub score: f64,
    pub keyword_score: f64,
    pub semantic_score: Option<f64>,
}

pub fn index_text(conn: &Connection, chunk_id: &str, text: &str) -> AppResult<i64> {
    let frequencies = crate::text::term_frequencies(text);
    let mut stmt =
        conn.prepare("INSERT OR REPLACE INTO terms(term, chunk_id, tf) VALUES (?1, ?2, ?3)")?;
    for (term, tf) in &frequencies {
        stmt.execute(params![term, chunk_id, tf])?;
    }
    Ok(frequencies.values().sum())
}

pub fn remove_document_terms(conn: &Connection, document_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM terms WHERE chunk_id IN (SELECT id FROM chunks WHERE document_id = ?1)",
        params![document_id],
    )?;
    Ok(())
}

fn corpus_stats(conn: &Connection) -> AppResult<(f64, f64)> {
    let (count, total): (i64, Option<i64>) =
        conn.query_row("SELECT COUNT(*), SUM(tokens) FROM chunks", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if count == 0 {
        return Ok((0.0, 1.0));
    }
    let avg = total.unwrap_or(0) as f64 / count as f64;
    Ok((count as f64, avg.max(1.0)))
}

pub fn bm25(conn: &Connection, query: &str, limit: usize) -> AppResult<Vec<ScoredChunk>> {
    let mut terms = crate::text::tokenize(query);
    terms.sort();
    terms.dedup();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let (n_docs, avg_len) = corpus_stats(conn)?;
    if n_docs == 0.0 {
        return Ok(Vec::new());
    }

    let placeholders = vec!["?"; terms.len()].join(",");
    let mut df: HashMap<String, f64> = HashMap::new();
    {
        let sql = format!("SELECT term, COUNT(DISTINCT chunk_id) FROM terms WHERE term IN ({placeholders}) GROUP BY term");
        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::ToSql> =
            terms.iter().map(|t| t as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params.as_slice(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (term, count) = row?;
            df.insert(term, count as f64);
        }
    }

    let sql = format!(
        "SELECT t.chunk_id, t.term, t.tf, c.tokens, c.document_id, c.page, c.text
         FROM terms t JOIN chunks c ON c.id = t.chunk_id
         WHERE t.term IN ({placeholders})
         LIMIT 40000"
    );
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<&dyn rusqlite::ToSql> =
        terms.iter().map(|t| t as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(params.as_slice(), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<i64>>(5)?,
            r.get::<_, String>(6)?,
        ))
    })?;

    let mut scores: HashMap<String, ScoredChunk> = HashMap::new();
    for row in rows {
        let (chunk_id, term, tf, tokens, document_id, page, text) = row?;
        let df_value = df.get(&term).copied().unwrap_or(0.0);
        if df_value == 0.0 {
            continue;
        }
        let idf = (1.0 + (n_docs - df_value + 0.5) / (df_value + 0.5)).ln();
        let dl = tokens.max(1) as f64;
        let denom = tf as f64 + K1 * (1.0 - B + B * dl / avg_len);
        let contribution = idf * (tf as f64 * (K1 + 1.0)) / denom.max(1e-9);
        let entry = scores
            .entry(chunk_id.clone())
            .or_insert_with(|| ScoredChunk {
                chunk_id,
                document_id,
                page,
                text,
                score: 0.0,
                keyword_score: 0.0,
                semantic_score: None,
            });
        entry.score += contribution;
        entry.keyword_score += contribution;
    }

    let mut out: Vec<ScoredChunk> = scores.into_values().collect();
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit);
    Ok(out)
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += (*x as f64) * (*y as f64);
        na += (*x as f64) * (*x as f64);
        nb += (*y as f64) * (*y as f64);
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

pub fn semantic(
    conn: &Connection,
    query_embedding: &[f32],
    limit: usize,
) -> AppResult<Vec<ScoredChunk>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.document_id, c.page, c.text, c.embedding
         FROM chunks c WHERE c.embedding IS NOT NULL LIMIT 20000",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Vec<u8>>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (chunk_id, document_id, page, text, blob) = row?;
        let embedding: Vec<f32> = blob
            .chunks(4)
            .filter(|c| c.len() == 4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let score = cosine(query_embedding, &embedding);
        if score > 0.05 {
            out.push(ScoredChunk {
                chunk_id,
                document_id,
                page,
                text,
                score,
                keyword_score: 0.0,
                semantic_score: Some(score),
            });
        }
    }
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit);
    Ok(out)
}

/// Reciprocal rank fusion to blend keyword and semantic result lists.
pub fn hybrid(
    conn: &Connection,
    query: &str,
    query_embedding: Option<&[f32]>,
    limit: usize,
) -> AppResult<Vec<ScoredChunk>> {
    let keyword = bm25(conn, query, limit * 3)?;
    let semantic_hits = match query_embedding {
        Some(embedding) => semantic(conn, embedding, limit * 3)?,
        None => Vec::new(),
    };
    if semantic_hits.is_empty() {
        return Ok(keyword.into_iter().take(limit).collect());
    }

    let mut fused: HashMap<String, ScoredChunk> = HashMap::new();
    for (rank, hit) in keyword.iter().enumerate() {
        let entry = fused
            .entry(hit.chunk_id.clone())
            .or_insert_with(|| hit.clone());
        entry.score = 1.0 / (60.0 + rank as f64);
        entry.keyword_score = hit.keyword_score;
    }
    for (rank, hit) in semantic_hits.iter().enumerate() {
        let entry = fused
            .entry(hit.chunk_id.clone())
            .or_insert_with(|| hit.clone());
        entry.score += 1.0 / (60.0 + rank as f64);
        entry.semantic_score = hit.semantic_score;
        if entry.text.is_empty() {
            entry.text = hit.text.clone();
        }
    }
    let mut out: Vec<ScoredChunk> = fused.into_values().collect();
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit);
    Ok(out)
}

pub fn embedding_to_blob(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(conn: &Connection) {
        conn.execute(
            "INSERT INTO documents(id,title,path,kind,bytes,hash,pages,added_at,chunks) VALUES ('d1','Doc','','txt',1,'h1',1,'now',0)",
            [],
        )
        .unwrap();
        for (i, text) in [
            "Solar panels convert sunlight into electricity using photovoltaic cells.",
            "Wind turbines generate power from moving air.",
            "The history of the printing press changed publishing forever.",
        ]
        .iter()
        .enumerate()
        {
            let id = format!("c{i}");
            conn.execute(
                "INSERT INTO chunks(id,document_id,idx,page,text,tokens) VALUES (?1,'d1',?2,NULL,?3,0)",
                params![id, i as i64, text],
            )
            .unwrap();
            index_text(conn, &id, text).unwrap();
        }
    }

    #[test]
    fn bm25_ranks_relevant_chunk_first() {
        let conn = crate::db::open_in_memory().unwrap();
        seed(&conn);
        let hits = bm25(&conn, "solar electricity", 5).unwrap();
        assert!(!hits.is_empty());
        assert!(hits[0].text.contains("Solar panels"));
        assert!(hits[0].keyword_score > 0.0);
    }

    #[test]
    fn bm25_handles_empty_corpus_and_unknown_terms() {
        let conn = crate::db::open_in_memory().unwrap();
        assert!(bm25(&conn, "anything", 5).unwrap().is_empty());
        seed(&conn);
        assert!(bm25(&conn, "quantum", 5).unwrap().is_empty());
    }

    #[test]
    fn cosine_similarity_bounds() {
        let a = [1.0f32, 0.0, 0.0];
        let b = [1.0f32, 0.0, 0.0];
        let c = [0.0f32, 1.0, 0.0];
        assert!((cosine(&a, &b) - 1.0).abs() < 1e-6);
        assert!(cosine(&a, &c).abs() < 1e-6);
        assert_eq!(cosine(&a, &[1.0]), 0.0);
    }

    #[test]
    fn hybrid_without_embeddings_returns_keyword_hits() {
        let conn = crate::db::open_in_memory().unwrap();
        seed(&conn);
        let hits = hybrid(&conn, "wind turbines", None, 3).unwrap();
        assert!(hits[0].text.to_lowercase().contains("wind"));
    }
}
