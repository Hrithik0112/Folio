use std::{
    fs::File,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};

use rusqlite::Connection;
use serde::Serialize;
use uuid::Uuid;

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Status {
    Queued,
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    id: String,
    status: Status,
    rebuilding: bool,
    files_found: u64,
    unreadable_entries: u64,
}

struct Work {
    id: String,
    root: PathBuf,
    db: Connection,
    lock: File,
    rebuilding: bool,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Queue {
    latest: Option<Job>,
    cancel: Option<Arc<AtomicBool>>,
    pending: Option<Work>,
    working: bool,
}

#[derive(Clone, Default)]
pub struct Jobs(Arc<Mutex<Queue>>);

impl Jobs {
    pub fn start(&self, root: PathBuf, db: Connection, lock: File) -> Job {
        self.queue(root, db, lock, false)
    }

    pub fn rebuild(&self, root: PathBuf, db: Connection, lock: File) -> Job {
        self.queue(root, db, lock, true)
    }

    fn queue(&self, root: PathBuf, db: Connection, lock: File, rebuilding: bool) -> Job {
        let job = Job {
            id: Uuid::new_v4().to_string(),
            status: Status::Queued,
            rebuilding,
            files_found: 0,
            unreadable_entries: 0,
        };
        let mut queue = self.0.lock().unwrap();
        if let Some(previous) = &queue.cancel {
            previous.store(true, Ordering::Relaxed);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        queue.pending = Some(Work {
            id: job.id.clone(),
            root,
            db,
            lock,
            rebuilding,
            cancelled: cancelled.clone(),
        });
        queue.cancel = Some(cancelled);
        queue.latest = Some(job.clone());
        if !queue.working {
            queue.working = true;
            let jobs = self.clone();
            thread::spawn(move || jobs.work());
        }
        job
    }

    pub fn get(&self, id: &str) -> Option<Job> {
        self.0
            .lock()
            .unwrap()
            .latest
            .as_ref()
            .filter(|job| job.id == id)
            .cloned()
    }

    pub fn cancel(&self, id: &str) -> Option<Job> {
        let mut queue = self.0.lock().unwrap();
        if queue.latest.as_ref().is_some_and(|job| {
            job.id == id && matches!(job.status, Status::Queued | Status::Running)
        }) {
            if let Some(cancel) = &queue.cancel {
                cancel.store(true, Ordering::Relaxed);
            }
            if let Some(job) = &mut queue.latest {
                job.status = Status::Cancelled;
            }
        }
        queue.latest.as_ref().filter(|job| job.id == id).cloned()
    }

    fn work(&self) {
        loop {
            let work = {
                let mut queue = self.0.lock().unwrap();
                let Some(work) = queue.pending.take() else {
                    queue.working = false;
                    return;
                };
                work
            };
            self.scan(work);
        }
    }

    fn update(&self, id: &str, status: Status, files: u64, unreadable: u64) {
        let mut queue = self.0.lock().unwrap();
        if let Some(job) = &mut queue.latest {
            if job.id == id && job.status != Status::Cancelled {
                job.status = status;
                job.files_found = files;
                job.unreadable_entries = unreadable;
            }
        }
    }

    fn scan(&self, mut work: Work) {
        let cancelled = || work.cancelled.load(Ordering::Relaxed);
        if cancelled() {
            return;
        }
        self.update(&work.id, Status::Running, 0, 0);
        let result = work
            .lock
            .lock()
            .map_err(crate::error::Error::from)
            .and_then(|()| {
                if cancelled() {
                    return Ok(false);
                }
                crate::importer::recover(&mut work.db, &work.root)?;
                let scanned =
                    crate::library::reconcile(&mut work.db, &work.root, cancelled, |progress| {
                        if !work.rebuilding {
                            self.update(
                                &work.id,
                                Status::Running,
                                progress.files,
                                progress.warnings,
                            );
                        }
                    })?;
                if scanned && work.rebuilding {
                    crate::rebuild::search_index(&mut work.db, &work.root, cancelled, |indexed| {
                        self.update(&work.id, Status::Running, indexed, 0);
                    })
                } else {
                    Ok(scanned)
                }
            });
        let status = match result {
            Ok(true) => Status::Completed,
            Ok(false) => Status::Cancelled,
            Err(_) => Status::Failed,
        };
        if let Some(job) = self.get(&work.id) {
            self.update(&work.id, status, job.files_found, job.unreadable_entries);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Repository;
    use std::fs;
    use std::{
        os::unix::fs::symlink,
        time::{Duration, Instant},
    };
    use tempfile::tempdir;

    #[test]
    fn cancelled_work_cannot_replace_its_terminal_status() {
        let jobs = Jobs(Arc::new(Mutex::new(Queue {
            working: true,
            ..Queue::default()
        })));
        let folder = tempdir().unwrap();
        let root = tempdir().unwrap();
        let mut repo = Repository::open(folder.path()).unwrap();
        let vault = repo.select(root.path(), false).unwrap();
        let job = jobs.start(
            vault.path,
            repo.library(&vault.id).unwrap(),
            repo.work_lock(&vault.id).unwrap(),
        );
        assert!(jobs.cancel(&job.id).unwrap().status == Status::Cancelled);
        jobs.update(&job.id, Status::Completed, 42, 0);
        let current = jobs.get(&job.id).unwrap();
        assert!(current.status == Status::Cancelled);
        assert_eq!(current.files_found, 0);
    }

    #[test]
    fn scans_markdown_without_following_hidden_directories_or_symlinks() {
        let folder = tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("nested")).unwrap();
        fs::create_dir(root.join(".hidden")).unwrap();
        fs::write(root.join("nested/visible.MARKDOWN"), "").unwrap();
        fs::write(root.join(".hidden/ignored.md"), "").unwrap();
        symlink(root.join("nested/visible.MARKDOWN"), root.join("linked.md")).unwrap();

        let jobs = Jobs::default();
        let storage = tempdir().unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(root, false).unwrap();
        let job = jobs.start(
            vault.path,
            repo.library(&vault.id).unwrap(),
            repo.work_lock(&vault.id).unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let current = jobs.get(&job.id).unwrap();
            if current.status == Status::Completed {
                assert_eq!(current.files_found, 1);
                break;
            }
            assert!(Instant::now() < deadline, "folder scan did not complete");
            thread::sleep(Duration::from_millis(5));
        }
    }
}
