//! The quit gate: decisions only, no Tauri.
//!
//! # Serialising the consent with the start of new work
//!
//! The confirmation may be worded for an idle app ("Quit?"). If new work (from
//! a LAN request, an automatic start, ...) begins between reading the state and
//! shutting down, quitting would silently stop work the user was never asked
//! about. [`QuitGate`]'s lock only guards the phase of the confirmation, so the
//! side that accepts new work takes part through [`QuitAdmission`]: it raises a
//! "quit is being confirmed" mark and reads whether it is busy in one step,
//! under the lock that accepts work, and refuses new work with an explicit
//! error while the mark is up. Whichever comes first, nothing is stopped
//! silently: work accepted first makes the app busy (ask again), and work that
//! comes second is refused.
//!
//! That mark is temporary. The shutdown itself, which also runs on OS sign-out
//! while a dialog may still be open, should set a separate mark that nothing
//! clears, so that a late answer cannot let new work in again.
//!
//! All raising and lowering of the temporary mark happens in
//! [`QuitGate::answer`]:
//!
//! | answer | `begin_quit_confirm` | result | temporary mark |
//! |---|---|---|---|
//! | cancel | not called | `Cancelled` | not raised |
//! | not confirming (late answer) | not called | `Ignored` | untouched |
//! | consent to the idle wording, busy when marked | called | `AskAgain` | **lowered** |
//! | any other consent | called | `Proceed` | stays up |

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How far "Quit" has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitPhase {
    /// Nothing going on.
    Idle,
    /// A confirmation dialog is open.
    Confirming,
    /// Confirmed; shutting down. There is no way back.
    Quitting,
}

/// What to do when "Quit" is chosen ([`decide_request`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitRequestDecision {
    /// Open the confirmation dialog.
    ShowPrompt,
    /// A dialog is already open: do not open a second one.
    AlreadyConfirming,
    /// Already shutting down: do nothing.
    AlreadyQuitting,
}

/// What to do with the dialog's answer ([`decide_answer`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitAnswerDecision {
    /// Shut down.
    Proceed,
    /// Cancelled: back to normal.
    Cancelled,
    /// The wording was for an idle app but it is busy now: ask again with the
    /// busy wording instead of stopping the work silently.
    AskAgain,
    /// An answer while nothing is being confirmed (should not happen): ignore.
    Ignored,
}

/// The decision for "Quit" (pure).
pub fn decide_request(phase: QuitPhase) -> (QuitPhase, QuitRequestDecision) {
    match phase {
        QuitPhase::Idle => (QuitPhase::Confirming, QuitRequestDecision::ShowPrompt),
        QuitPhase::Confirming => (
            QuitPhase::Confirming,
            QuitRequestDecision::AlreadyConfirming,
        ),
        QuitPhase::Quitting => (QuitPhase::Quitting, QuitRequestDecision::AlreadyQuitting),
    }
}

/// The decision for the dialog's answer (pure).
///
/// - `prompted_busy`: whether the app was busy when the wording was chosen.
/// - `now_busy`: whether it is busy now. [`QuitGate::answer`] passes what
///   [`QuitAdmission::begin_quit_confirm`] returned.
///
/// Consent to the idle wording while the app has become busy gives
/// [`QuitAnswerDecision::AskAgain`]. The reverse proceeds: there is only less
/// to stop than the user agreed to.
pub fn decide_answer(
    phase: QuitPhase,
    confirmed: bool,
    prompted_busy: bool,
    now_busy: bool,
) -> (QuitPhase, QuitAnswerDecision) {
    match phase {
        QuitPhase::Confirming if !confirmed => (QuitPhase::Idle, QuitAnswerDecision::Cancelled),
        QuitPhase::Confirming if !prompted_busy && now_busy => {
            (QuitPhase::Confirming, QuitAnswerDecision::AskAgain)
        }
        QuitPhase::Confirming => (QuitPhase::Quitting, QuitAnswerDecision::Proceed),
        other => (other, QuitAnswerDecision::Ignored),
    }
}

