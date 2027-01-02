//! Run the exit cleanup **exactly once per process**, and make every later
//! caller **wait for it** within a time budget.
//!
//! A tray-resident app has more than one way into its cleanup: the tray's
//! "Quit" (which waits for the cleanup before exiting) and the exit event of
//! the event loop, which also fires on OS sign-out and shutdown, with the
//! process ending as soon as the handler returns. A console host has the same
//! shape with Ctrl-C and closing the console window. When two of them overlap,
//! the cleanup must not run twice, **and** the second caller must not return
//! early, or the process ends in the middle of the first one's work.
//!
//! # Budget
//!
//! Every wait is bounded, because an OS exit path that blocks for long gets the
//! process killed. The first call fixes the cleanup's deadline (`now + budget`)
//! and passes it to the work, so that waits inside the work can stop at the
//! same point. A later call waits until `min(that deadline, now + its budget)`.
//!
//! The work runs on **its own thread** and callers wait on a condition
//! variable, so they get back in time even if the work ignores the deadline and
//! hangs. Only if that thread cannot be started does the work run on the first
//! caller's thread instead: running the cleanup late is preferred to skipping
//! it, and then only the work itself can honor the deadline.
//!
//! A call that gets back without a result reports
//! [`ExitCleanupOutcome::TimedOut`]. The outcome is what the call **saw when it
//! returned**, not whether the deadline was kept: work that finished a little
//! late, but before the waiting call looked, is `Finished`, because nothing was
//! cut off. Compare the time inside `work` if being late matters to you.
//! [`ExitCleanupReport`] also says what a call actually did, so that only the
//! caller that ran the work logs its result. Nothing is logged here, and what
//! to clean up is entirely up to `work`. Only `std` is used.

#![forbid(unsafe_code)]

use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Longer budgets are cut to this, so that `now + budget` cannot overflow.
const MAX_BUDGET: Duration = Duration::from_secs(100 * 365 * 24 * 60 * 60);

type Job = Box<dyn FnOnce() + Send + 'static>;

fn spawn_thread(job: Job) -> io::Result<()> {
    std::thread::Builder::new()
        .name("exit-cleanup".into())
        .spawn(job)
        .map(drop)
}

/// How the **work** of the cleanup turned out, as seen by one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitCleanupOutcome<R> {
    /// The cleanup finished (whether this call started it or waited for an
    /// earlier one), with the value the work returned. It may have finished
    /// after the deadline, if that was before this call returned.
    Finished(R),
    /// The wait ended and there was no result yet. The work may still be
    /// running. Log this differently from a normal finish.
    TimedOut,
}

/// What a call to [`ExitCleanupOnce::run_or_wait`] **actually did**.
///
/// Only [`Self::RanWork`] should log the result as its own cleanup. `T` marks
/// where a call came from (tray, OS exit, ...); later calls get the first
/// call's mark back so they can name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitCleanupReport<R, T> {
    /// This was the first call and it started the work. `TimedOut` means this
    /// call's budget (the cleanup's deadline) ran out.
    RanWork(ExitCleanupOutcome<R>),
    /// The earlier work had finished, or finished while this call waited.
    ReceivedPrior { origin: T, result: R },
    /// The earlier call's deadline came (or had already passed) without a
    /// result. This call's own budget was not what cut the wait.
    PriorExpired { origin: T },
    /// This call's budget was shorter than what was left until the earlier
    /// deadline, and it ran out. The earlier work goes on.
    OwnBudgetExpired { origin: T },
}

impl<R: Clone, T> ExitCleanupReport<R, T> {
    /// The result of the work, regardless of who ran it.
    pub fn outcome(&self) -> ExitCleanupOutcome<R> {
        match self {
            Self::RanWork(outcome) => outcome.clone(),
            Self::ReceivedPrior { result, .. } => ExitCleanupOutcome::Finished(result.clone()),
            Self::PriorExpired { .. } | Self::OwnBudgetExpired { .. } => {
                ExitCleanupOutcome::TimedOut
            }
        }
    }
}

enum Phase<R, T> {
    NotStarted,
    Running { deadline: Instant, origin: T },
    Finished { result: R, origin: T },
}

struct Inner<R, T> {
    phase: Mutex<Phase<R, T>>,
    finished: Condvar,
    /// Callers that reached the wait, so that tests need not sleep.
    #[cfg(test)]
    waiters: std::sync::atomic::AtomicUsize,
}

