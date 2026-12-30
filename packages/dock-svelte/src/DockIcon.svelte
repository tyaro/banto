<!--
  The line icons of the dock's own buttons, from Lucide (@lucide/svelte v1.96.0: ellipsis, pin, chevron-down, chevron-right, move, move-diagonal, lock, lock-open, external-link, x),
  bundled so @banto/dock-svelte needs no dependency (docs/adr/0018-shared-ui-package.md §2). Licensed under ISC
  (Lucide Icons and Contributors) and, for icons derived from Feather, MIT (Cole Bemis); see ./LICENSE-lucide.
  Always decorative: the button around it carries the name. Internal, not exported.
-->
<script lang="ts" module>
	export type DockIconName =
		| 'menu'
		| 'pin'
		| 'collapse'
		| 'expand'
		| 'move'
		| 'resize'
		| 'lock'
		| 'unlock'
		| 'popOut'
		| 'close';
</script>

<script lang="ts">
	let { name }: { name: DockIconName } = $props();
</script>

<svg
	xmlns="http://www.w3.org/2000/svg"
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="2"
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
	focusable="false"
	data-dock-icon={name}
>
	{#if name === 'menu'}
		<circle cx="12" cy="12" r="1" />
		<circle cx="19" cy="12" r="1" />
		<circle cx="5" cy="12" r="1" />
	{:else if name === 'pin'}
		<path d="M12 17v5" />
		<path
			d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"
		/>
	{:else if name === 'collapse'}
		<path d="m6 9 6 6 6-6" />
	{:else if name === 'expand'}
		<path d="m9 18 6-6-6-6" />
	{:else if name === 'move'}
		<path d="M12 2v20" />
		<path d="m15 19-3 3-3-3" />
		<path d="m19 9 3 3-3 3" />
		<path d="M2 12h20" />
		<path d="m5 9-3 3 3 3" />
		<path d="m9 5 3-3 3 3" />
	{:else if name === 'resize'}
		<path d="M11 19H5v-6" />
		<path d="M13 5h6v6" />
		<path d="M19 5 5 19" />
	{:else if name === 'lock'}
		<rect width="18" height="11" x="3" y="11" rx="2" ry="2" />
		<path d="M7 11V7a5 5 0 0 1 10 0v4" />
	{:else if name === 'unlock'}
		<rect width="18" height="11" x="3" y="11" rx="2" ry="2" />
		<path d="M7 11V7a5 5 0 0 1 9.9-1" />
	{:else if name === 'popOut'}
		<path d="M15 3h6v6" />
		<path d="M10 14 21 3" />
		<path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
	{:else if name === 'close'}
		<path d="M18 6 6 18" />
		<path d="m6 6 12 12" />
	{/if}
</svg>

<style>
	/* 14px; grows with the button in the touch density (40px → 18px). */
	svg {
		flex: none;
		width: max(14px, calc(var(--banto-dock-button-size, 20px) * 0.45));
		height: max(14px, calc(var(--banto-dock-button-size, 20px) * 0.45));
	}
</style>