/// How the side that accepts new work takes part in quitting (see the module
/// documentation). The app implements this so that "raise the mark that quit
/// is being confirmed, and read whether I am busy" happens under the same lock
/// that accepts new work. Only [`QuitGate::answer`] calls it.
pub trait QuitAdmission {
    /// Raises the temporary mark and returns whether there is ongoing work to
    /// stop (or work already accepted), both under the lock that accepts work.
    /// While the mark is up, new work is refused with an explicit error.
    /// Idempotent.
    fn begin_quit_confirm(&self) -> bool;
    /// Lowers the temporary mark **only**. A mark the shutdown itself has set
    /// stays. Idempotent.
    ///
    /// Also called when either method panicked, so that a mark raised before
    /// the panic does not refuse new work for good. It must therefore work on a
    /// lock that a panic has poisoned (`PoisonError::into_inner`); a panic in
    /// that call is swallowed and the mark may stay up.
    fn cancel_quit_confirm(&self);
}

/// Holds the [`QuitPhase`] as one piece of managed state. Deciding and updating
/// happen under one lock, so a tray menu and a dialog answer on different
/// threads cannot open two dialogs or shut down twice.
#[derive(Debug)]
pub struct QuitGate(Mutex<QuitPhase>);

impl Default for QuitGate {
    fn default() -> Self {
        Self::new()
    }
}

impl QuitGate {
    pub fn new() -> Self {
        Self(Mutex::new(QuitPhase::Idle))
    }

    /// "Quit" was chosen.
    pub fn request(&self) -> QuitRequestDecision {
        self.transition(decide_request)
    }

    /// The confirmation dialog was answered.
    ///
    /// Only for a consent while confirming,
    /// [`QuitAdmission::begin_quit_confirm`] is called **once** and its result
    /// goes into [`decide_answer`]. On [`QuitAnswerDecision::AskAgain`],
    /// [`QuitAdmission::cancel_quit_confirm`] is called under the same lock.
    ///
    /// Lock order is this gate, then whatever `admission` locks: `admission`
    /// must not call back into the gate. If it panics, the temporary mark is
    /// lowered ([`QuitAdmission::cancel_quit_confirm`]) and the gate goes back
    /// to [`QuitPhase::Idle`], so that "Quit" can be chosen again; the panic then
    /// goes on to the caller.
    pub fn answer(
        &self,
        confirmed: bool,
        prompted_busy: bool,
        admission: &dyn QuitAdmission,
    ) -> QuitAnswerDecision {
        self.transition(|phase| {
            if !(confirmed && phase == QuitPhase::Confirming) {
                // Cancel or late answer: no mark. `now_busy` is not used here.
                return decide_answer(phase, confirmed, prompted_busy, false);
            }
            let asked = catch_unwind(AssertUnwindSafe(|| {
                let now_busy = admission.begin_quit_confirm();
                let (next, decision) = decide_answer(phase, confirmed, prompted_busy, now_busy);
                if decision == QuitAnswerDecision::AskAgain {
                    admission.cancel_quit_confirm();
                }
                (next, decision)
            }));
            asked.unwrap_or_else(|panic| {
                // The mark may be up already.
                let _ = catch_unwind(AssertUnwindSafe(|| admission.cancel_quit_confirm()));
                resume_unwind(panic)
            })
        })
    }

    /// The current phase.
    pub fn phase(&self) -> QuitPhase {
        *self.lock()
    }

    fn transition<D>(&self, decide: impl FnOnce(QuitPhase) -> (QuitPhase, D)) -> D {
        let mut phase = self.lock();
        // Left at `Idle` if `decide` panics: staying in `Confirming` with no
        // dialog open would make the app impossible to quit.
        let current = std::mem::replace(&mut *phase, QuitPhase::Idle);
        let (next, decision) = decide(current);
        *phase = next;
        decision
    }

    /// The value is a `Copy` enum, so a poisoned lock holds nothing broken.
    fn lock(&self) -> MutexGuard<'_, QuitPhase> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::SeqCst;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Barrier;

    #[test]
    fn request_table() {
        assert_eq!(
            decide_request(QuitPhase::Idle),
            (QuitPhase::Confirming, QuitRequestDecision::ShowPrompt)
        );
        assert_eq!(
            decide_request(QuitPhase::Confirming),
            (
                QuitPhase::Confirming,
                QuitRequestDecision::AlreadyConfirming
            )
        );
        assert_eq!(
            decide_request(QuitPhase::Quitting),
            (QuitPhase::Quitting, QuitRequestDecision::AlreadyQuitting)
        );
    }

