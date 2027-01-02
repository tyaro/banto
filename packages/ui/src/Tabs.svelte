<script lang="ts">
	/**
	 * In-page tabs (#556, docs/reviews/design-ux-review-2026-11.md): one
	 * `role="tablist"` of `role="tab"` buttons and one `role="tabpanel"` per tab
	 * (WAI-ARIA APG "Tabs"). The look is `@banto/theme`'s `.banto-tabs` (drawn
	 * like `.banto-section-nav`, which stays the class for page links - tabs
	 * here switch content on the same page, they do not route).
	 *
	 * - `value` (bindable) is the selected tab's id; `onchange` reports a new one.
	 * - Keyboard: a roving tabindex - only one tab is in the Tab order; ←/→ move
	 *   between tabs (mirrored when the tablist is right-to-left), Home / End go
	 *   to the first / last; disabled tabs are skipped. `activation="automatic"`
	 *   (default) selects the tab focus lands on, `"manual"` waits for
	 *   Enter / Space (for panels that are slow to draw).
	 * - Every tab has its panel element (so `aria-controls` always resolves),
	 *   but only the selected panel is drawn; the others are `hidden` and empty.
	 *   With `keepMounted` the `panel` snippet is drawn for every tab (the
	 *   unselected panels stay `hidden`), so a form in a panel keeps its state
	 *   while another tab shows. Deferring a hidden panel's heavy content is up
	 *   to the caller (branch on the selected tab inside the snippet).
	 *   The panel is focusable (`tabindex="0"`) so Tab reaches a panel without
	 *   focusable content.
	 * - `hideSingleTab` (default `false`): with exactly one tab (disabled ones
	 *   count) the tablist is not drawn and the panel drops `role`, `id`,
	 *   `aria-labelledby` and `tabindex` (there is no tab to refer to, and an
	 *   empty frame should not take a Tab stop). The panel stays the same
	 *   element, so changing the number of tabs never recreates its content. A
	 *   lone disabled tab stays hidden as before (and, unless `keepMounted`,
	 *   unrendered). `value` / `onchange` behave as usual. With two or more
	 *   tabs nothing changes. Closing a tab down to one (focus restore) moves
	 *   focus into the remaining panel, as there is no tab button to land on.
	 * - Disabled tabs carry `aria-disabled` (still announced, never selected).
	 *
	 * Document tabs (#1114) - optional, nothing below applies unless a tab sets
	 * `closable` or `dirty`:
	 * - A `closable` tab gets a close button and answers Delete. Both, and the
	 *   app's own shortcut through the exported `requestClose(id)`, take one
	 *   route: `confirmClose(id)` (the app's save / discard / cancel; `false`
	 *   or a rejection keeps the tab), then - only when the request is still
	 *   current - the next selection, then `onclose(id)`, where the app removes
	 *   the tab from `tabs` (this component never owns the array).
	 * - A request goes stale when its tab left `tabs` or stopped being
	 *   `closable` at any moment while the app was confirming (even if a tab
	 *   with the same id is back by the time the answer comes). A second
	 *   request for a tab that is still confirming joins the first one: no
	 *   second prompt, and the answer the user is giving is the one that counts.
	 * - Closing the selected tab selects the next enabled tab, else the previous
	 *   one (`value` and `onchange`, before `onclose`); closing another tab
	 *   keeps the selection. When focus was in the tab row (or in the closing
	 *   tab's panel) when asked, and is still there (or lost) once the tab is
	 *   gone, it moves to the selected tab, and with no tab left to
	 *   `emptyFocus()`'s element; focus the user moved elsewhere meanwhile
	 *   stays.
	 * - The close button is not inside the tab (no nested controls) and not
	 *   inside the tablist either (a tablist may only own tabs): the tablist is
	 *   `display: contents` in a `.banto-doc-tabs` frame, the close buttons are
	 *   its siblings there, and CSS `order` puts each one after its tab. They
	 *   are for the pointer and for browsing with a screen reader
	 *   (`tabindex="-1"`, named after the tab); the keyboard uses Delete
	 *   (`aria-keyshortcuts`). Delete is ignored while an IME is composing.
	 * - `dirty` draws a dot and adds `messages.tabUnsaved` to the tab's name.
	 */
	import { onDestroy, tick, type Snippet } from 'svelte';
	import { defaultUiMessages, type UiMessages } from './messages';
	import type { TabItem } from './types';

	interface Props {
		tabs: TabItem[];
		/** The selected tab's id (bindable). Default: the first enabled tab. */
		value?: string;
		/** Accessible name of the tablist (give `label` or `labelledby`). */
		label?: string;
		/** id of a visible heading naming the tablist. */
		labelledby?: string;
		/** Default `'automatic'`: moving focus selects the tab. */
		activation?: 'automatic' | 'manual';
		onchange?: (id: string) => void;
		/** Draw the `panel` snippet for unselected tabs too (still `hidden`). Default `false`. */
		keepMounted?: boolean;
		/** With exactly one tab, draw no tablist and a plain panel (see above). Default `false`. */
		hideSingleTab?: boolean;
		/**
		 * Asked before a `closable` tab closes (#1114): the app's confirmation
		 * (save / discard / cancel). `true` closes; `false` or a rejection keeps
		 * the tab (a rejection is swallowed here - showing the error is the
		 * app's). Omitted = close at once.
		 */
		confirmClose?: (id: string) => boolean | Promise<boolean>;
		/**
		 * A close was confirmed and is still current (#1114): remove the tab from
		 * `tabs` here. Not called for a cancelled or stale request.
		 */
		onclose?: (id: string) => void;
		/**
		 * Where focus goes when the last tab was closed from the tab row (#1114):
		 * the app's empty-state control. Read after `onclose` and a tick.
		 */
		emptyFocus?: () => HTMLElement | null | undefined;
		/** Overrides for the close button's name and the unsaved text (`tabClose`, `tabCloseUnsaved`, `tabUnsaved`). */
		messages?: UiMessages;
		/** The selected tab's panel content; receives the tab id. */
		panel: Snippet<[string]>;
	}

	let {
		tabs,
		value = $bindable(),
		label,
		labelledby,
		activation = 'automatic',
		onchange,
		keepMounted = false,
		hideSingleTab = false,
		confirmClose,
		onclose,
		emptyFocus,
		messages,
		panel
	}: Props = $props();

	const t = $derived({ ...defaultUiMessages, ...messages });

	const uid = $props.id();
	const tabId = (id: string): string => `${uid}-tab-${id}`;
	const panelId = (id: string): string => `${uid}-panel-${id}`;

	const enabled = $derived(tabs.filter((tab) => !tab.disabled));
	/** `value` when it names an enabled tab, else the first enabled one. */
	const selected = $derived(enabled.some((tab) => tab.id === value) ? value : enabled[0]?.id);
	// Keep the bound value on the tab actually shown: the fallback above (no
	// value yet, or the chosen tab was removed / disabled) is written back, so
	// the caller never acts on a tab that is not displayed. Not a user choice,
	// so `onchange` is not called.
	$effect.pre(() => {
		if (value !== selected) value = selected;
	});
	/** Manual activation lets focus rest on another tab; that tab holds the tab stop. */
	let focusedId: string | undefined = $state();
	const tabStop = $derived(
		focusedId !== undefined && enabled.some((tab) => tab.id === focusedId) ? focusedId : selected
	);

	const single = $derived(hideSingleTab && tabs.length === 1);
	/** Any closable tab switches the tablist to the document-tabs frame (see the header). */
	const closableMode = $derived(tabs.some((tab) => tab.closable));

	let listEl: HTMLElement | undefined = $state();

	function select(id: string): void {
		if (id === selected) return;
		value = id;
		onchange?.(id);
	}

	function isRtl(): boolean {
		return !!listEl && getComputedStyle(listEl).direction === 'rtl';
	}

	function moveTo(id: string): void {
		focusedId = id;
		document.getElementById(tabId(id))?.focus();
		if (activation === 'automatic') select(id);
	}

	function handleKeydown(event: KeyboardEvent, tab: TabItem): void {
		if (event.altKey || event.ctrlKey || event.metaKey) return;
		if (event.key === 'Delete') {
			// An IME reports the key that commits a conversion as a keydown too
			// (macOS WKWebView: `isComposing` can already be false there, and
			// keyCode 229 is what is left to tell). Never a close.
			if (event.isComposing || event.keyCode === 229) return;
			if (!tab.closable || event.shiftKey || event.repeat) return;
			event.preventDefault();
			void startClose(tab.id, true);
			return;
		}
		const ids = enabled.map((tab) => tab.id);
		if (ids.length === 0) return;
		const current = Math.max(ids.indexOf(tabStop ?? ''), 0);
		let next: number;
		switch (event.key) {
			case 'ArrowRight':
				next = current + (isRtl() ? -1 : 1);
				break;
			case 'ArrowLeft':
				next = current + (isRtl() ? 1 : -1);
				break;
			case 'Home':
				next = 0;
				break;
			case 'End':
				next = ids.length - 1;
				break;
			default:
				return;
		}
		event.preventDefault();
		moveTo(ids[(next + ids.length) % ids.length]);
	}

	function handleClick(tab: TabItem): void {
		if (tab.disabled) return;
		focusedId = tab.id;
		select(tab.id);
	}

	function handleFocusout(event: FocusEvent): void {
		// Leaving the tablist hands the tab stop back to the selected tab.
		const to = event.relatedTarget;
		if (!(to instanceof Node) || !listEl?.contains(to)) focusedId = undefined;
	}

	// --- Document tabs (#1114): one route for every close ---

	interface CloseRequest {
		promise: Promise<boolean>;
		/** The tab left `tabs` or stopped being closable while the app was confirming. */
		stale: boolean;
	}
	/** The requests the app is confirming, by tab id. Not reactive: `pendingCount` is the signal. */
	const pending = new Map<string, CloseRequest>();
	let pendingCount = $state(0);
	let destroyed = false;
	onDestroy(() => {
		destroyed = true;
	});

	function isClosable(id: string): boolean {
		return tabs.some((tab) => tab.id === id && tab.closable === true);
	}

	// Checking only when the answer arrives would miss a tab that was removed
	// and opened again under the same id in between: watch `tabs` while a
	// request is pending.
	$effect.pre(() => {
		if (pendingCount === 0) return;
		for (const [id, request] of pending) {
			if (!isClosable(id)) request.stale = true;
		}
	});

	/**
	 * Asks to close the tab `id` - the route the close button and Delete take,
	 * for the app's own shortcut (Ctrl+W ...) through `bind:this`. Resolves
	 * `true` once the tab was closed (`onclose` was called), `false` when it
	 * was not: not a closable tab, the app declined or its confirmation
	 * rejected, or the request went stale. While a request for the same tab is
	 * being confirmed, this returns that request's promise.
	 */
	export function requestClose(id: string): Promise<boolean> {
		const active = document.activeElement;
		const inRow = !!active && !!listEl?.contains(active);
		const inClosingPanel = !!active && id === selected && !!panelEls[id]?.contains(active);
		return startClose(id, inRow || inClosingPanel, panelEls[id] ?? null);
	}

	function startClose(
		id: string,
		restoreFocus: boolean,
		panel: HTMLElement | null = null
	): Promise<boolean> {
		const current = pending.get(id);
		if (current) return current.promise;
		if (!isClosable(id)) return Promise.resolve(false);
		const request: CloseRequest = { promise: Promise.resolve(false), stale: false };
		pending.set(id, request);
		pendingCount = pending.size;
		request.promise = runClose(id, request, restoreFocus, panel).finally(() => {
			pending.delete(id);
			pendingCount = pending.size;
		});
		return request.promise;
	}

	async function runClose(
		id: string,
		request: CloseRequest,
		restoreFocus: boolean,
		panel: HTMLElement | null
	): Promise<boolean> {
		let confirmed = true;
		if (confirmClose) {
			try {
				confirmed = (await confirmClose(id)) === true;
			} catch {
				// A failed save: the tab stays. Reporting it is the app's.
				confirmed = false;
			}
		}
		if (!confirmed || destroyed || request.stale || !isClosable(id)) return false;

		if (id === selected) {
			// Decided before `onclose`, so removing the tab does not fall back to
			// the first tab: the next enabled tab, else the previous one.
			const index = tabs.findIndex((tab) => tab.id === id);
			let next = tabs.slice(index + 1).find((tab) => !tab.disabled);
			for (let i = index - 1; !next && i >= 0; i -= 1) {
				if (!tabs[i].disabled) next = tabs[i];
			}
			if (next) {
				value = next.id;
				onchange?.(next.id);
			}
		}
		focusedId = undefined;
		onclose?.(id);

		if (restoreFocus) {
			await tick();
			if (destroyed) return true;
			// Only when focus is still lost (a closed element's focus falls to the
			// body) or still in the tab row / the closed panel: a user who moved on
			// to another input while the app was confirming stays there.
			const active = document.activeElement;
			const lost = !active || active === document.body;
			const inScope = !!active && (!!listEl?.contains(active) || !!panel?.contains(active));
			if (!lost && !inScope) return true;
			if (selected === undefined) emptyFocus?.()?.focus();
			else if (single) focusPanel(selected);
			else document.getElementById(tabId(selected))?.focus();
		}
		return true;
	}

	// With one tab left under `hideSingleTab` there is no tab button: focus goes
	// into the remaining panel (its first focusable control, else the panel
	// itself, made focusable only until it loses focus).
	const panelEls: Record<string, HTMLElement | null> = {};
	const FOCUSABLE =
		'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
	function focusPanel(id: string): void {
		const el = panelEls[id];
		if (!el) return;
		// Try each candidate in turn: skip hidden inputs and anything inside a
		// `hidden`/`inert` region, and only stop once focus really moved.
		for (const candidate of el.querySelectorAll<HTMLElement>(FOCUSABLE)) {
			if (candidate.matches('input[type="hidden"]') || candidate.closest('[inert], [hidden]'))
				continue;
			candidate.focus();
			if (document.activeElement === candidate) return;
		}
		if (!el.hasAttribute('tabindex')) {
			el.setAttribute('tabindex', '-1');
			// Only drop our own temporary tabindex: if the app added a tab while the
			// panel held focus, Svelte has since set `tabindex="0"` on it.
			el.addEventListener(
				'blur',
				() => {
					if (el.getAttribute('tabindex') === '-1') el.removeAttribute('tabindex');
				},
				{ once: true }
			);
		}
		el.focus();
	}

	function closeName(tab: TabItem): string {
		return tab.dirty ? t.tabCloseUnsaved(tab.label) : t.tabClose(tab.label);
	}
