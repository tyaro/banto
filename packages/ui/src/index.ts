/**
 * Public entry point for @banto/ui (docs/adr/0018-shared-ui-package.md).
 *
 * Phase 1: the seven general-purpose components that used to live in
 * apps/admin-template/src/lib/components/ui/. Phase 2a: the dropdown menu
 * parts (Menu, MenuGroup, MenuItem, MenuSeparator) from components/menu/.
 * Phase 2b: CommandPalette (display + interaction; the app keeps the command
 * list, Ctrl+K, session scoping, recent items and notifications).
 * Phase 2c: ToastHost + `createToastStore()` (a `.svelte.ts`, so consumers
 * must list `@banto/ui` in `optimizeDeps.exclude`, ADR-0007; the app keeps
 * only the Notifier -> store wiring).
 * Phase 4: Modal / Drawer (banto-industrial banto-hub's, prop for prop) and the
 * Esc / focus layering helpers they share with CommandPalette (`layering.ts`,
 * one module for all overlays and public for an app's own layers).
 * Phase 5: LauncherBar, the dock-like icon launcher, with its types and the
 * pure `magnifyScale` curve (`launcher.ts`; docs/design/nav-launcher-plan.md -
 * the app keeps the nav definition, routing, `active`, RBAC and the text).
 * #435-a: command definitions and shortcut protection (`shortcut.ts`:
 * `CommandSpec`, `shouldHandleShortcut`, `createShortcutDispatcher`, the key
 * parse / match / format helpers) plus `hasVisibleModalLayer` in
 * `layering.ts` (docs/design/shared-primitives-upstream-plan.md §3.6, D2-a -
 * the app keeps the key wiring and the command list).
 * Date pickers (docs/design/date-time-pickers.md PR-1): `DateInput` and the
 * pure date helpers of `datetime.ts` (parse / calendar / `Intl` names), with
 * the popover placement shared with Menu (`anchoredPopover.ts`, internal).
 * PR-2: `TimeInput` (combobox + listbox, step) and the time helpers.
 * PR-5: `DateTimeInput` (one text box, one dialog: the calendar and a time
 * list) and the date-and-time helpers.
 * PR-6: `DateRangeInput` (two `DateInput`s in a `role="group"`, inclusive
 * days; the grid's filter turns them into a half-open `between`).
 * #910: the extended calendar - `DatePicker` (one day) and `DateRangePicker`
 * (a range picked in one calendar, two months side by side); inside, one
 * `RangeCalendar` on top of `MonthCalendar` and one `PickerDialog`.
 * #556: ConfirmDialog (the in-page `window.confirm`, on the Modal body) and
 * its `await confirm()` form, `createConfirmStore()` + ConfirmHost (also a
 * `.svelte.ts`, shaped like the toast store).
 * #556 (2): Button (variant / size / loading with a fixed width / icon), the
 * Svelte face of `@banto/theme`'s `.banto-btn` classes; ConfirmDialog uses it.
 * #556 (3): Tabs (ARIA tabs, roving focus; `.banto-tabs`), SegmentedControl
 * (native radios in a radiogroup; `.banto-segmented`) and Tooltip (hover /
 * focus, hoverable, Esc; IconButton's label now shows through it instead of
 * `title`).
 * Phase 6: HeaderNav, the nav links in the header row (disclosure buttons
 * for groups, overflow into "more"), with its types and pure helpers
 * (`headerNav.ts`: `fitCount`, the arrow-key tables; docs/design/
 * nav-menubar-plan.md - the app keeps the nav definition, routing, `active`,
 * RBAC, the text and the drawer fallback). #663: `menu` entries (a
 * command menu - action / checkbox items - pinned to the top row).
 * #631 PR-1: ThreePaneLayout, the left / centre / right frame (fold, resize
 * handles, drawers at or below its own 900px; `threePane.ts` holds the props
 * and the pure width rules - the app keeps the pane contents, the target's
 * name and where the widths are saved).
 * #1070: Pagination (previous / next, "1 / 3", an optional page-size select and
 * total; controlled - the host slices the rows).
 * Components take text, icons, state and actions through props / snippets /
 * callbacks and import nothing but `svelte` (verify:architecture rule
 * `package-bare-imports`). Consumers
 * load `@banto/theme/css` themselves - the styles reference only `--banto-*`
 * tokens.
 */
