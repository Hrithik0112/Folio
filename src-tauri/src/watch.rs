use std::{
    collections::HashSet,
    fs::{self, File},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};
use rusqlite::Connection;
use serde::Serialize;

use crate::{db::Vault, error::Error, importer, library};

const DEBOUNCE: Duration = Duration::from_millis(230);
const MAX_DELAY: Duration = Duration::from_millis(900);
const MAX_PATHS: usize = 250;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryChanged {
    pub vault_id: String,
    pub available: bool,
}

#[derive(Default)]
struct Inbox {
    paths: HashSet<PathBuf>,
    rescan: bool,
    stopped: bool,
    first: Option<Instant>,
    last: Option<Instant>,
}
type Queue = Arc<(Mutex<Inbox>, Condvar)>;

struct Active {
    vault_id: String,
    root: PathBuf,
    queue: Queue,
    _watcher: RecommendedWatcher,
}

impl Drop for Active {
    fn drop(&mut self) {
        let (mutex, ready) = &*self.queue;
        if let Ok(mut queue) = mutex.lock() {
            queue.stopped = true;
        }
        ready.notify_one();
    }
}

#[derive(Default)]
pub struct VaultWatcher(Mutex<Option<Active>>);

impl VaultWatcher {
    pub fn stop(&self) {
        if let Ok(mut active) = self.0.lock() {
            *active = None;
        }
    }

    pub fn start(
        &self,
        vault: &Vault,
        db: Connection,
        lock: File,
        changed: impl Fn(LibraryChanged) + Send + 'static,
    ) -> bool {
        let Ok(mut current) = self.0.lock() else {
            return false;
        };
        if current
            .as_ref()
            .is_some_and(|active| active.vault_id == vault.id && active.root == vault.path)
        {
            return true;
        }
        *current = None;
        let queue = Queue::default();
        let callback_queue = queue.clone();
        let watched = vault.path.clone();
        let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let (mutex, ready) = &*callback_queue;
            let Ok(mut queue) = mutex.lock() else {
                return;
            };
            let mut relevant = false;
            match event {
                Ok(_) if queue.stopped => return,
                Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
                Ok(event) => {
                    if event.need_rescan() {
                        queue.rescan = true;
                        relevant = true;
                    }
                    for path in event.paths {
                        let Ok(relative) = path.strip_prefix(&watched) else {
                            continue;
                        };
                        if relative
                            .components()
                            .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
                        {
                            continue;
                        }
                        relevant = true;
                        if relative.as_os_str().is_empty() || queue.paths.len() >= MAX_PATHS {
                            queue.rescan = true;
                            queue.paths.clear();
                        }
                        if !queue.rescan {
                            queue.paths.insert(relative.to_owned());
                        }
                    }
                }
                Err(_) => {
                    relevant = true;
                    queue.rescan = true;
                }
            }
            if relevant {
                let now = Instant::now();
                queue.first.get_or_insert(now);
                queue.last = Some(now);
                ready.notify_one();
            }
        });
        let Ok(mut watcher) = watcher else {
            return false;
        };
        if watcher
            .watch(&vault.path, RecursiveMode::Recursive)
            .is_err()
        {
            return false;
        }
        let worker_queue = queue.clone();
        let snapshot = vault.clone();
        thread::spawn(move || process(worker_queue, snapshot, db, lock, changed));
        *current = Some(Active {
            vault_id: vault.id.clone(),
            root: vault.path.clone(),
            queue,
            _watcher: watcher,
        });
        true
    }
}

fn process(
    queue: Queue,
    vault: Vault,
    mut db: Connection,
    lock: File,
    changed: impl Fn(LibraryChanged),
) {
    while let Some((rescan, paths)) = next_batch(&queue) {
        if fs::read_dir(&vault.path).is_err() {
            changed(LibraryChanged {
                vault_id: vault.id.clone(),
                available: false,
            });
            return;
        }
        if !rescan && paths.is_empty() {
            continue;
        }
        let Ok(()) = lock.lock() else { continue };
        if queue.0.lock().map_or(true, |queue| queue.stopped) {
            return;
        }
        let result = if rescan {
            importer::recover(&mut db, &vault.path).and_then(|()| {
                library::reconcile(
                    &mut db,
                    &vault.path,
                    || queue.0.lock().map_or(true, |queue| queue.stopped),
                    |_| {},
                )
                .map(|_| ())
            })
        } else {
            library::reconcile_paths(&mut db, &vault.path, paths)
        };
        let _ = lock.unlock();
        if result.is_ok() && queue.0.lock().is_ok_and(|queue| !queue.stopped) {
            changed(LibraryChanged {
                vault_id: vault.id.clone(),
                available: true,
            });
        } else if matches!(result, Err(Error::Storage(ref error)) if error.kind() == std::io::ErrorKind::NotFound)
        {
            changed(LibraryChanged {
                vault_id: vault.id.clone(),
                available: false,
            });
        }
    }
}

