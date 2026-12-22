//! Threads for background module methods.

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

type Job = Box<dyn FnOnce() + Send>;

const THREADS: usize = 4;

/// A small fixed set of threads, started on first use. They exit once this is
/// dropped and their current job is done.
#[derive(Debug, Default)]
pub(crate) struct Workers {
    jobs: Option<mpsc::Sender<Job>>,
}

impl Workers {
    pub fn run(&mut self, job: impl FnOnce() + Send + 'static) {
        let jobs = self.jobs.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel::<Job>();
            let receiver = Arc::new(Mutex::new(receiver));
            for i in 0..THREADS {
                let receiver = Arc::clone(&receiver);
                thread::Builder::new()
                    .name(format!("ferrous-worker-{i}"))
                    .spawn(move || {
                        loop {
                            // The lock is released before the job runs.
                            let job =
                                receiver.lock().unwrap_or_else(PoisonError::into_inner).recv();
                            match job {
                                Ok(job) => job(),
                                Err(_) => break,
                            }
                        }
                    })
                    .expect("the system can start a thread");
            }
            sender
        });
        jobs.send(Box::new(job)).expect("workers outlive the sender");
    }
}