impl<R, T> Inner<R, T> {
    /// `phase` is only ever replaced by a single assignment, so a panic while
    /// it is locked leaves nothing half-written: poisoning is ignored.
    fn lock(&self) -> MutexGuard<'_, Phase<R, T>> {
        self.phase.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Runs the exit cleanup once and lets every other caller wait for it (see the
/// crate docs).
///
/// Keep one per process, e.g. as the app's managed state. `T` is the origin
/// mark of [`ExitCleanupReport`]; use `()` if you do not need it.
pub struct ExitCleanupOnce<R, T = ()> {
    inner: Arc<Inner<R, T>>,
}

impl<R, T> Default for ExitCleanupOnce<R, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R, T> ExitCleanupOnce<R, T> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                phase: Mutex::new(Phase::NotStarted),
                finished: Condvar::new(),
                #[cfg(test)]
                waiters: Default::default(),
            }),
        }
    }

    /// Whether the cleanup has started (or already finished).
    pub fn has_started(&self) -> bool {
        !matches!(*self.inner.lock(), Phase::NotStarted)
    }
}

impl<R: Clone + Send + 'static, T: Clone + Send + 'static> ExitCleanupOnce<R, T> {
    /// Starts `work` on its own thread if the cleanup has not started yet, and
    /// in either case waits for it **until a deadline** (see the crate docs).
    ///
    /// - `origin`: marks this call. The first call's mark is remembered.
    /// - `budget`: how long this call waits at most. For the first call it also
    ///   sets the `deadline` passed to `work`.
    /// - `work`: the cleanup. Only the first call's is run; later ones are
    ///   dropped unused. Anything it waits for should stop at `deadline`.
    ///
    /// If `work` panics no result is recorded, so callers get a timeout at
    /// their deadline and the exit is not blocked beyond it.
    pub fn run_or_wait<F>(&self, origin: T, budget: Duration, work: F) -> ExitCleanupReport<R, T>
    where
        F: FnOnce(Instant) -> R + Send + 'static,
    {
        self.run_or_wait_with(spawn_thread, origin, budget, work)
    }

    /// [`Self::run_or_wait`] with the way to start the thread as a parameter,
    /// so that tests can make it fail.
    fn run_or_wait_with<S, F>(
        &self,
        spawn: S,
        origin: T,
        budget: Duration,
        work: F,
    ) -> ExitCleanupReport<R, T>
    where
        S: FnOnce(Job) -> io::Result<()>,
        F: FnOnce(Instant) -> R + Send + 'static,
    {
        let own_limit = Instant::now() + budget.min(MAX_BUDGET);
        // Set when the thread could not be started.
        let mut unspawned: Option<Job> = None;
        let (wait_until, prior) = {
            let mut phase = self.inner.lock();
            match &*phase {
                Phase::Finished { result, origin } => {
                    return ExitCleanupReport::ReceivedPrior {
                        origin: origin.clone(),
                        result: result.clone(),
                    };
                }
                Phase::Running {
                    deadline,
                    origin: prior_origin,
                } => (
                    (*deadline).min(own_limit),
                    Some((*deadline, prior_origin.clone())),
                ),
                Phase::NotStarted => {
                    *phase = Phase::Running {
                        deadline: own_limit,
                        origin: origin.clone(),
                    };
                    let inner = Arc::clone(&self.inner);
                    let job: Job = Box::new(move || {
                        let result = work(own_limit);
                        *inner.lock() = Phase::Finished { result, origin };
                        inner.finished.notify_all();
                    });
                    // A failed spawn drops its closure, so the job is shared
                    // to be taken back.
                    let slot = Arc::new(Mutex::new(Some(job)));
                    let on_thread = Arc::clone(&slot);
                    let spawned = spawn(Box::new(move || {
                        if let Some(job) = take(&on_thread) {
                            job();
                        }
                    }));
                    if spawned.is_err() {
                        unspawned = take(&slot);
                    }
                    (own_limit, None)
                }
            }
        };
        if let Some(job) = unspawned {
            // Outside the lock, which the job takes. A panic is contained, as
            // it would be on the cleanup thread.
            let _ = catch_unwind(AssertUnwindSafe(job));
        }
        let outcome = self.wait_until(wait_until);
        match (prior, outcome) {
            (None, outcome) => ExitCleanupReport::RanWork(outcome),
            (Some((_, origin)), ExitCleanupOutcome::Finished(result)) => {
                ExitCleanupReport::ReceivedPrior { origin, result }
            }
            (Some((deadline, origin)), ExitCleanupOutcome::TimedOut) if own_limit < deadline => {
                ExitCleanupReport::OwnBudgetExpired { origin }
            }
            (Some((_, origin)), ExitCleanupOutcome::TimedOut) => {
                ExitCleanupReport::PriorExpired { origin }
            }
        }
    }

