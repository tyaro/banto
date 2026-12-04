//! The windows the plugin built: label -> panel id. Pure (std only), so the
//! order `open` relies on (Issue #1122) is tested without Tauri.
//!
//! Only tracked windows are focused, remembered, announced
//! (`banto://panel-closed`) and closed with the main window; a window of the
//! app that merely shares the prefix is not ours.

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub(crate) struct TrackedWindows {
    windows: Mutex<HashMap<String, String>>,
}

impl TrackedWindows {
    pub(crate) fn track(&self, label: &str, id: &str) {
        let mut guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(label.to_string(), id.to_string());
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
        guard.remove(label)
    }

    pub(crate) fn id_of(&self, label: &str) -> Option<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(label).cloned()
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        guard.keys().cloned().collect()
    }

    /// The panel ids of the tracked windows, sorted (the map has no order).
    pub(crate) fn ids(&self) -> Vec<String> {
        let guard = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: Vec<String> = guard.values().cloned().collect();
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
        tracked.track("panel-a", "a");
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
        tracked.track("panel-a", "a");
        assert_eq!(tracked.untrack("panel-b"), None);
        assert_eq!(tracked.ids(), vec!["a".to_string()]);
    }

    #[test]
    fn ids_are_sorted_and_labels_cover_every_window() {
        let tracked = TrackedWindows::default();
        tracked.track("panel-b", "b");
        tracked.track("panel-a", "a");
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
        tracked.track("panel-a", "a");
        // `Destroyed` (the app destroyed the window): the id is there.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        assert!(tracked.ids().is_empty());
    }

    /// Issue #1122: when the hook or the navigation fails, `open` untracks
    /// before it destroys the window, so the `Destroyed` that follows finds
    /// no id (no `panel-closed`: the panel never opened).
    #[test]
    fn a_failed_open_untracks_first_so_destroyed_finds_no_id() {
        let tracked = TrackedWindows::default();
        tracked.track("panel-a", "a");
        // `open` failed: untrack, then destroy.
        assert_eq!(tracked.untrack("panel-a").as_deref(), Some("a"));
        // `Destroyed`: nothing to announce.
        assert_eq!(tracked.untrack("panel-a"), None);
    }
}
