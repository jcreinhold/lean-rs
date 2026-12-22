#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

use crate::normalize;

type Hit = (u64, String);
type Visit<'a> = dyn Fn(Hit) -> Result<bool, String> + 'a;

pub struct Index {
    rows: Vec<Hit>,
}

pub fn build_index(labels: Vec<String>) -> Result<Index, String> {
    let mut rows = Vec::with_capacity(labels.len());
    for (id, label) in labels.into_iter().enumerate() {
        rows.push((id as u64, normalize(label)?));
    }
    rows.sort_by(|a, b| a.1.cmp(&b.1));
    BUILT.fetch_add(1, Ordering::Relaxed);
    Ok(Index { rows })
}

// Return the number delivered, including the hit that stopped the search.
pub fn search(index: &Index, query: String, visit: &Visit<'_>) -> Result<u64, String> {
    let prefix = normalize(query)?;
    let first = index.rows.partition_point(|(_, label)| label < &prefix);
    let mut delivered = 0;
    for hit in &index.rows[first..] {
        if !hit.1.starts_with(&prefix) {
            break;
        }
        delivered += 1;
        if !visit(hit.clone())? {
            break;
        }
    }
    Ok(delivered)
}

// Let the native caller check the lifetime of its shared index.
static BUILT: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);

impl Drop for Index {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn index_counts((): ()) -> Result<(u64, u64), String> {
    Ok((BUILT.load(Ordering::Relaxed), DROPPED.load(Ordering::Relaxed)))
}
