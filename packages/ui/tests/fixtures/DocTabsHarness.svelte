<script lang="ts">
	/**
	 * Document tabs (#1114): the app side of `Tabs`' close route. Owns the
	 * `tabs` array (removes a tab in `onclose`, unless `remove` is `false`),
	 * exposes `requestClose` (the app's own shortcut) and `setTabs` (the list
	 * changing while a close is being confirmed), and draws the empty-state
	 * control `emptyFocus` points at.
	 */
	import { untrack } from 'svelte';
	import { Tabs, type TabItem, type UiMessages } from '../../src/index';

	let {
		initial,
		value = $bindable(),
		activation = 'automatic',
		confirmClose,
		onclose,
		onchange,
		remove = true,
		hideSingleTab = false,
		bare = false,
		lead = 'none',
		messages
	}: {
		initial: TabItem[];
		value?: string;
		activation?: 'automatic' | 'manual';
		confirmClose?: (id: string) => boolean | Promise<boolean>;
		onclose?: (id: string) => void;
		onchange?: (id: string) => void;
		remove?: boolean;
		hideSingleTab?: boolean;
		/** Panels without a focusable control. */
		bare?: boolean;
		/** Unreachable controls placed before the panel's visible input. */
		lead?: 'none' | 'hidden-input' | 'inert' | 'hidden-attr';
		messages?: UiMessages;
	} = $props();

	let tabs = $state.raw<TabItem[]>(untrack(() => initial));
	let ref: Tabs | undefined = $state();
	let emptyButton: HTMLButtonElement | undefined = $state();

	export function requestClose(id: string): Promise<boolean> {
		return ref ? ref.requestClose(id) : Promise.resolve(false);
	}

	export function setTabs(next: TabItem[]): void {
		tabs = next;
	}

	function handleClose(id: string): void {
		onclose?.(id);
		if (remove) tabs = tabs.filter((tab) => tab.id !== id);
	}
</script>

<Tabs
	bind:this={ref}
	{tabs}
	bind:value
	label="Documents"
	{activation}
	{hideSingleTab}
	{confirmClose}
	onclose={handleClose}
	{onchange}
	emptyFocus={() => emptyButton}
	{messages}
>
	{#snippet panel(id)}
		<p>Panel {id}</p>
		{#if lead === 'hidden-input'}<input type="hidden" name="h-{id}" />{/if}
		{#if lead === 'inert'}<div inert><button type="button">Inert {id}</button></div>{/if}
		{#if lead === 'hidden-attr'}<div hidden><button type="button">Hidden {id}</button></div>{/if}
		{#if !bare}<input data-testid="field-{id}" />{/if}
	{/snippet}
</Tabs>
{#if tabs.length === 0}
	<button bind:this={emptyButton} type="button" data-testid="empty">Open a document</button>
{/if}
<button type="button" data-testid="outside">Outside</button>
<output data-testid="value">{value ?? ''}</output>
