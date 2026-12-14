use std::{
    fs::{self, ReadDir},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};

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
    files_found: u64,
    unreadable_entries: u64,
}

struct Work {
    id: String,
    root: PathBuf,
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
    pub fn start(&self, root: PathBuf) -> Job {
        let job = Job {
            id: Uuid::new_v4().to_string(),
            status: Status::Queued,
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

    fn scan(&self, work: Work) {
        if work.cancelled.load(Ordering::Relaxed) {
            return;
        }
        self.update(&work.id, Status::Running, 0, 0);
        let Ok(root) = fs::read_dir(&work.root) else {
            self.update(&work.id, Status::Failed, 0, 0);
            return;
        };
        let mut directories: Vec<ReadDir> = vec![root];
        let mut files = 0;
        let mut unreadable = 0;
        let mut visited = 0_u64;

        while let Some(folder) = directories.last_mut() {
            if work.cancelled.load(Ordering::Relaxed) {
                return;
            }
            match folder.next() {
                Some(Ok(entry)) if !entry.file_name().to_string_lossy().starts_with('.') => {
                    match entry.file_type() {
                        Ok(kind) if kind.is_dir() => match fs::read_dir(entry.path()) {
                            Ok(nested) => directories.push(nested),
                            Err(_) => unreadable += 1,
                        },
                        Ok(kind) if kind.is_file() && is_markdown(&entry.path()) => files += 1,
                        Err(_) => unreadable += 1,
                        _ => {}
                    }
                }
                Some(Err(_)) => unreadable += 1,
                Some(Ok(_)) => {}
                None => {
                    directories.pop();
                }
            }
            visited += 1;
            if visited.is_multiple_of(128) {
                self.update(&work.id, Status::Running, files, unreadable);
            }
        }
        self.update(&work.id, Status::Completed, files, unreadable);
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let job = jobs.start(PathBuf::from("unused"));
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
        let job = jobs.start(root.to_owned());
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
