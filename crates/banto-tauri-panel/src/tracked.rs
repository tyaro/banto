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

#[derive(Debug)]
struct Tracked {
    id: String,
    stage: Stage,
}

#[derive(Debug, Default)]
pub(crate) struct TrackedWindows {
    windows: Mutex<HashMap<String, Tracked>>,
}

impl TrackedWindows {
    /// Tracks a window that was just built, as [`Stage::Preparing`].
    pub(crate) fn track_preparing(&self, label: &str, id: &str) {
        let mut guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            label.to_string(),
            Tracked {
                id: id.to_string(),
                stage: Stage::Preparing,
            },
        );
    }

    /// The window's preparation is through. `false` when it is not tracked
    /// any more (destroyed meanwhile): nothing is brought back.
    pub(crate) fn mark_ready(&self, label: &str) -> bool {
        let mut guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get_mut(label) {
            Some(tracked) => {
                tracked.stage = Stage::Ready;
                true
            }
            None => false,
        }
    }

    /// `None` when the window is not tracked.
    pub(crate) fn stage_of(&self, label: &str) -> Option<Stage> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(label).map(|tracked| tracked.stage)
    }

    pub(crate) fn is_tracked(&self, label: &str) -> bool {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.contains_key(label)
    }

    /// Forgets the window and answers the panel id it had - `None` when it
    /// was not tracked (never ours, or already forgotten). One step, so of
    /// two callers (the `Destroyed` event and an `open` that failed) exactly
    /// one gets the id: the event announces the panel only when it does.
    pub(crate) fn untrack(&self, label: &str) -> Option<String> {
        let mut guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(label).map(|tracked| tracked.id)
    }

    pub(crate) fn id_of(&self, label: &str) -> Option<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(label).map(|tracked| tracked.id.clone())
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.keys().cloned().collect()
    }

    /// The panel ids of the tracked windows, sorted (the map has no order).
    /// A window that is still being prepared counts: its panel is out of the
    /// dock, and a caller that asks "is there a window for it?" after its own
    /// `open` was refused must not conclude that there is none.
    pub(crate) fn ids(&self) -> Vec<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<String> = guard.values().map(|tracked| tracked.id.clone()).collect();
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
        tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.stage_of("panel-a"), Some(Stage::Preparing));
        // Tracked all the same: listed, closable, found by `Destroyed`.
        assert!(tracked.is_tracked("panel-a"));
        assert_eq!(tracked.ids(), vec!["a".to_string()]);
        assert!(tracked.mark_ready("panel-a"));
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

        tracked.track_preparing("panel-b", "b");
        assert!(tracked.mark_ready("panel-b"));
        assert_eq!(tracked.untrack("panel-b").as_deref(), Some("b"));
        assert_eq!(tracked.untrack("panel-b"), None);
    }

    /// A window destroyed while it was prepared is not brought back by the
    /// `open` that finishes afterwards.
    #[test]
    fn mark_ready_of_an_untracked_window_tracks_nothing() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-a", "a");
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert!(!tracked.mark_ready("panel-a"));
        assert_eq!(tracked.stage_of("panel-a"), None);
        assert!(tracked.ids().is_empty());
    }

    /// Issue #1122: when the hook or the navigation fails, `open` untracks
    /// before it destroys the window, so the `Destroyed` that follows finds
    /// no id (no `panel-closed`: the panel never opened).
    #[test]
    fn a_failed_open_untracks_first_so_destroyed_finds_no_id() {
        let tracked = TrackedWindows::default();
        tracked.track_preparing("panel-a", "a");
        // `open` failed: untrack, then destroy.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        // `Destroyed`: nothing to announce.
        assert_eq!(tracked.untrack("panel-a"), None);
    }
}
