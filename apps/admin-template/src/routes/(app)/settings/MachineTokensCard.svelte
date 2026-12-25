<script lang="ts">
	// #1295. Only mounted for an administrator account. Changing the session
	// destroys this page; keep the one-time secret out of persisted state.
	import { onMount, tick } from 'svelte';
	import { Button, SurfaceCard } from '@banto/ui';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import * as m from '#lib/paraglide/messages.js';
	import {
		issueMachineToken,
		listMachineTokens,
		revokeMachineToken,
		type MachineTokenInfo
	} from '#lib/banto/machineTokensAdmin.js';
	import type { Role } from '#lib/permissions.js';
	import type { ProviderError } from '@banto/admin-core';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { isRefusal, toLoadError } from '#lib/resource/loadFailure.js';

	const roles: Record<Role, string> = {
		viewer: m['role.viewer'](),
		editor: m['role.editor'](),
		admin: m['role.admin']()
	};
	let tokens = $state<MachineTokenInfo[] | null>(null);
	let busy = $state(false);
	let error = $state('');
	// Issue #1326: a failed read is not "tokens are off" (which hides the card).
	let loadError = $state<ProviderError | null>(null);
	let name = $state('');
	let role = $state<Role>('viewer');
	let expiry = $state('');
	let secret = $state('');
	let secretField: HTMLInputElement | undefined = $state();
	let nameField: HTMLInputElement | undefined = $state();
	let alive = true;
	onMount(() => {
		void reload();
		return () => {
			alive = false;
			secret = '';
		};
	});

	async function reload() {
		if (busy) return;
		busy = true;
		error = '';
		try {
			const result = await listMachineTokens();
			if (!alive) return;
			loadError = null;
			tokens = result.enabled ? result.tokens : null;
		} catch (cause) {
			if (!alive) return;
			loadError = toLoadError(cause);
			if (isRefusal(loadError)) tokens = null;
		} finally {
			busy = false;
		}
	}

	async function issue(event: SubmitEvent) {
		event.preventDefault();
		if (busy || secret || !tokens || !name.trim()) return;
		const expiresAt = expiry ? Date.parse(expiry + 'Z') / 1000 : null;
		if (expiresAt !== null && (!Number.isFinite(expiresAt) || expiresAt <= Date.now() / 1000)) {
			error = m['machineTokens.invalidExpiry']();
			return;
		}
		busy = true;
		error = '';
		try {
			const result = await issueMachineToken({ name: name.trim(), role, expiresAt });
			if (!alive) return;
			tokens = [result.info, ...tokens];
			secret = result.token;
			name = '';
			role = 'viewer';
			expiry = '';
			await tick();
			secretField?.select();
		} catch {
			// Never echo a transport error or response body alongside credentials.
			if (alive) error = m['machineTokens.failed']();
		} finally {
			busy = false;
		}
	}

	async function dismiss() {
		secret = '';
		await tick();
		nameField?.focus();
	}

	async function revoke(token: MachineTokenInfo) {
		if (busy || secret || !tokens || token.revoked) return;
		busy = true;
		error = '';
		try {
			const confirmed = await confirmAction({
				title: m['machineTokens.revoke'](),
				message: m['machineTokens.confirm']({ name: token.name }),
				confirmLabel: m['machineTokens.revoke'](),
				danger: true
			});
			if (!alive || !confirmed) return;
			await revokeMachineToken(token.id);
			if (alive) token.revoked = true;
		} catch {
			if (alive) error = m['machineTokens.failed']();
		} finally {
			busy = false;
		}
	}

	function utc(seconds: number): string {
		return new Date(seconds * 1000).toISOString().slice(0, 19).replace('T', ' ') + ' UTC';
	}
</script>

{#if tokens}
	<SurfaceCard title={m['machineTokens.title']()} description={m['machineTokens.intro']()}>
		{#if secret}
			<label class="field">
				{m['machineTokens.secret']()}
				<input
					class="banto-field-control"
					bind:this={secretField}
					readonly
					value={secret}
					autocomplete="off"
					spellcheck="false"
				/>
			</label>
			<Button onclick={dismiss}>{m['common.close']()}</Button>
		{:else}
			<form onsubmit={issue}>
				<label class="banto-field banto-field--stacked">
					<input
						required
						maxlength="64"
						class="banto-field-control"
						placeholder=" "
						bind:this={nameField}
						bind:value={name}
						disabled={busy}
						autocomplete="off"
					/>
					<span class="banto-field-label">{m['machineTokens.name']()}</span>
				</label>
				<label class="banto-field banto-field--stacked">
					<select class="banto-field-control" bind:value={role} disabled={busy}>
						{#each Object.entries(roles) as [value, label] (value)}
							<option {value}>{label}</option>
						{/each}
					</select>
					<span class="banto-field-label">{m['common.role']()}</span>
				</label>
				<label class="banto-field banto-field--stacked">
					<input
						class="banto-field-control"
						type="datetime-local"
						bind:value={expiry}
						disabled={busy}
					/>
					<span class="banto-field-label">{m['machineTokens.expires']()}</span>
				</label>
				<div class="options">
					<Button variant="primary" type="submit" disabled={busy || !name.trim()}>
						{m['machineTokens.issue']()}
					</Button>
					<Button onclick={reload} disabled={busy}>{m['common.reload']()}</Button>
				</div>
			</form>
		{/if}
		{#if error}<p role="alert" class="error">{error}</p>{/if}
		{#if loadError}<ResourceLoadError error={loadError} onReload={reload} />{/if}
		{#each tokens as token (token.id)}
			<div class="token">
				<div>
					<strong>{token.name}</strong> · {roles[token.role]}
					<div class="note">
						{token.expiresAt === null
							? m['machineTokens.noExpiry']()
							: m['machineTokens.deadline']({ date: utc(token.expiresAt) })} ·
						{token.lastUsedAt === null
							? m['machineTokens.unused']()
							: m['machineTokens.lastUsed']({ date: utc(token.lastUsedAt) })}
					</div>
				</div>
				{#if token.revoked}
					<span>{m['machineTokens.revoked']()}</span>
				{:else}
					<Button
						variant="danger"
						size="sm"
						aria-label={m['machineTokens.revoke']() + ' ' + token.name}
						disabled={busy || !!secret}
						onclick={() => revoke(token)}
					>
						{m['machineTokens.revoke']()}
					</Button>
				{/if}
			</div>
		{/each}
	</SurfaceCard>
{:else if loadError}
	<SurfaceCard title={m['machineTokens.title']()} description={m['machineTokens.intro']()}>
		<ResourceLoadFailure error={loadError} onReload={reload} />
	</SurfaceCard>
{/if}

<style>
	.token {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
		border-top: var(--banto-border-width) solid var(--banto-border);
		padding-block: var(--banto-space-3);
		margin-top: var(--banto-space-3);
	}
	.token .note {
		margin-top: var(--banto-space-1);
	}
</style>
