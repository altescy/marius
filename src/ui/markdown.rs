//! Shared, session-local Markdown parsing for the outline and recycled previews.
use indexmap::IndexMap;
use marius::notebook::CellId;
use nsh_base::text_view::Document;
use std::sync::{Arc, Mutex, OnceLock};

const MAX_ENTRIES: usize = 64;
const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Default)]
pub(super) struct Cache(Arc<Mutex<Entries>>);

type Parsed = Arc<OnceLock<Arc<Document>>>;

#[derive(Default)]
struct Entries {
    items: IndexMap<(CellId, u64), (usize, Parsed)>,
    bytes: usize,
}

impl Cache {
    pub fn parse(&self, id: CellId, revision: u64, source: &str) -> Arc<Document> {
        if source.len() > MAX_SOURCE_BYTES {
            return Arc::new(super::cell::parse_markdown(source));
        }
        // Lock only the index. Concurrent workers for the same revision share
        // the parse, while other cells can proceed independently.
        let key = (id, revision);
        let slot = {
            let mut cache = self.0.lock().unwrap();
            let slot = if let Some((_, slot)) = cache.items.shift_remove(&key) {
                slot
            } else {
                cache.bytes += source.len();
                Arc::default()
            };
            cache.items.insert(key, (source.len(), slot.clone()));
            while cache.items.len() > MAX_ENTRIES || cache.bytes > MAX_SOURCE_BYTES {
                let (_, (size, _)) = cache.items.shift_remove_index(0).unwrap();
                cache.bytes -= size;
            }
            slot
        };
        slot.get_or_init(|| Arc::new(super::cell::parse_markdown(source)))
            .clone()
    }
}

#[test]
fn revisions_and_eviction_do_not_reuse_an_old_document() {
    let cache = Cache::default();
    let first = cache.parse(CellId(1), 0, "# One");
    assert!(Arc::ptr_eq(&first, &cache.parse(CellId(1), 0, "# One")));
    assert_eq!(cache.parse(CellId(1), 1, "# Two").plain_text(), "Two");
    for i in 2..=MAX_ENTRIES as u64 + 1 {
        cache.parse(CellId(i), 0, "note");
    }
    assert!(!Arc::ptr_eq(&first, &cache.parse(CellId(1), 0, "# One")));
    assert_eq!(cache.0.lock().unwrap().items.len(), MAX_ENTRIES);
}