</script>

{#snippet tabButton(tab: TabItem, order: number | undefined)}
	{const Icon = $derived(tab.icon)}
	<button
		type="button"
		role="tab"
		id={tabId(tab.id)}
		aria-selected={tab.id === selected}
		aria-controls={panelId(tab.id)}
		aria-disabled={tab.disabled ? 'true' : undefined}
		aria-keyshortcuts={tab.closable ? 'Delete' : undefined}
		tabindex={tab.id === tabStop ? 0 : -1}
		style:order
		onclick={() => handleClick(tab)}
		onkeydown={(event) => handleKeydown(event, tab)}
	>
		{#if Icon}<Icon size={16} aria-hidden="true" />{/if}
		{tab.label}
		{#if tab.dirty}
			<span class="banto-tabs__dirty" aria-hidden="true"></span>
			<span class="banto-tabs__sr">{t.tabUnsaved()}</span>
		{/if}
	</button>
{/snippet}

{#if !single && closableMode}
	<!-- The frame lays out the tabs (the tablist is `display: contents`) and the
	     close buttons; `order` puts each button after its tab. -->
	<div bind:this={listEl} class="banto-doc-tabs" onfocusout={handleFocusout}>
		<div
			class="banto-tabs"
			role="tablist"
			aria-label={label}
			aria-labelledby={labelledby}
			aria-orientation="horizontal"
		>
			{#each tabs as tab, index (tab.id)}
				{@render tabButton(tab, index * 2)}
			{/each}
		</div>
		{#each tabs as tab, index (tab.id)}
			{#if tab.closable}
				<button
					type="button"
					class="banto-doc-tabs__close"
					tabindex="-1"
					aria-label={closeName(tab)}
					data-selected={tab.id === selected ? 'true' : undefined}
					style:order={index * 2 + 1}
					onclick={() => void startClose(tab.id, true)}
				>
					<span aria-hidden="true">×</span>
				</button>
			{/if}
		{/each}
	</div>
{:else if !single}
	<div
		bind:this={listEl}
		class="banto-tabs"
		role="tablist"
		aria-label={label}
		aria-labelledby={labelledby}
		aria-orientation="horizontal"
		onfocusout={handleFocusout}
	>
		{#each tabs as tab (tab.id)}
			{@render tabButton(tab, undefined)}
		{/each}
	</div>
{/if}

{#each tabs as tab (tab.id)}
	<!-- role and tabindex are dropped together when single -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		class="banto-tabs__panel"
		role={single ? undefined : 'tabpanel'}
		id={single ? undefined : panelId(tab.id)}
		aria-labelledby={single ? undefined : tabId(tab.id)}
		tabindex={single ? undefined : 0}
		hidden={tab.id !== selected}
		bind:this={panelEls[tab.id]}
	>
		{#if keepMounted || tab.id === selected}
			{@render panel(tab.id)}
		{/if}
	</div>
{/each}
