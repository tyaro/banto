<script lang="ts">
	import { onMount } from 'svelte';
	import { isProviderError, type ProviderError } from '@banto/admin-core';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { isRefusal, toLoadError } from '#lib/resource/loadFailure.js';
	import { Button } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import {
		createPostgresBackup,
		deletePostgresBackup,
		getPostgresBackups,
		type PostgresBackupStatus,
		type PostgresOperation
	} from '#lib/banto/backupsAdmin.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import { errorMessage, formatBytes } from './shared';
	import BackupRetention from './BackupRetention.svelte';
	import LastBackup from './LastBackup.svelte';

	const notify = createUserNotify();
	let status = $state<PostgresBackupStatus>();
	let reading = $state(false);
	let readError = $state<ProviderError | null>(null);
	let submitting = $state(false);
	let deleting = $state(false);
	let settingsSaves = $state(0);
	// A read that was in flight when a delete finished may still list the set.
	let outdated = false;
	let awaitingReceipt = $state(false);
	let notice = $state<'conflict' | 'unknown' | null>(null);
	// Only the POST receipt identifies our request. GET reports the latest job
	// across all administrators, which may change between two polls.
	let accepted = $state<PostgresOperation>();
	let retries = 0;
	let disposed = false;
	let timer: ReturnType<typeof setTimeout> | undefined;

	const operation = $derived(status?.operation);
	const latest = $derived(status?.history[0]);
	// Changes when a set appears or goes: a run that completed, or a delete.
	const sets = $derived(
		`${status?.historyUnavailable} ${status?.history.map((row) => row.id).join()}`
	);
	const running = $derived(
		operation && ['preparing', 'dumping', 'attachments', 'checking'].includes(operation.phase)
	);
	const ownResult = $derived.by(() => {
		if (!accepted) return;
		if (accepted.id === operation?.id && operation.phase !== 'completed')
			return phaseText(operation);
		if (!status?.historyUnavailable && status?.history.some((row) => row.id === accepted?.id))
			return m['backup.created']();
		if (['failed', 'interrupted', 'auditUnconfirmed'].includes(accepted.phase))
			return phaseText(accepted);
		return m['backup.pgUnconfirmed']();
	});

	function phaseText(job: PostgresOperation) {
		switch (job.phase) {
			case 'preparing':
				return m['backup.pgPreparing']();
			case 'dumping':
				return m['backup.pgDumping']();
			case 'attachments':
				return m['backup.pgAttachments']();
			case 'checking':
				return m['backup.pgChecking']();
			case 'failed':
				return m['backup.pgFailed']();
			case 'interrupted':
				return m['backup.pgInterrupted']();
			case 'auditUnconfirmed':
				return m['backup.pgAudit']();
			case 'completed':
				return !status?.historyUnavailable && status?.history.some((row) => row.id === job.id)
					? m['backup.pgSaved']()
					: m['backup.pgUnconfirmed']();
		}
	}

	onMount(() => {
		void refresh();
		return () => {
			disposed = true;
			clearTimeout(timer);
		};
	});

	// Serialize reads. Leaving the page stops polling, never the server job.
	async function refresh() {
		if (disposed || reading) return;
		clearTimeout(timer);
		reading = true;
		try {
			const next = await getPostgresBackups();
			if (disposed) return;
			status = next;
			readError = null;
			retries = 0;
			if (next.operation && next.operation.id === accepted?.id) accepted = next.operation;
			if (running) {
				timer = setTimeout(refresh, 1500);
			}
		} catch (cause) {
			readError = toLoadError(cause);
			// Refused: the earlier status and history go (Issue #1326).
			if (isRefusal(readError)) status = undefined;
			if (!disposed && running && retries < 3) {
				timer = setTimeout(refresh, 1500 * 2 ** retries++);
			}
		} finally {
			reading = false;
			if (outdated) {
				outdated = false;
				void refresh();
			}
		}
	}

	async function remove(row: PostgresBackupStatus['history'][number]) {
		const confirmed = await confirmAction({
			title: m['backup.deleteConfirmTitle'](),
			message: m['backup.deleteConfirm']({ target: `${row.finishedUtc} UTC\n${row.id}` }),
			confirmLabel: m['common.delete'](),
			danger: true
		});
		if (!confirmed || disposed || deleting) return;
		deleting = true;
		try {
			await deletePostgresBackup(row.id);
			if (accepted?.id === row.id) accepted = undefined;
			notify('success', m['backup.deleted']());
		} catch (err) {
			notify('error', errorMessage(err));
		}
		// Also after a failure: the set may already be out of the history.
		if (reading) outdated = true;
		else await refresh();
		deleting = false;
	}

	async function create() {
		if (!status?.available || reading || readError || submitting || running) return;
		submitting = true;
		try {
			const confirmed = await confirmAction({
				title: m['backup.pgHeading'](),
				message: m['backup.pgScope']() + '\n\n' + m['backup.pgConfirm'](),
				confirmLabel: m['backup.pgSubmit']()
			});
			if (!confirmed || disposed) return;
			notice = null;
			accepted = undefined;
			awaitingReceipt = true;
			try {
				accepted = await createPostgresBackup();
				status.operation = accepted;
			} catch (err) {
				if (isProviderError(err) && err.body.kind === 'conflict') {
					notice = 'conflict';
				} else {
					// A lost response can still mean the request was accepted.
					notice = 'unknown';
				}
			} finally {
				awaitingReceipt = false;
			}
			await refresh();
		} finally {
			submitting = false;
		}
	}
