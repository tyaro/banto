//! The windows the plugin built: label -> panel id. Pure (std only), so the
//! order `open` relies on (Issue #1122) is tested without Tauri.
//!
//! Only tracked windows are focused, remembered, announced
//! (`banto://panel-closed`) and closed with the main window; a window of the
//! app that merely shares the prefix is not ours.
//!
//! A window is tracked as [`Stage::Preparing`] from its build until its
//! `on_window_created` hook and first navigation are through, then as
//! [`Stage::Ready`]. Both are remembered, listed, announced and closed alike;
//! only a ready window is handed to a second `open` of the same panel - one
//! that is still being prepared may yet be destroyed without a notice.
//!
//! Every tracking has a [`Generation`] of its own. A label can be tracked
//! again while the `open` that tracked it first is still in its hook (the app
//! destroyed that window, and the panel was opened once more), so what an
//! `open` does to "its" window afterwards - [`TrackedWindows::mark_ready`],
//! [`TrackedWindows::untrack_if`] - names the generation it was given and
//! leaves a newer tracking of the label alone.

use std::collections::HashMap;
use std::sync::Mutex;

/// How far `open` has got with a tracked window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Built, but its hook and first navigation are not through: `open` may
    /// still fail and destroy it.
    Preparing,
    /// `open` succeeded: the window is the panel's.
    Ready,
}

/// Which tracking of a label: one per [`TrackedWindows::track_preparing`],
/// never handed out twice by the same [`TrackedWindows`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Generation(u64);

#[derive(Debug)]
struct Tracked {
    id: String,
    stage: Stage,
    generation: Generation,
}

#[derive(Debug, Default)]
struct Inner {
    windows: HashMap<String, Tracked>,
    /// The generation the next tracking gets.
    next: u64,
}

#[derive(Debug, Default)]
pub(crate) struct TrackedWindows {
    inner: Mutex<Inner>,
}

impl TrackedWindows {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tracks a window that was just built, as [`Stage::Preparing`], and
    /// answers the generation of this tracking: the caller's key to
    /// [`Self::mark_ready`] and [`Self::untrack_if`].
    pub(crate) fn track_preparing(&self, label: &str, id: &str) -> Generation {
        let mut guard = self.lock();
        let generation = Generation(guard.next);
        guard.next += 1;
        guard.windows.insert(
            label.to_string(),
            Tracked {
                id: id.to_string(),
                stage: Stage::Preparing,
                generation,
            },
        );
        generation
    }

    /// The window's preparation is through. `false` when that tracking is
    /// gone - the window was destroyed meanwhile: nothing is brought back,
    /// and a newer tracking of the label (another window) stays as it is.
    pub(crate) fn mark_ready(&self, label: &str, generation: Generation) -> bool {
        let mut guard = self.lock();
        match guard.windows.get_mut(label) {
            Some(tracked) if tracked.generation == generation => {
                tracked.stage = Stage::Ready;
                true
            }
            _ => false,
        }
    }

    /// `None` when the window is not tracked.
    pub(crate) fn stage_of(&self, label: &str) -> Option<Stage> {
        self.lock().windows.get(label).map(|tracked| tracked.stage)
    }

    pub(crate) fn is_tracked(&self, label: &str) -> bool {
        self.lock().windows.contains_key(label)
    }

    /// Forgets the window and answers the panel id it had - `None` when it
    /// was not tracked (never ours, or already forgotten). One step, so of
    /// two callers (the `Destroyed` event and an `open` that failed) exactly
    /// one gets the id: the event announces the panel only when it does.
    ///
    /// Whatever tracking the label has now is the one forgotten: this is for
    /// the `Destroyed` event, which knows the label alone. (`plugin::open`
    /// says why that is the destroyed window's own tracking.)
    pub(crate) fn untrack(&self, label: &str) -> Option<String> {
        self.lock().windows.remove(label).map(|tracked| tracked.id)
    }

