//! Background imports and rescans, one at a time.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::Db;
use crate::library::artwork::ArtworkStore;
use crate::library::import::{self, Context, Job, Progress};
use crate::library::queries;
use crate::settings::{AutoScan, SettingsStore};
use crate::{library_changed, App, LibraryChange};

const PERIODIC_SCAN: Duration = Duration::from_secs(15 * 60);

pub struct Jobs {
    db: Arc<Db>,
    queue: Sender<Job>,
    cancel: Arc<AtomicBool>,
    waiting: Arc<AtomicUsize>,
    progress: Arc<Mutex<Option<Progress>>>,
}

impl Jobs {
    pub fn start(
        app: AppHandle,
        db: Arc<Db>,
        artwork: ArtworkStore,
        settings: Arc<SettingsStore>,
    ) -> Self {
        let (queue, jobs) = mpsc::channel::<Job>();
        let cancel = Arc::new(AtomicBool::new(false));
        let waiting = Arc::new(AtomicUsize::new(0));
        let progress = Arc::new(Mutex::new(None));

        let worker = (db.clone(), cancel.clone(), waiting.clone(), progress.clone());
        std::thread::Builder::new()
            .name("import".into())
            .spawn(move || {
                let (db, cancel, waiting, progress) = worker;
                let mut last_scan = Instant::now();
                loop {
                    let job = match jobs.recv_timeout(Duration::from_secs(60)) {
                        Ok(job) => {
                            waiting.fetch_sub(1, Ordering::AcqRel);
                            job
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            let due = settings.get().auto_scan == AutoScan::Periodic
                                && last_scan.elapsed() > PERIODIC_SCAN;
                            if !due {
                                continue;
                            }
                            Job::Rescan { requested: false }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                    // Reviewed imports report their progress themselves.
                    let job = match job {
                        Job::Task(task) => {
                            task();
                            continue;
                        }
                        job => job,
                    };
                    let requested = match &job {
                        Job::Rescan { requested } => {
                            last_scan = Instant::now();
                            *requested
                        }
                        _ => true,
                    };
                    cancel.store(false, Ordering::Release);
                    let context = Context {
                        db: db.clone(),
                        artwork: artwork.clone(),
                        settings: settings.get(),
                    };
                    let announced = AtomicUsize::new(0);
                    let mut summary = import::run(&context, job, &cancel, &|update| {
                        // Let songs show up while a large import is still running.
                        if update.added >= announced.load(Ordering::Relaxed) + 500 {
                            announced.store(update.added, Ordering::Relaxed);
                            library_changed(&app, LibraryChange::TRACKS);
                        }
                        *progress.lock() = Some(update.clone());
                        let _ = app.emit("import-progress", update);
                    });
                    *progress.lock() = None;
                    log::info!(
                        "import done: {} added, {} updated, {} duplicates, {} failed",
                        summary.added,
                        summary.updated,
                        summary.duplicate_count,
                        summary.failed_count
                    );
                    library_changed(&app, LibraryChange::TRACKS);
                    if let Some(state) = app.try_state::<App>() {
                        if summary.changed_library() {
                            state.player.refresh();
                            state.imports.match_saved();
                        }
                        // Files that fail in every automatic rescan are not news.
                        if summary.added > 0 || requested {
                            let (name, source) = match summary.rescan {
                                true => ("New in your music folders".to_string(), "rescan"),
                                false => (summary.name.clone(), "folder"),
                            };
                            match state.imports.record(&summary, &name, source) {
                                Ok(id) => summary.batch_id = id,
                                Err(error) => log::error!("import history: {error}"),
                            }
                        }
                    }
                    let _ = app.emit("import-finished", summary);
                }
            })
            .expect("the import thread could not be started");
        Self { db, queue, cancel, waiting, progress }
    }

    pub fn add(&self, job: Job) {
        self.waiting.fetch_add(1, Ordering::AcqRel);
        let _ = self.queue.send(job);
    }

    /// Queues a rescan unless the library is empty or a job is already waiting.
    pub fn rescan_if_useful(&self) {
        let conn = self.db.lock();
        let empty = queries::stats(&conn).map(|s| s.tracks == 0).unwrap_or(true)
            && import::music_folders(&conn).map(|f| f.is_empty()).unwrap_or(true);
        drop(conn);
        if !empty && self.waiting.load(Ordering::Acquire) == 0 {
            self.add(Job::Rescan { requested: false });
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn progress(&self) -> Option<Progress> {
        self.progress.lock().clone()
    }
}