fn next_batch(queue: &Queue) -> Option<(bool, HashSet<PathBuf>)> {
    let (mutex, ready) = &**queue;
    let mut inbox = mutex.lock().ok()?;
    loop {
        if inbox.stopped {
            return None;
        }
        let (Some(first), Some(last)) = (inbox.first, inbox.last) else {
            // A moved or unmounted watch root may stop emitting events entirely.
            let (next, heartbeat) = ready.wait_timeout(inbox, Duration::from_secs(3)).ok()?;
            inbox = next;
            if heartbeat.timed_out() && !inbox.stopped && inbox.first.is_none() {
                return Some((false, HashSet::new()));
            }
            continue;
        };
        let deadline = (first + MAX_DELAY).min(last + DEBOUNCE);
        if let Some(delay) = deadline.checked_duration_since(Instant::now()) {
            inbox = ready.wait_timeout(inbox, delay).ok()?.0;
        } else {
            inbox.first = None;
            inbox.last = None;
            return Some((
                std::mem::take(&mut inbox.rescan),
                std::mem::take(&mut inbox.paths),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Repository, search};
    use std::{path::Path, sync::mpsc};

    #[test]
    fn updates_only_changed_documents_and_deletes_stale_search_results() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(root.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        fs::write(vault.path.join("a.md"), "# Apples").unwrap();
        fs::write(vault.path.join("b.md"), "# Pears").unwrap();
        library::reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        fs::write(vault.path.join("a.md"), "# Lemons").unwrap();
        fs::write(vault.path.join("b.md"), "# Plums").unwrap();
        library::reconcile_paths(&mut db, &vault.path, [PathBuf::from("a.md")]).unwrap();
        assert_eq!(search::search(&db, "lemons", None).unwrap().hits.len(), 1);
        assert!(search::search(&db, "plums", None).unwrap().hits.is_empty());
        let id: String = db
            .query_row(
                "SELECT id FROM articles WHERE relative_path = 'a.md'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        fs::rename(vault.path.join("a.md"), vault.path.join("changed.md")).unwrap();
        library::reconcile_paths(&mut db, &vault.path, ["a.md".into(), "changed.md".into()])
            .unwrap();
        let renamed: String = db
            .query_row(
                "SELECT id FROM articles WHERE relative_path = 'changed.md'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(renamed, id);
        fs::remove_file(vault.path.join("changed.md")).unwrap();
        library::reconcile_paths(&mut db, &vault.path, [PathBuf::from("changed.md")]).unwrap();
        assert!(search::search(&db, "lemons", None).unwrap().hits.is_empty());
    }

    #[test]
    #[ignore = "requires access to the native macOS filesystem events service"]
    fn native_watcher_reindexes_file_edits_and_removals() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(root.path(), false).unwrap();
        let doc = Path::new(&vault.path).join("note.md");
        fs::write(&doc, "# Routing").unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        library::reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let watcher = VaultWatcher::default();
        let (send, receive) = mpsc::channel();
        assert!(watcher.start(
            &vault,
            repo.library(&vault.id).unwrap(),
            repo.work_lock(&vault.id).unwrap(),
            move |event| {
                let _ = send.send(event);
            }
        ));
        fs::write(&doc, "# Throttling").unwrap();
        wait_for_search(&receive, &db, "throttling", true);
        assert!(search::search(&db, "routing", None)
            .unwrap()
            .hits
            .is_empty());
        fs::remove_file(&doc).unwrap();
        wait_for_search(&receive, &db, "throttling", false);
        let moved = tempfile::tempdir().unwrap();
        fs::rename(&vault.path, moved.path().join("moved-vault")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(9);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let event = receive
                .recv_timeout(remaining)
                .expect("watcher did not flag the moved vault");
            if !event.available {
                break;
            }
        }
        watcher.stop();
    }

    fn wait_for_search(
        events: &mpsc::Receiver<LibraryChanged>,
        db: &Connection,
        term: &str,
        present: bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(9);
        loop {
            let has_result = !search::search(db, term, None).unwrap().hits.is_empty();
            if has_result == present {
                return;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let event = events
                .recv_timeout(remaining)
                .expect("watcher did not publish the filesystem change");
            assert!(event.available);
        }
    }
}
