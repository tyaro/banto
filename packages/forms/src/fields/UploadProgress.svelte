<script lang="ts">
	/**
	 * Progress of one file on its way (#1355). No `aria-live`: every update must
	 * not be read out. The same component is in `@banto/attachments` (the packages
	 * import nothing but `svelte`, conventions §4).
	 */
	interface Props {
		/** The file's name, as the bar's accessible name. */
		name: string;
		/** `null`: the amount is unknown. */
		bytes: { sent: number; total: number } | null;
		amount: (sent: number, total: number) => string;
		/** Shown once every byte is sent and the answer is awaited. */
		processing: string;
	}

	let { name, bytes, amount, processing }: Props = $props();

	const waiting = $derived(bytes !== null && bytes.sent >= bytes.total);
</script>

<div class="progress">
	{#if waiting}
		<span class="text">{processing}</span>
		<progress aria-label={name}></progress>
	{:else if bytes}
		<span class="text">{amount(bytes.sent, bytes.total)}</span>
		<progress aria-label={name} value={bytes.sent} max={bytes.total}></progress>
	{:else}
		<progress aria-label={name}></progress>
	{/if}
</div>

<style>
	.progress {
		display: flex;
		flex-direction: column;
		flex-basis: 100%;
		gap: var(--banto-space-1);
	}

	.text {
		font-size: var(--banto-font-size-xs);
		color: var(--banto-text-muted);
		font-variant-numeric: tabular-nums;
	}

	progress {
		appearance: none;
		width: 100%;
		height: var(--banto-space-2);
		border: 0;
		border-radius: var(--banto-radius-sm);
		background: var(--banto-surface-subtle);
		overflow: hidden;
	}

	progress::-webkit-progress-bar {
		background: var(--banto-surface-subtle);
	}

	progress::-webkit-progress-value {
		background: var(--banto-primary-solid);
	}

	progress::-moz-progress-bar {
		background: var(--banto-primary-solid);
	}

	/* Amount unknown: a highlight that moves along the track. */
	progress:indeterminate::-webkit-progress-bar {
		background: linear-gradient(
				90deg,
				var(--banto-surface-subtle),
				var(--banto-primary-solid),
				var(--banto-surface-subtle)
			)
			0 0 / 50% 100%;
		/* Ambient loop, deliberately not an interaction duration token. */
		animation: banto-upload-move 1.2s linear infinite;
	}

	progress:indeterminate {
		background: linear-gradient(
				90deg,
				var(--banto-surface-subtle),
				var(--banto-primary-solid),
				var(--banto-surface-subtle)
			)
			0 0 / 50% 100%;
		animation: banto-upload-move 1.2s linear infinite;
	}

	progress:indeterminate::-moz-progress-bar {
		background: transparent;
	}

	@media (prefers-reduced-motion: reduce) {
		progress:indeterminate,
		progress:indeterminate::-webkit-progress-bar {
			animation: none;
		}
	}

	@keyframes banto-upload-move {
		to {
			background-position: 200% 0;
		}
	}
</style>
