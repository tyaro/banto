<script lang="ts">
	import { onMount } from 'svelte';
	import { isProviderError } from '@banto/admin-core';
	import { Button } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import {
		createPostgresBackup,
		getPostgresBackups,
		type PostgresBackupStatus,
		type PostgresOperation
	} from '#lib/banto/backupsAdmin.js';
	import { formatBytes } from './shared';

	let status = $state<PostgresBackupStatus>();
	let reading = $state(false);
	let readFailed = $state(false);
	let submitting = $state(false);
	let awaitingReceipt = $state(false);
	let notice = $state<'conflict' | 'unknown' | null>(null);
	let trackedId = $state<string>();
	let disposed = false;
	let timer: ReturnType<typeof setTimeout> | undefined;

	const operation = $derived(status?.operation);
	const latest = $derived(status?.history[0]);
	const running = $derived(
		operation && ['preparing', 'dumping', 'attachments', 'checking'].includes(operation.phase)
	);
	const missing = $derived(
		trackedId && trackedId !== operation?.id && !status?.history.some((row) => row.id === trackedId)
	);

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
					? m['backup.created']()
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
			readFailed = false;
			if (running) {
				if (!missing) trackedId = operation?.id;
				timer = setTimeout(refresh, 1500);
			}
		} catch {
			readFailed = true;
		} finally {
			reading = false;
		}
	}

	async function create() {
		if (!status?.available || reading || readFailed || submitting || running) return;
		submitting = true;
		try {
			const confirmed = await confirmAction({
				title: m['backup.pgHeading'](),
				message: m['backup.pgScope']() + '\n\n' + m['backup.pgConfirm'](),
				confirmLabel: m['backup.pgSubmit']()
			});
			if (!confirmed || disposed) return;
			notice = null;
			trackedId = undefined;
			awaitingReceipt = true;
			try {
				const accepted = await createPostgresBackup();
				trackedId = accepted.id;
				status.operation = accepted;
			} catch (err) {
				if (isProviderError(err) && err.body.kind === 'conflict') {
					notice = 'conflict';
					const current = err.body.current;
					if (
						current &&
						typeof current === 'object' &&
						'id' in current &&
						typeof current.id === 'string'
					)
						trackedId = current.id;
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

{#if status?.available}
	<p>{m['backup.pgScope']()}</p>
{:else if status}
	<p class="note warning">{m['backup.pgDisabled']()}</p>
{/if}
<div class="backup-toolbar">
	{#if status?.available}
		<Button
			variant="primary"
			onclick={create}
			disabled={submitting || reading || readFailed || !!running}
		>
			{m['backup.createNow']()}
		</Button>
	{/if}
	<Button onclick={refresh} disabled={reading || submitting}>
		{m['backup.pgRefresh']()}
	</Button>
</div>

<div role="status" aria-atomic="true">
	{#if readFailed}
		<p class="error">{m['backup.pgReadError']()}</p>
	{:else if !status || awaitingReceipt}
		<p>{m['common.loading']()}</p>
	{:else if operation && (operation.phase !== 'completed' || (!missing && notice !== 'unknown'))}
		<p class:warning={!running && operation.phase !== 'completed'} class="note">
			{phaseText(operation)}
		</p>
	{/if}
	{#if notice}
		<p class="note warning">
			{notice === 'conflict' ? m['backup.pgConflict']() : m['backup.pgUnknown']()}
		</p>
	{/if}
	{#if missing && !readFailed}
		<p class="note warning">{m['backup.pgUnconfirmed']()}</p>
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
				</li>
			{/each}
		</ul>
	{:else if status.available}
		<p class="note">{m['backup.pgEmpty']()}</p>
	{/if}
{/if}
<p class="note">{m['backup.pgRestore']()}</p>