</script>

{#if readError && !status}
	<!-- Never read (or refused): the failure in place of the card's content. -->
	<ResourceLoadFailure error={readError} onReload={() => void refresh()} />
{:else if status?.available}
	<p>{m['backup.pgScope']()}</p>
{:else if status}
	<p class="note warning">{m['backup.pgDisabled']()}</p>
{/if}
{#if status || !readError}
	{#if status?.available}
		<LastBackup revision="{sets} {settingsSaves}" />
	{/if}
	<div class="backup-toolbar">
		{#if status?.available}
			<Button
				variant="primary"
				onclick={create}
				disabled={submitting || reading || !!readError || !!running}
			>
				{m['backup.createNow']()}
			</Button>
		{/if}
		<Button onclick={refresh} disabled={reading || submitting}>
			{m['backup.pgRefresh']()}
		</Button>
	</div>
	{#if status?.available}
		<BackupRetention onSaved={() => settingsSaves++} />
	{/if}

	<div role="status" aria-atomic="true">
		{#if readError}
			<p class="error">{m['backup.pgReadError']()}</p>
		{:else if !status || awaitingReceipt}
			<p>{m['common.loading']()}</p>
		{:else}
			{#if accepted}
				<div class="backup-info">
					<strong>{m['backup.pgOwn']()}</strong>
					<span>{ownResult}</span>
					<span class="file-name">{accepted.id}</span>
				</div>
			{/if}
			{#if operation && operation.id !== accepted?.id}
				<div class="backup-info">
					<strong>{m['backup.pgServer']()}</strong>
					<span>{phaseText(operation)}</span>
					<span class="file-name">{operation.id}</span>
				</div>
			{/if}
		{/if}
		{#if notice}
			<p class="note warning">
				{notice === 'conflict' ? m['backup.pgConflict']() : m['backup.pgUnknown']()}
			</p>
		{/if}
	</div>

	{#if status?.historyUnavailable}
		<p class="error" role="alert">{m['backup.pgHistoryError']()}</p>
	{:else if status}
		{#if status.partialCount && !running}
			<p class="note warning">{m['backup.pgPartial']({ count: status.partialCount })}</p>
		{/if}
		{#if latest}
			<p>{m['backup.pgLatest']({ date: latest.finishedUtc })}</p>
			<h4>{m['backup.pgHistory']()}</h4>
			<ul class="backup-list">
				{#each status.history as row (row.id)}
					<li>
						<div class="backup-info">
							<span class="file-name">{row.finishedUtc} UTC</span>
							<span class="meta">
								{formatBytes(row.payloadBytes)} · {row.attachmentCount === null
									? m['backup.pgNoAttachments']()
									: m['backup.attachmentCount']({ count: row.attachmentCount })}
							</span>
							<span class="file-name">{row.id}</span>
						</div>
						<div class="backup-actions">
							<button
								type="button"
								class="banto-btn banto-btn--secondary backup-delete"
								onclick={() => remove(row)}
								disabled={deleting}
								aria-label={m['backup.deleteLabel']({
									target: `${row.finishedUtc} UTC (${row.id})`
								})}
							>
								{m['common.delete']()}
							</button>
						</div>
					</li>
				{/each}
			</ul>
		{:else if status.available}
			<p class="note">{m['backup.pgEmpty']()}</p>
		{/if}
	{/if}
{/if}
<p class="note">{m['backup.pgRestore']()}</p>