    fn wait_until(&self, until: Instant) -> ExitCleanupOutcome<R> {
        let mut phase = self.inner.lock();
        #[cfg(test)]
        self.inner
            .waiters
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        loop {
            // Before the clock: a finished cleanup is never reported as cut off.
            if let Phase::Finished { result, .. } = &*phase {
                return ExitCleanupOutcome::Finished(result.clone());
            }
            let now = Instant::now();
            if now >= until {
                return ExitCleanupOutcome::TimedOut;
            }
            phase = self
                .inner
                .finished
                .wait_timeout(phase, until - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

fn take(slot: &Mutex<Option<Job>>) -> Option<Job> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::mpsc;
    use std::sync::Barrier;

    /// A wait that a passing test never uses up.
    const LONG: Duration = Duration::from_secs(60);

    /// Returns once `n` calls have reached the wait (it holds the lock from
    /// there until it blocks, so a finish after this wakes them).
    fn wait_for_waiters<R, T>(once: &ExitCleanupOnce<R, T>, n: usize) {
        let give_up = Instant::now() + LONG;
        while once.inner.waiters.load(SeqCst) < n {
            assert!(Instant::now() < give_up, "the caller never started waiting");
            std::thread::yield_now();
        }
    }

    #[test]
    fn first_call_runs_the_work_and_waits_for_it() {
        let once = ExitCleanupOnce::new();
        assert!(!once.has_started());
        let outcome = once.run_or_wait((), LONG, |_deadline| 7).outcome();
        assert_eq!(outcome, ExitCleanupOutcome::Finished(7));
        assert!(once.has_started());
    }

    /// The contract of `Finished`: done before the call returns, even if late.
    /// The failed spawn makes it certain that the work ends after the deadline
    /// (a budget of zero) and before the wait.
    #[test]
    fn work_that_finished_late_but_before_the_return_is_finished() {
        let once = ExitCleanupOnce::new();
        let report = once.run_or_wait_with(
            |_job| Err(io::Error::other("no thread")),
            (),
            Duration::ZERO,
            |deadline| Instant::now() >= deadline,
        );
        assert_eq!(
            report,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(true))
        );
    }

    #[test]
    fn calls_after_completion_return_the_same_result_without_rerunning() {
        let runs = Arc::new(AtomicUsize::new(0));
        let once = ExitCleanupOnce::new();
        for _ in 0..3 {
            let runs = Arc::clone(&runs);
            let outcome = once
                .run_or_wait((), LONG, move |_| runs.fetch_add(1, SeqCst) + 1)
                .outcome();
            assert_eq!(outcome, ExitCleanupOutcome::Finished(1));
        }
        assert_eq!(runs.load(SeqCst), 1);
    }

    /// A call during the work does not return before the work does.
    #[test]
    fn a_second_call_during_the_work_waits_for_its_completion() {
        let once = Arc::new(ExitCleanupOnce::new());
        let runs = Arc::new(AtomicUsize::new(0));
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();

        let first = {
            let once = Arc::clone(&once);
            let runs = Arc::clone(&runs);
            std::thread::spawn(move || {
                once.run_or_wait((), LONG, move |_| {
                    runs.fetch_add(1, SeqCst);
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    "flushed"
                })
                .outcome()
            })
        };
        started_rx.recv().unwrap();

        let second = {
            let once = Arc::clone(&once);
            let runs = Arc::clone(&runs);
            std::thread::spawn(move || {
                once.run_or_wait((), LONG, move |_| {
                    runs.fetch_add(1, SeqCst);
                    "second work must not run"
                })
                .outcome()
            })
        };
        wait_for_waiters(&once, 2);
        assert!(!second.is_finished());

        release_tx.send(()).unwrap();
        assert_eq!(
            first.join().unwrap(),
            ExitCleanupOutcome::Finished("flushed")
        );
        assert_eq!(
            second.join().unwrap(),
            ExitCleanupOutcome::Finished("flushed")
        );
        assert_eq!(runs.load(SeqCst), 1);
    }

    #[test]
    fn simultaneous_calls_run_the_work_once() {
        let once = Arc::new(ExitCleanupOnce::new());
        let runs = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let once = Arc::clone(&once);
                let runs = Arc::clone(&runs);
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    once.run_or_wait((), LONG, move |_| {
                        runs.fetch_add(1, SeqCst);
                    })
                    .outcome()
                })
            })
            .collect();
        for handle in handles {
            assert_eq!(handle.join().unwrap(), ExitCleanupOutcome::Finished(()));
        }
        assert_eq!(runs.load(SeqCst), 1);
    }

    /// The work may finish after the timeout; later calls then get its result.
    #[test]
    fn the_budget_bounds_the_wait_and_is_reported_as_timed_out() {
        let once = ExitCleanupOnce::new();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel();
        let started = Instant::now();
        let outcome = once
            .run_or_wait((), Duration::from_millis(50), move |_| {
                release_rx.recv().unwrap();
                done_tx.send(()).unwrap();
                1
            })
            .outcome();
        assert_eq!(outcome, ExitCleanupOutcome::TimedOut);
        assert!(started.elapsed() < LONG);

        // Past the deadline, a call does not wait for the work.
        assert_eq!(
            once.run_or_wait((), LONG, |_| 2).outcome(),
            ExitCleanupOutcome::TimedOut
        );

        release_tx.send(()).unwrap();
        done_rx.recv().unwrap();
        // The result is recorded just after `done_tx` is sent, so poll for it.
        let give_up = Instant::now() + LONG;
        loop {
            match once.run_or_wait((), LONG, |_| 2).outcome() {
                ExitCleanupOutcome::Finished(value) => {
                    assert_eq!(value, 1);
                    break;
                }
                ExitCleanupOutcome::TimedOut => {
                    assert!(
                        Instant::now() < give_up,
                        "the work never recorded its result"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    #[test]
    fn a_later_caller_does_not_wait_beyond_its_own_budget() {
        let once = Arc::new(ExitCleanupOnce::new());
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let first = {
            let once = Arc::clone(&once);
            std::thread::spawn(move || {
                once.run_or_wait((), LONG, move |_| {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                })
            })
        };
        started_rx.recv().unwrap();
        let second = once.run_or_wait((), Duration::from_millis(50), |_| ());
        assert_eq!(second.outcome(), ExitCleanupOutcome::TimedOut);
        release_tx.send(()).unwrap();
        assert_eq!(
            first.join().unwrap().outcome(),
            ExitCleanupOutcome::Finished(())
        );
    }

    #[test]
    fn the_work_receives_the_first_callers_deadline() {
        let once = ExitCleanupOnce::new();
        let before = Instant::now();
        let outcome = once
            .run_or_wait((), LONG, move |deadline| deadline)
            .outcome();
        let ExitCleanupOutcome::Finished(deadline) = outcome else {
            panic!("expected Finished");
        };
        assert!(deadline >= before + LONG);
        assert!(deadline <= Instant::now() + LONG);
    }

    #[test]
    fn the_first_call_reports_that_it_ran_the_work() {
        let once: ExitCleanupOnce<u32, &'static str> = ExitCleanupOnce::new();
        assert_eq!(
            once.run_or_wait("tray", LONG, |_| 7),
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(7))
        );

        let once: ExitCleanupOnce<u32, &'static str> = ExitCleanupOnce::new();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let timed_out = once.run_or_wait("tray", Duration::from_millis(50), move |_| {
            release_rx.recv().ok();
            1
        });
        assert_eq!(
            timed_out,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::TimedOut)
        );
        drop(release_tx);
    }

    #[test]
    fn a_later_call_reports_the_prior_result_and_the_prior_origin() {
        let once: ExitCleanupOnce<u32, &'static str> = ExitCleanupOnce::new();
        assert_eq!(
            once.run_or_wait("tray", LONG, |_| 7),
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(7))
        );
        let later = once.run_or_wait("exit-event", Duration::from_millis(50), |_| 99);
        assert_eq!(
            later,
            ExitCleanupReport::ReceivedPrior {
                origin: "tray",
                result: 7
            }
        );
        assert_eq!(later.outcome(), ExitCleanupOutcome::Finished(7));
    }

    #[test]
    fn a_later_call_that_waits_then_receives_reports_the_prior_result() {
        let once: Arc<ExitCleanupOnce<u32, &'static str>> = Arc::new(ExitCleanupOnce::new());
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let first = {
            let once = Arc::clone(&once);
            std::thread::spawn(move || {
                once.run_or_wait("tray", LONG, move |_| {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    5
                })
            })
        };
        started_rx.recv().unwrap();
        let second = {
            let once = Arc::clone(&once);
            std::thread::spawn(move || once.run_or_wait("exit-event", LONG, |_| 0))
        };
        wait_for_waiters(&once, 2);
        release_tx.send(()).unwrap();
        assert_eq!(
            first.join().unwrap(),
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(5))
        );
        assert_eq!(
            second.join().unwrap(),
            ExitCleanupReport::ReceivedPrior {
                origin: "tray",
                result: 5
            }
        );
    }

    #[test]
    fn a_later_call_cut_by_its_own_budget_reports_it() {
        let once: Arc<ExitCleanupOnce<(), &'static str>> = Arc::new(ExitCleanupOnce::new());
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let first = {
            let once = Arc::clone(&once);
            std::thread::spawn(move || {
                once.run_or_wait("tray", LONG, move |_| {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                })
            })
        };
        started_rx.recv().unwrap();
        let second = once.run_or_wait("exit-event", Duration::from_millis(50), |_| ());
        assert_eq!(
            second,
            ExitCleanupReport::OwnBudgetExpired { origin: "tray" }
        );
        release_tx.send(()).unwrap();
        assert_eq!(
            first.join().unwrap(),
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(()))
        );
    }

    #[test]
    fn a_call_after_the_prior_deadline_reports_the_prior_expiry_not_its_own_budget() {
        let once: ExitCleanupOnce<(), &'static str> = ExitCleanupOnce::new();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let first = once.run_or_wait("tray", Duration::from_millis(50), move |_| {
            release_rx.recv().ok();
        });
        assert_eq!(
            first,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::TimedOut)
        );
        let started = Instant::now();
        let later = once.run_or_wait("exit-event", LONG, |_| ());
        assert_eq!(later, ExitCleanupReport::PriorExpired { origin: "tray" });
        // Its own budget was not waited out.
        assert!(started.elapsed() < LONG);
        assert_eq!(later.outcome(), ExitCleanupOutcome::TimedOut);
        drop(release_tx);
    }

    #[test]
    fn a_huge_budget_does_not_overflow() {
        let once: Arc<ExitCleanupOnce<u32>> = Arc::new(ExitCleanupOnce::new());
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (started_tx, started_rx) = mpsc::channel();
        let first = {
            let once = Arc::clone(&once);
            std::thread::spawn(move || {
                once.run_or_wait((), Duration::MAX, move |_| {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    3
                })
            })
        };
        started_rx.recv().unwrap();
        let later = once.run_or_wait((), Duration::ZERO, |_| 0);
        assert_eq!(later, ExitCleanupReport::OwnBudgetExpired { origin: () });
        release_tx.send(()).unwrap();
        assert_eq!(
            first.join().unwrap().outcome(),
            ExitCleanupOutcome::Finished(3)
        );
        assert_eq!(
            once.run_or_wait((), Duration::MAX, |_| 0).outcome(),
            ExitCleanupOutcome::Finished(3)
        );
    }

    #[test]
    fn a_panicking_work_times_out_for_every_caller() {
        let once: ExitCleanupOnce<u32, &'static str> = ExitCleanupOnce::new();
        let first = once.run_or_wait("tray", Duration::from_millis(50), |_| panic!("boom"));
        assert_eq!(
            first,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::TimedOut)
        );
        assert!(once.has_started());
        assert_eq!(
            once.run_or_wait("exit-event", LONG, |_| 2),
            ExitCleanupReport::PriorExpired { origin: "tray" }
        );
    }

    fn no_thread(job: Job) -> io::Result<()> {
        drop(job);
        Err(io::Error::other("no more threads"))
    }

    #[test]
    fn the_work_runs_on_the_caller_when_no_thread_can_be_started() {
        let once: ExitCleanupOnce<std::thread::ThreadId> = ExitCleanupOnce::new();
        let report = once.run_or_wait_with(no_thread, (), LONG, |_| std::thread::current().id());
        let caller = std::thread::current().id();
        assert_eq!(
            report,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::Finished(caller))
        );
        assert_eq!(
            once.run_or_wait((), LONG, |_| std::thread::current().id()),
            ExitCleanupReport::ReceivedPrior {
                origin: (),
                result: caller
            }
        );
    }

    #[test]
    fn a_panic_of_the_work_run_on_the_caller_is_contained() {
        let once: ExitCleanupOnce<u32> = ExitCleanupOnce::new();
        let report =
            once.run_or_wait_with(no_thread, (), Duration::from_millis(50), |_| panic!("boom"));
        assert_eq!(
            report,
            ExitCleanupReport::RanWork(ExitCleanupOutcome::TimedOut)
        );
    }
}