    /// Every combination while confirming, and answers in the other phases.
    #[test]
    fn answer_table() {
        use QuitAnswerDecision::*;
        use QuitPhase::*;
        let cases = [
            // (confirmed, prompted_busy, now_busy) -> (next, decision)
            ((false, false, false), (Idle, Cancelled)),
            ((false, false, true), (Idle, Cancelled)),
            ((false, true, false), (Idle, Cancelled)),
            ((false, true, true), (Idle, Cancelled)),
            ((true, false, false), (Quitting, Proceed)),
            // Consent to the idle wording, busy by now: ask again.
            ((true, false, true), (Confirming, AskAgain)),
            // Consent to the busy wording, idle by now: proceed.
            ((true, true, false), (Quitting, Proceed)),
            ((true, true, true), (Quitting, Proceed)),
        ];
        for ((confirmed, prompted, now), expected) in cases {
            assert_eq!(
                decide_answer(Confirming, confirmed, prompted, now),
                expected,
                "confirmed={confirmed} prompted_busy={prompted} now_busy={now}"
            );
        }
        for phase in [Idle, Quitting] {
            for confirmed in [false, true] {
                assert_eq!(
                    decide_answer(phase, confirmed, false, true),
                    (phase, Ignored),
                    "{phase:?} confirmed={confirmed}"
                );
            }
        }
    }

    /// Records the mark. `busy` is what `begin_quit_confirm` returns.
    #[derive(Default)]
    struct FakeAdmission {
        busy: AtomicBool,
        raised: AtomicBool,
        begins: AtomicUsize,
        cancels: AtomicUsize,
    }

    impl FakeAdmission {
        fn new(busy: bool) -> Self {
            let fake = Self::default();
            fake.busy.store(busy, SeqCst);
            fake
        }
        fn raised(&self) -> bool {
            self.raised.load(SeqCst)
        }
        fn begins(&self) -> usize {
            self.begins.load(SeqCst)
        }
        fn cancels(&self) -> usize {
            self.cancels.load(SeqCst)
        }
    }

    impl QuitAdmission for FakeAdmission {
        fn begin_quit_confirm(&self) -> bool {
            self.begins.fetch_add(1, SeqCst);
            self.raised.store(true, SeqCst);
            self.busy.load(SeqCst)
        }
        fn cancel_quit_confirm(&self) {
            self.cancels.fetch_add(1, SeqCst);
            self.raised.store(false, SeqCst);
        }
    }

    /// A second "Quit" while confirming is ignored, cancel goes back, and
    /// nothing shuts down twice.
    #[test]
    fn gate_sequence() {
        let gate = QuitGate::new();
        let admission = FakeAdmission::new(true);
        assert_eq!(gate.request(), QuitRequestDecision::ShowPrompt);
        assert_eq!(gate.request(), QuitRequestDecision::AlreadyConfirming);
        assert_eq!(
            gate.answer(false, true, &admission),
            QuitAnswerDecision::Cancelled
        );
        assert_eq!(gate.phase(), QuitPhase::Idle);

        assert_eq!(gate.request(), QuitRequestDecision::ShowPrompt);
        assert_eq!(
            gate.answer(true, false, &admission),
            QuitAnswerDecision::AskAgain
        );
        assert_eq!(gate.phase(), QuitPhase::Confirming);
        assert_eq!(
            gate.answer(true, true, &admission),
            QuitAnswerDecision::Proceed
        );
        assert_eq!(gate.phase(), QuitPhase::Quitting);
        assert_eq!(gate.request(), QuitRequestDecision::AlreadyQuitting);
        // A late answer while quitting changes nothing.
        assert_eq!(
            gate.answer(false, false, &admission),
            QuitAnswerDecision::Ignored
        );
        assert_eq!(gate.phase(), QuitPhase::Quitting);
    }