export { default as CommandPalette } from './CommandPalette.svelte';
export { default as DateInput } from './DateInput.svelte';
export { default as TimeInput } from './TimeInput.svelte';
export { default as DateTimeInput } from './DateTimeInput.svelte';
export { default as DateRangeInput } from './DateRangeInput.svelte';
export { default as DatePicker } from './DatePicker.svelte';
export { default as DateRangePicker } from './DateRangePicker.svelte';
export {
	DEFAULT_TIME_STEP,
	addDays,
	addMonths,
	addYears,
	clampDate,
	dayOfWeek,
	daysInMonth,
	formatDateTimeText,
	formatFullDate,
	formatMonthYear,
	isBlankDateText,
	formatTime,
	isIsoDate,
	isIsoDateTime,
	isIsoTime,
	isLeapYear,
	joinDateTime,
	isOnTimeStep,
	isOutOfRange,
	minutesToTime,
	monthGrid,
	nearestTime,
	normalizeTimeStep,
	parseDateText,
	parseDateTimeText,
	parseIsoDate,
	parseIsoDateTime,
	parseIsoTime,
	parseTimeText,
	resolveWeekStart,
	timeOptions,
	timeToMinutes,
	todayDate,
	weekdayNames,
	type DateParts,
	type DateTimeParts,
	type TimeParts,
	type Weekday
} from './datetime';
export { default as Button } from './Button.svelte';
export { default as Wizard } from './Wizard.svelte';
export { default as ConfirmDialog } from './ConfirmDialog.svelte';
export { default as ConfirmHost } from './ConfirmHost.svelte';
export {
	createConfirmStore,
	type ConfirmOptions,
	type ConfirmRequest,
	type ConfirmStore
} from './confirm.svelte';
export { default as Drawer } from './Drawer.svelte';
export { default as Modal } from './Modal.svelte';
export type { DrawerProps, ModalProps, OverlayProps } from './overlay';
export {
	attachFocusTrap,
	canRestoreFocusTo,
	effectiveZIndex,
	FOCUSABLE_SELECTOR,
	focusablesIn,
	hasVisibleLayerAbove,
	hasVisibleMenuLayer,
	hasVisibleModalLayer,
	isCloseAllowed,
	LAYER_INACTIVE_ATTR,
	LAYER_MARKER_ATTR,
	LAYER_SELECTOR,
	MENU_LAYER_SELECTOR,
	MODAL_EXEMPT_ATTR,
	MODAL_LAYER_SELECTOR,
	restoreFocus,
	trackModalLayer,
	type ModalLayerOptions,
	type OverlayCloseSource
} from './layering';
export { closeOpenMenus } from './openMenus';
export {
	defaultCommandPaletteSearch,
	type CommandPaletteCloseReason,
	type CommandPaletteItem
} from './commandPalette';
export {
	createShortcutDispatcher,
	detectShortcutPlatform,
	formatShortcut,
	toAriaKeyShortcuts,
	isEditableTarget,
	matchShortcut,
	parseShortcut,
	shouldHandleShortcut,
	type CommandSpec,
	type ParsedShortcut,
	type ShortcutDispatcher,
	type ShortcutModMode,
	type ShortcutPlatform
} from './shortcut';
export { default as EmptyState } from './EmptyState.svelte';
export { default as ErrorState } from './ErrorState.svelte';
export { default as HeaderNav } from './HeaderNav.svelte';
export {
	entryActive as headerNavEntryActive,
	entryCount as headerNavEntryCount,
	entryPinned as headerNavEntryPinned,
	fitCount,
	HEADER_NAV_INSUFFICIENT,
	HEADER_NAV_RECOVER_SLACK,
	headerNavBadgeText,
	listTarget as headerNavListTarget,
	overflowSections as headerNavOverflowSections,
	topRowTarget as headerNavTopRowTarget,
	type FitCountOptions,
	type HeaderNavEntry,
	type HeaderNavLink,
	type HeaderNavMenuItem,
	type HeaderNavSection
} from './headerNav';
export { default as IconButton } from './IconButton.svelte';
export { default as LauncherBar } from './LauncherBar.svelte';
export {
	LAUNCHER_MAGNIFY_RANGE_ITEMS,
	magnifyScale,
	type LauncherGroup,
	type LauncherItem,
	type LauncherPosition
} from './launcher';
export { default as LoadingState } from './LoadingState.svelte';
export { default as Menu } from './Menu.svelte';
export { default as MenuGroup } from './MenuGroup.svelte';
export { default as MenuItem } from './MenuItem.svelte';
export { default as MenuSeparator } from './MenuSeparator.svelte';
export { default as PageHeader } from './PageHeader.svelte';
export { default as Pagination } from './Pagination.svelte';
export { default as SegmentedControl } from './SegmentedControl.svelte';
export { default as StatusBadge } from './StatusBadge.svelte';
export { default as SurfaceCard } from './SurfaceCard.svelte';
export type { SurfaceCardTone } from './SurfaceCard.svelte';
export { default as Tabs } from './Tabs.svelte';
export { default as ThreePaneLayout } from './ThreePaneLayout.svelte';
export {
	clampPaneWidth,
	fitPaneWidths,
	isNarrowWidth,
	paneMaxWidth,
	THREE_PANE_DEFAULTS,
	type PaneFitInput,
	type ThreePaneLayoutProps
} from './threePane';
export { default as ToastHost } from './ToastHost.svelte';
export { default as Tooltip } from './Tooltip.svelte';
// Issue #1000: the rearmost, decorative layer of a workspace (an optional image, taken back toward
// the theme's background colour by `dim`; no pointer, no focus, not read).
export { default as WorkspaceBackground } from './WorkspaceBackground.svelte';
export { clampWorkspaceDim, DEFAULT_WORKSPACE_DIM } from './workspaceBackground';
export {
	createToastStore,
	DEFAULT_TOAST_DURATION_MS,
	type Toast,
	type ToastAction,
	type ToastKind,
	type ToastPushOptions,
	type ToastStore,
	type ToastStoreOptions
} from './toast.svelte';
export { NARROW_QUERY, narrowViewport } from './narrowViewport.svelte';
export {
	resolveShellNav,
	type NarrowSidebar,
	type ShellNavLayout,
	type ShellNavOptions,
	type ShellNavView
} from './shellNav';
export { createShellDrawer, type ShellDrawer, type ShellDrawerOptions } from './shellDrawer.svelte';
export { defaultUiMessages, type UiMessages } from './messages';
// A joining app's screens (#1195 段 B5c, ADR-0042).
export { default as UserManagementNotice } from './UserManagementNotice.svelte';
export { default as IdentityLoginNotice } from './IdentityLoginNotice.svelte';
export { default as IdentityLinkBanner } from './IdentityLinkBanner.svelte';
export {
	identityLoginText,
	safeManagementUrl,
	type IdentityLinkState,
	type IdentityLoginRefusal,
	type UserManagementPlace
} from './identity';
export type {
	SegmentedOption,
	StatusBadgeVariant,
	TabItem,
	TooltipTriggerProps,
	UiIconComponent
} from './types';
