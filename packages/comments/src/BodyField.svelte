<script lang="ts">
	/**
	 * The text field of a comment, for a new one and for an edit: a real label,
	 * the count of characters, and why the text cannot be sent. The checks are
	 * the server's (`core/body.ts`).
	 */
	import { checkBody } from './core/body';
	import type { CommentsMessages } from './messages';

	interface Props {
		value: string;
		label: string;
		maxLength: number;
		t: Required<CommentsMessages>;
		/** The user tried to send: an empty field says so from then on. */
		attempted: boolean;
		/** Why the last send failed. */
		failure?: string | null;
		hint?: string;
		readonly?: boolean;
		rows?: number;
		/** Ctrl+Enter (Meta+Enter). */
		onsubmit: () => void;
		/** Escape. */
		oncancel?: () => void;
		oninput?: () => void;
	}

	let {
		value = $bindable(),
		label,
		maxLength,
		t,
		attempted,
		failure = null,
		hint,
		readonly = false,
		rows = 3,
		onsubmit,
		oncancel,
		oninput
	}: Props = $props();

	const id = $props.id();
	let field: HTMLTextAreaElement | undefined = $state();

	export function focus(): void {
		field?.focus();
	}

	const check = $derived(checkBody(value, maxLength));
	const problem = $derived.by(() => {
		if (readonly) return null;
		switch (check.problem) {
			// Not before a try: a field nothing was written in is not an error.
			case 'empty':
				return attempted ? t.required() : null;
			case 'tooLong':
				return t.tooLong(maxLength);
			case 'invalidChar':
				return t.invalidChar();
			default:
				return null;
		}
	});

	const describedBy = $derived(
		[
			problem ? `${id}-problem` : null,
			failure ? `${id}-failure` : null,
			hint ? `${id}-hint` : null,
			`${id}-counter`
		]
			.filter(Boolean)
			.join(' ')
	);

	function handleKeydown(event: KeyboardEvent): void {
		// The Enter or Escape that ends an IME conversion is not a command.
		if (event.isComposing || event.keyCode === 229) return;
		if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
			event.preventDefault();
			onsubmit();
		} else if (event.key === 'Escape' && oncancel) {
			event.preventDefault();
			// Handled here: a dialog around the panel must not close on it too.
			event.stopPropagation();
			oncancel();
		}
	}
</script>

<div class="field">
	<label for="{id}-field">{label}</label>
	<textarea
		id="{id}-field"
		bind:this={field}
		bind:value
		{rows}
		{readonly}
		aria-invalid={problem || failure ? 'true' : undefined}
		aria-describedby={describedBy}
		onkeydown={handleKeydown}
		{oninput}></textarea>
	<div class="below">
		<span class="notes">
			{#if problem}
				<span class="error" id="{id}-problem" role="alert">{problem}</span>
			{/if}
			{#if failure}
				<span class="error" id="{id}-failure" role="alert">{failure}</span>
			{/if}
			{#if hint}
				<span class="hint" id="{id}-hint">{hint}</span>
			{/if}
		</span>
		<span class={['counter', { over: check.length > maxLength }]} id="{id}-counter">
			{t.counter(check.length, maxLength)}
		</span>
	</div>
</div>

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
	}

	label {
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		color: var(--banto-text);
	}

	textarea {
		min-height: var(--banto-control-height);
		padding: var(--banto-space-2) var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-md);
		background: transparent;
		color: var(--banto-text);
		font: inherit;
		width: 100%;
		box-sizing: border-box;
		resize: vertical;
		transition: box-shadow var(--banto-duration-fast) var(--banto-ease-out);
	}

	textarea:focus-visible {
		outline: var(--banto-border-width-strong) solid transparent;
		outline-offset: var(--banto-border-width);
		box-shadow: var(--banto-focus-ring);
	}

	textarea[aria-invalid='true'] {
		border-color: var(--banto-danger-solid);
	}

	textarea:read-only {
		color: var(--banto-text-muted);
	}

	.below {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--banto-space-3);
		font-size: var(--banto-font-size-xs);
		color: var(--banto-text-muted);
	}

	.notes {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-1);
		min-width: 0;
	}

	.error,
	.counter.over {
		color: var(--banto-danger-tint-text);
	}

	.counter {
		flex: none;
		font-variant-numeric: tabular-nums;
	}
</style>