    /// Every path of the table in the module documentation.
    #[test]
    fn admission_is_raised_and_lowered_on_every_path() {
        // Cancel: no mark.
        let gate = QuitGate::new();
        let admission = FakeAdmission::new(false);
        gate.request();
        assert_eq!(
            gate.answer(false, false, &admission),
            QuitAnswerDecision::Cancelled
        );
        assert_eq!((admission.begins(), admission.raised()), (0, false));

        // Idle wording, busy when marked: raised and lowered in one decision.
        let gate = QuitGate::new();
        let admission = FakeAdmission::new(true);
        gate.request();
        assert_eq!(
            gate.answer(true, false, &admission),
            QuitAnswerDecision::AskAgain
        );
        assert_eq!((admission.begins(), admission.cancels()), (1, 1));
        assert!(!admission.raised(), "the mark is down after AskAgain");
        assert_eq!(
            gate.answer(false, true, &admission),
            QuitAnswerDecision::Cancelled
        );
        assert_eq!(admission.begins(), 1, "cancel does not raise it again");
        assert!(!admission.raised());

        // "Quit" again and consent to the busy wording: the mark stays.
        assert_eq!(gate.request(), QuitRequestDecision::ShowPrompt);
        assert_eq!(
            gate.answer(true, true, &admission),
            QuitAnswerDecision::Proceed
        );
        assert!(admission.raised(), "not lowered once quitting");
        assert_eq!(admission.cancels(), 1);

        // Idle wording, still idle: proceed with the mark up.
        let gate = QuitGate::new();
        let admission = FakeAdmission::new(false);
        gate.request();
        assert_eq!(
            gate.answer(true, false, &admission),
            QuitAnswerDecision::Proceed
        );
        assert!(admission.raised());
        assert_eq!(admission.cancels(), 0);

        // A late consent after quitting: untouched.
        assert_eq!(
            gate.answer(true, false, &admission),
            QuitAnswerDecision::Ignored
        );
        assert_eq!((admission.begins(), admission.cancels()), (1, 0));

        // A consent while idle: untouched.
        let gate = QuitGate::new();
        let admission = FakeAdmission::new(true);
        assert_eq!(
            gate.answer(true, false, &admission),
            QuitAnswerDecision::Ignored
        );
        assert_eq!((admission.begins(), admission.raised()), (0, false));
    }

    /// Concurrent requests open one dialog.
    #[test]
    fn concurrent_requests_show_one_prompt() {
        let gate = QuitGate::new();
        let barrier = Barrier::new(16);
        let shown = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..16)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        gate.request()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(|d| *d == QuitRequestDecision::ShowPrompt)
                .count()
        });
        assert_eq!(shown, 1);
    }

    struct PanickingAdmission;

    impl QuitAdmission for PanickingAdmission {
        fn begin_quit_confirm(&self) -> bool {
            panic!("the app's own lock is poisoned")
        }
        fn cancel_quit_confirm(&self) {}
    }

    /// A panic in the app's admission must not leave "Quit" dead.
    #[test]
    fn a_panicking_admission_leaves_the_gate_usable() {
        let gate = QuitGate::new();
        gate.request();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gate.answer(true, false, &PanickingAdmission)
        }));
        assert!(result.is_err());
        assert_eq!(gate.phase(), QuitPhase::Idle);
        assert_eq!(gate.request(), QuitRequestDecision::ShowPrompt);
    }

    /// Panics after raising the mark, or on the first try to lower it. Like a
    /// real app's, the marks live in a mutex that the panic poisons.
    struct PanicsWithMarkUp {
        /// (temporary mark, the shutdown's own mark)
        marks: Mutex<(bool, bool)>,
        in_cancel: AtomicBool,
    }

    impl QuitAdmission for PanicsWithMarkUp {
        fn begin_quit_confirm(&self) -> bool {
            let mut marks = self.marks.lock().unwrap_or_else(PoisonError::into_inner);
            marks.0 = true;
            assert!(self.in_cancel.load(SeqCst), "begin panics");
            true
        }
        fn cancel_quit_confirm(&self) {
            let mut marks = self.marks.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(!self.in_cancel.swap(false, SeqCst), "cancel panics once");
            marks.0 = false;
        }
    }

    /// New work must not stay refused after a panic with the mark up, and the
    /// shutdown's own mark is not touched.
    #[test]
    fn a_panic_with_the_mark_up_lowers_it() {
        for in_cancel in [false, true] {
            for shutting_down in [false, true] {
                let admission = PanicsWithMarkUp {
                    marks: Mutex::new((false, shutting_down)),
                    in_cancel: AtomicBool::new(in_cancel),
                };
                let gate = QuitGate::new();
                gate.request();
                let result = catch_unwind(AssertUnwindSafe(|| {
                    // Idle wording while busy: `AskAgain`, which calls cancel.
                    gate.answer(true, false, &admission)
                }));
                assert!(result.is_err(), "in_cancel={in_cancel}");
                let marks = *admission
                    .marks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                assert_eq!(marks, (false, shutting_down), "in_cancel={in_cancel}");
                // Quit, then cancel: still accepting work.
                assert_eq!(gate.request(), QuitRequestDecision::ShowPrompt);
                assert_eq!(
                    gate.answer(false, false, &admission),
                    QuitAnswerDecision::Cancelled
                );
            }
        }
    }
}
