use anyhow::Result;
use bot_core::now;
use rusqlite::{params, Connection};
use std::collections::HashMap;

/// 对浮点语义向量执行 int8 标量量化（512 维仅占 512 字节，单机数万条常驻内存 < 5MB）。
pub fn quantize_i8(vec: &[f32]) -> (f32, Vec<u8>) {
    let max_abs = vec
        .iter()
        .map(|v| v.abs())
        .fold(0.0f32, f32::max);
    let scale = if max_abs > 1e-9 { max_abs / 127.0 } else { 1.0 };
    let bytes: Vec<u8> = vec
        .iter()
        .map(|&v| ((v / scale).round().clamp(-127.0, 127.0) as i8) as u8)
        .collect();
    (scale, bytes)
}

/// 两个 int8 量化向量的整数余弦相似度（无需解压回 f32）。
pub fn cosine_i8(a: &[u8], b: &[u8]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut dot = 0i64;
    let mut na = 0i64;
    let mut nb = 0i64;
    for i in 0..n {
        let va = (a[i] as i8) as i64;
        let vb = (b[i] as i8) as i64;
        dot += va * vb;
        na += va * va;
        nb += vb * vb;
    }
    if na == 0 || nb == 0 {
        return 0.0;
    }
    (dot as f64) / ((na as f64).sqrt() * (nb as f64).sqrt())
}

pub fn upsert(
    conn: &Connection,
    source_kind: &str,
    source_id: &str,
    model: &str,
    vec: &[f32],
) -> Result<()> {
    let (scale, blob) = quantize_i8(vec);
    conn.execute(
        "INSERT INTO memory_vectors(source_kind, source_id, model, dims, scale, vec_i8, updated_at)
         VALUES(?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(source_kind, source_id) DO UPDATE SET
           model=excluded.model, dims=excluded.dims, scale=excluded.scale,
           vec_i8=excluded.vec_i8, updated_at=excluded.updated_at",
        params![source_kind, source_id, model, vec.len() as i64, scale as f64, blob, now()],
    )?;
    Ok(())
}

pub fn search_top_k(
    conn: &Connection,
    source_kind: &str,
    query: &[f32],
    limit: usize,
) -> Result<Vec<(String, f64)>> {
    let (_, q_i8) = quantize_i8(query);
    let mut stmt = conn.prepare(
        "SELECT source_id, vec_i8 FROM memory_vectors WHERE source_kind = ?",
    )?;
    let mut scored: Vec<(String, f64)> = stmt
        .query_map(params![source_kind], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?
        .flatten()
        .map(|(id, blob)| {
            let sim = cosine_i8(&q_i8, &blob);
            (id, sim)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit.clamp(1, 50));
    Ok(scored)
}

/// Reciprocal Rank Fusion (RRF) 混合排序：融合 FTS5 BM25 排名与 int8 语义向量排名。
pub fn rrf_fuse(primary_ids: &[String], secondary_ids: &[String], k: f64) -> Vec<(String, f64)> {
    let mut scores: HashMap<String, f64> = HashMap::new();
    for (rank, id) in primary_ids.iter().enumerate() {
        *scores.entry(id.clone()).or_insert(0.0) += 1.0 / (k + (rank as f64) + 1.0);
    }
    for (rank, id) in secondary_ids.iter().enumerate() {
        *scores.entry(id.clone()).or_insert(0.0) += 1.0 / (k + (rank as f64) + 1.0);
    }
    let mut out: Vec<(String, f64)> = scores.into_iter().collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}
