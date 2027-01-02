<script lang="ts">
	/**
	 * ログイン中のセッションの一覧と強制ログアウト（#1363、
	 * docs/design/session-list-design.md §7）。管理者だけに出す（`securityCards.ts`）。
	 * 読むのは、開いたとき・操作の後・「更新」のときだけ（自動の更新はしない）。
	 * 状態は `sessionsCard.svelte.ts`。display プリセットにも残るので、文言は
	 * `settings.*` / `common.*` だけを使い、`usersAdmin.ts` に依存しない。
	 */
	import { onMount, tick } from 'svelte';
	import { getSessionController } from '@banto/admin-core';
	import { Button, LoadingState, SurfaceCard } from '@banto/ui';
	import { LogOut, MonitorSmartphone, RefreshCw } from '@lucide/svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { roleLabel } from '#lib/banto/roleLabel.js';
	import { getBantoMode } from '#lib/banto/setup.js';
	import {
		endAllConfirmText,
		isRevocable,
		revokeConfirmText,
		type SessionEntry
	} from '#lib/banto/sessionsAdmin.js';
	import { SessionsCardState, type OperationOutcome } from '#lib/banto/sessionsCard.svelte.js';
	import { isDeviceGrant } from '#lib/banto/deviceGrant.js';
	import { sessionKindLabel } from '#lib/banto/sessionKind.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { errorMessage } from './shared';

	const sessions = new SessionsCardState();
	const notify = createUserNotify();
	const demo = getBantoMode() === 'demo';
	let cardEl: HTMLDivElement | undefined = $state();

	onMount(() => void sessions.load());

	const rows = $derived(sessions.list?.sessions ?? []);
	const hasDevice = $derived(rows.some((row) => isDeviceGrant(row.kind)));

	/** The button that was used is gone or was disabled meanwhile: keep focus on the card. */
	async function restoreFocus(): Promise<void> {
		await tick();
		if (!document.activeElement || document.activeElement === document.body) {
			cardEl?.querySelector<HTMLButtonElement>('[data-sessions-refresh]')?.focus();
		}
	}

	function report(outcome: OperationOutcome, done: string): void {
		if (outcome === 'done') notify('success', done);
		else if (outcome === 'gone') notify('info', m['settings.sessionsGone']());
		else {
			const error = outcome.error as { body?: { kind?: string } };
			// Our own session ended meanwhile: confirm it, which leads to the login page.
			if (error?.body?.kind === 'unauthorized') getSessionController().signal('sessions');
			notify('error', errorMessage(outcome.error));
		}
	}

	async function revoke(entry: SessionEntry): Promise<void> {
		const { username } = entry;
		const confirmed = await confirmAction({
			title: m['settings.sessionsRevoke'](),
			message: revokeConfirmText(entry),
			confirmLabel: m['settings.sessionsRevoke'](),
			danger: true
		});
		if (!confirmed || sessions.busy) return;
		report(await sessions.revoke(entry), m['settings.sessionsRevoked']({ username }));
		await restoreFocus();
	}

	async function endAll(entry: SessionEntry, id: number): Promise<void> {
		const { username } = entry;
		const self = sessionStore.identity?.id === username;
		const confirmed = await confirmAction({
			title: m['settings.sessionsEndAll'](),
			message: endAllConfirmText(username, self),
			confirmLabel: m['settings.sessionsEndAll'](),
			danger: true
		});
		if (!confirmed || sessions.busy) return;
		report(await sessions.endAll(id, self), m['settings.sessionsEndedAll']({ username }));
		await restoreFocus();
	}

	async function refresh(): Promise<void> {
		await sessions.load();
		await restoreFocus();
	}
</script>