    /// Forgets the window only if the label is still tracked in this
    /// generation, and says whether it did. For an `open` that failed: when
    /// its window was destroyed during the hook and the panel opened again,
    /// the label is tracked for the new window, which must stay tracked.
    pub(crate) fn untrack_if(&self, label: &str, generation: Generation) -> bool {
        let mut guard = self.lock();
        match guard.windows.get(label) {
            Some(tracked) if tracked.generation == generation => {
                guard.windows.remove(label);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn id_of(&self, label: &str) -> Option<String> {
        self.lock()
            .windows
            .get(label)
            .map(|tracked| tracked.id.clone())
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        self.lock().windows.keys().cloned().collect()
    }

    /// The panel ids of the tracked windows, sorted (the map has no order).
    /// A window that is still being prepared counts: its panel is out of the
    /// dock, and a caller that asks "is there a window for it?" after its own
    /// `open` was refused must not conclude that there is none.
    pub(crate) fn ids(&self) -> Vec<String> {
        let guard = self.lock();
        let mut ids: Vec<String> = guard
            .windows
            .values()
            .map(|tracked| tracked.id.clone())
            .collect();
        ids.sort();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_then_untrack_answers_the_id_once() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-a", "a");
        assert!(tracked.is_tracked("panel-a"));
        assert_eq!(tracked.id_of("panel-a").as_deref(), Some("a"));
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert_eq!(tracked.untrack("panel-a"), None);
        assert!(!tracked.is_tracked("panel-a"));
        assert!(tracked.ids().is_empty());
    }

    #[test]
    fn untrack_of_an_unknown_label_is_none_and_keeps_the_rest() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.untrack("panel-b"), None);
        assert_eq!(tracked.ids(), vec!["a".to_string()]);
    }

    #[test]
    fn ids_are_sorted_and_labels_cover_every_window() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-b", "b");
        tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.ids(), vec!["a".to_string(), "b".to_string()]);
        let mut labels = tracked.labels();
        labels.sort();
        assert_eq!(labels, vec!["panel-a".to_string(), "panel-b".to_string()]);
    }

    /// Issue #1122: the window is tracked before its first navigation, so a
    /// window the app destroys right after `open` is found by `Destroyed`
    /// (which gets the id to announce) and is gone from `list`.
    #[test]
    fn a_window_tracked_before_its_navigation_is_found_when_destroyed() {
        let tracked = TrackedWindows::default();
        // `open`: built, tracked, then hook + navigate.
        tracked.track_preparing("panel-a", "a");
        // `Destroyed` (the app destroyed the window): the id is there.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert!(tracked.ids().is_empty());
    }

    /// A second `open` of the same panel reuses the window only once it is
    /// ready: while it is being prepared the first `open` may still fail and
    /// destroy it, and the second caller would hold an `Ok` for no window.
    #[test]
    fn a_preparing_window_is_not_ready_until_marked() {
        let tracked = TrackedWindows::default();
        assert_eq!(tracked.stage_of("panel-a"), None);
        let generation = tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Preparing));
        // Tracked all the same: listed, closable, found by `Destroyed`.
        assert!(tracked.is_tracked("panel-a"));
        assert_eq!(tracked.ids(), vec!["a".to_string()]);
        assert!(tracked.mark_ready("panel-a", generation));
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Ready));
        assert_eq!(tracked.id_of("panel-a").as_deref(), Some("a"));
    }

    /// Preparing or ready, `untrack` answers the id exactly once.
    #[test]
    fn untrack_answers_the_id_once_in_either_stage() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert_eq!(tracked.untrack("panel-a"), None);

        let generation = tracked.track_preparing("panel-b", "b");
        assert!(tracked.mark_ready("panel-b", generation));
        assert_eq!(tracked.untrack("panel-b").as_deref(), Some("b"));
        assert_eq!(tracked.untrack("panel-b"), None);
    }

    /// A window destroyed while it was prepared is not brought back by the
    /// `open` that finishes afterwards.
    #[test]
    fn mark_ready_of_an_untracked_window_tracks_nothing() {
        let tracked = TrackedWindows::default();
        let generation = tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert!(!tracked.mark_ready("panel-a", generation));
        assert_eq!(tracked.stage_of("panel-a"), None);
        assert!(tracked.ids().is_empty());
    }

    /// The window of a first `open` is destroyed during its hook and the
    /// panel is opened again: the label is tracked for the new window. When
    /// the first hook then fails, its `untrack_if` must leave that alone -
    /// the new window stays listed, closable and announced when it goes.
    #[test]
    fn untrack_if_of_an_older_generation_keeps_the_newer_tracking() {
        let tracked = TrackedWindows::default();
        let first = tracked.track_preparing("panel-a", "a");
        // `Destroyed` of the first window, then the second `open`.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        let second = tracked.track_preparing("panel-a", "a");
        assert_ne!(first, second);

        assert!(!tracked.untrack_if("panel-a", first));
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Preparing));
        assert_eq!(tracked.ids(), vec!["a".to_string()]);
        // The new window's own `Destroyed` still gets the id to announce.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
    }

    /// Same story, but the first hook succeeds late: its `mark_ready` must
    /// not make the new window - still in its own hook - ready too early.
    #[test]
    fn mark_ready_of_an_older_generation_leaves_the_newer_tracking_preparing() {
        let tracked = TrackedWindows::default();
        let first = tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        let second = tracked.track_preparing("panel-a", "a");

        assert!(!tracked.mark_ready("panel-a", first));
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Preparing));
        assert!(tracked.mark_ready("panel-a", second));
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Ready));
    }

    /// `untrack_if` in the tracking's own generation forgets it, once.
    #[test]
    fn untrack_if_of_the_current_generation_forgets_the_window_once() {
        let tracked = TrackedWindows::default();
        let generation = tracked.track_preparing("panel-a", "a");
        assert!(tracked.untrack_if("panel-a", generation));
        assert!(!tracked.is_tracked("panel-a"));
        assert!(!tracked.untrack_if("panel-a", generation));
        assert!(!tracked.untrack_if("panel-b", generation));
    }

    /// Issue #1122: when the hook or the navigation fails, `open` untracks
    /// before it destroys the window, so the `Destroyed` that follows finds
    /// no id (no `panel-closed`: the panel never opened).
    #[test]
    fn a_failed_open_untracks_first_so_destroyed_finds_no_id() {
        let tracked = TrackedWindows::default();
        let generation = tracked.track_preparing("panel-a", "a");
        // `open` failed: untrack, then destroy.
        assert!(tracked.untrack_if("panel-a", generation));
        // `Destroyed`: nothing to announce.
        assert_eq!(tracked.untrack("panel-a"), None);
    }
}
