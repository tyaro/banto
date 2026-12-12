<script lang="ts" generics="Id extends string">
	/**
	 * Controlled steps (ADR-0018, postgresql-operations-design §5).
	 * The caller owns the draft, transitions and permission to retry. Never
	 * infer a successful mutation from a resolved promise or a step number.
	 */
	import { untrack, type Snippet } from 'svelte';
	import Button from './Button.svelte';

	interface Props {
		steps: readonly { id: Id; label: string }[];
		current: Id;
		messages: { progress: string; back: string; advance: string };
		children: Snippet<[Id]>;
		onadvance: (current: Id) => void;
		/** Omit at a point of no return, even if earlier steps exist. */
		onback?: (current: Id) => void;
		/** Set before awaiting validation or starting work. Also guards navigation. */
		busy?: boolean;
		disabled?: boolean;
		danger?: boolean;
		error?: string | null;
	}

	let {
		steps,
		current,
		messages,
		children,
		onadvance,
		onback,
		busy = false,
		disabled = false,
		danger = false,
		error
	}: Props = $props();

	const headingId = $props.id();
	const index = $derived.by(() => {
		const position = steps.findIndex((step) => step.id === current);
		if (position < 0 || new Set(steps.map((step) => step.id)).size !== steps.length) {
			throw new Error('Wizard requires unique steps and a current step in the list');
		}
		return position;
	});
	let heading: HTMLHeadingElement;
	let previous = untrack(() => current);
	$effect(() => {
		if (previous !== current) {
			previous = current;
			heading.focus();
		}
	});
</script>

<section aria-labelledby={headingId} class="wizard">
	<ol aria-label={messages.progress}>
		{#each steps as step, i (step.id)}
			<li aria-current={i === index ? 'step' : undefined}>
				<span aria-hidden="true">{i + 1}</span>
				{step.label}
			</li>
		{/each}
	</ol>
	<h2 id={headingId} tabindex="-1" bind:this={heading}>{steps[index].label}</h2>
	<fieldset disabled={busy} aria-busy={busy} aria-labelledby={headingId}>
		{#key current}
			{@render children(current)}
		{/key}
	</fieldset>
	{#if error}
		<p role="alert">{error}</p>
	{/if}
	<div class="actions">
		{#if index > 0 && onback}
			<Button
				disabled={busy}
				onclick={() => {
					if (!busy) onback?.(current);
				}}
			>
				{messages.back}
			</Button>
		{/if}
		<Button
			variant={danger ? 'danger' : 'primary'}
			loading={busy}
			{disabled}
			onclick={() => {
				if (!busy && !disabled) onadvance(current);
			}}
		>
			{messages.advance}
		</Button>
	</div>
</section>

<style>
	.wizard {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--banto-space-4);
		overflow-wrap: anywhere;
	}
	ol,
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
	}
	ol,
	h2,
	fieldset,
	p {
		margin: 0;
		padding: 0;
	}
	ol {
		list-style: none;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		padding: var(--banto-space-2);
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		border-bottom: var(--banto-border-width) solid var(--banto-border);
	}
	li[aria-current] {
		color: var(--banto-text);
		font-weight: 700;
		border-color: var(--banto-primary);
	}
	h2 {
		font-size: var(--banto-font-size-lg);
	}
	h2:focus-visible {
		outline: none;
		box-shadow: var(--banto-focus-ring);
	}
	fieldset {
		border: 0;
		min-width: 0;
	}
	p {
		color: var(--banto-danger);
	}
	.actions {
		justify-content: flex-end;
	}
</style>