<div class="settings-grid">
	<div class="sessions-card" bind:this={cardEl}>
		<SurfaceCard>
			<div class="card-head">
				<MonitorSmartphone size={20} aria-hidden="true" />
				<div>
					<h3 id="sessions-heading">{m['settings.sessionsHeading']()}</h3>
					<p>{m['settings.sessionsDesc']()}</p>
				</div>
			</div>

			<ul class="note notes">
				<li>{m['settings.sessionsNoteServer']()}</li>
				<li>{m['settings.sessionsNoteProxy']()}</li>
				<li>{m['settings.sessionsNoteWindow']()}</li>
				<li>{m['settings.sessionsNoteJoined']()}</li>
			</ul>
			{#if demo}
				<p class="note">{m['settings.sessionsDemo']()}</p>
			{/if}

			<div class="toolbar">
				<Button
					icon={RefreshCw}
					onclick={refresh}
					loading={sessions.loading}
					disabled={sessions.busy}
					data-sessions-refresh
				>
					{m['settings.sessionsRefresh']()}
				</Button>
			</div>

			{#if sessions.list === null}
				{#if sessions.error}
					<ResourceLoadFailure error={sessions.error} onReload={refresh} />
				{:else}
					<LoadingState label={m['common.loading']()} />
				{/if}
			{:else}
				{#if sessions.error}
					<ResourceLoadError error={sessions.error} onReload={refresh} />
				{/if}
				{#if rows.length === 0}
					<p class="note">{m['settings.sessionsEmpty']()}</p>
				{:else}
					<table aria-labelledby="sessions-heading">
						<thead>
							<tr>
								<th scope="col">{m['settings.sessionsColUser']()}</th>
								<th scope="col">{m['settings.sessionsColKind']()}</th>
								<th scope="col">{m['settings.sessionsColFrom']()}</th>
								<th scope="col">{m['settings.sessionsColStarted']()}</th>
								<th scope="col">{m['settings.sessionsColLastActive']()}</th>
								<th scope="col">{m['settings.sessionsColActions']()}</th>
							</tr>
						</thead>
						<tbody>
							{#each rows as row (row.id)}
								{const accountId = $derived(row.accountId)}
								<tr>
									<th scope="row" data-label={m['settings.sessionsColUser']()}>
										<span>
											{row.displayName}
											<small>{row.username} · {roleLabel(row.role)}</small>
										</span>
									</th>
									<td data-label={m['settings.sessionsColKind']()}>{sessionKindLabel(row.kind)}</td>
									<td data-label={m['settings.sessionsColFrom']()}>
										{row.ip ?? m['settings.sessionsUnknown']()}
									</td>
									<td data-label={m['settings.sessionsColStarted']()}>
										{formatStoredDateTime(row.startedAt)}
									</td>
									<td data-label={m['settings.sessionsColLastActive']()}>
										{formatStoredDateTime(row.lastActiveAt)}
									</td>
									<td>
										<div class="actions">
											{#if row.current}
												<span>{m['settings.sessionsCurrent']()}</span>
											{:else if isRevocable(row)}
												<Button
													size="sm"
													icon={LogOut}
													aria-label={m['settings.sessionsRevokeLabel']({
														username: row.username,
														at: formatStoredDateTime(row.startedAt)
													})}
													disabled={sessions.busy}
													onclick={() => revoke(row)}
												>
													{m['settings.sessionsRevoke']()}
												</Button>
												{#if accountId !== null}
													<Button
														size="sm"
														class="end-all"
														aria-label={m['settings.sessionsEndAllLabel']({
															username: row.username
														})}
														disabled={sessions.busy}
														onclick={() => endAll(row, accountId)}
													>
														{m['settings.sessionsEndAllShort']()}
													</Button>
												{/if}
											{/if}
										</div>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{/if}
				{#if hasDevice}
					<p class="note">{m['settings.sessionsDeviceNote']()}</p>
				{/if}
				{#if sessions.list.publicViewers > 0}
					<p class="note">
						{m['settings.sessionsPublicViewers']({ count: sessions.list.publicViewers })}
					</p>
				{/if}
			{/if}
		</SurfaceCard>
	</div>
</div>

<style>
	.sessions-card {
		grid-column: 1 / -1;
		min-width: 0;
		container-type: inline-size;
	}
	.notes {
		margin: 0;
		padding-inline-start: var(--banto-space-4);
	}
	.toolbar {
		display: flex;
		justify-content: flex-end;
		margin-block: var(--banto-space-2);
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--banto-font-size-sm);
	}
	th,
	td {
		padding: var(--banto-space-2);
		border-top: var(--banto-border-width) solid var(--banto-border);
		text-align: start;
		vertical-align: top;
	}
	thead th {
		color: var(--banto-text-muted);
	}
	tbody th {
		font-weight: inherit;
	}
	small {
		display: block;
		color: var(--banto-text-muted);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1);
	}
	/* Ends every session of the account: marked as dangerous without a red fill
	   on every row (the fill is the confirmation's). */
	.actions > :global(.end-all) {
		border-color: var(--banto-danger);
		color: var(--banto-danger-tint-text);
	}

	/* Narrow card (phones, a narrow window): one block per session. */
	@container (max-width: 44rem) {
		table,
		tbody,
		tr,
		th,
		td {
			display: block;
		}
		thead {
			display: none;
		}
		tr {
			border-top: var(--banto-border-width) solid var(--banto-border);
			padding-block: var(--banto-space-2);
		}
		th,
		td {
			border-top: 0;
			padding: var(--banto-space-1) 0;
		}
		tbody th,
		td[data-label] {
			display: grid;
			grid-template-columns: 7em minmax(0, 1fr);
			gap: var(--banto-space-2);
		}
		tbody th::before,
		td[data-label]::before {
			content: attr(data-label);
			color: var(--banto-text-muted);
		}
	}
</style>
