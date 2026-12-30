<script lang="ts">
	/**
	 * How many backups to keep (Issue #1331) and when to remind of a missing
	 * one (Issue #1356), for SQLite and PostgreSQL alike. Saving deletes
	 * nothing: the next backup that is created does.
	 */
	import { onMount } from 'svelte';
	import { Button } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import {
		getBackupConfig,
		setBackupConfig,
		type BackupSettings
	} from '#lib/banto/backupsAdmin.js';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import { errorMessage } from './shared';

	let { sqlite = false, onSaved }: { sqlite?: boolean; onSaved?: () => void } = $props();

	const notify = createUserNotify();
	// Issue #1326: the field and the save button exist only once it is read.
	const read = new ValueRead(getBackupConfig);
	// 0 = unlimited, as on the audit-log retention fields.
	let draft = $state<number | null>(0);
	let reminderDraft = $state<number | null>(7);
	let saving = $state(false);

	function copyToDrafts(config: BackupSettings): void {
		draft = config.keepCount ?? 0;
		reminderDraft = config.reminderDays;
	}

	async function load(): Promise<void> {
		if ((await read.load()) && read.value) copyToDrafts(read.value);
	}

	onMount(() => void load());

	async function save(): Promise<void> {
		saving = true;
		try {
			const shown = read.value;
			// An emptied field goes back to the default, never to "never".
			const [keepCount, reminderDays] = [draft ?? 0, reminderDraft ?? 7];
			// Only what was changed here: another administrator may have saved the
			// other one since, and an old number to keep would delete backups.
			const change = {
				...(keepCount !== (shown?.keepCount ?? 0) && { keepCount }),
				...(reminderDays !== shown?.reminderDays && { reminderDays })
			};
			const saved = Object.keys(change).length
				? await setBackupConfig(change)
				: await getBackupConfig();
			read.value = saved;
			copyToDrafts(saved);
			notify('success', m['backup.settingsSaved']());
			onSaved?.();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			saving = false;
		}
	}
</script>

{#if read.error && !read.value}
	<ResourceLoadFailure error={read.error} onReload={() => void load()} />
{:else if read.value}
	<div class="retention">
		<label class="banto-field banto-field--stacked">
			<input
				class="banto-field-control"
				type="number"
				placeholder=" "
				min="0"
				max="1000"
				bind:value={draft}
			/>
			<span class="banto-field-label">{m['backup.keepCount']()}</span>
		</label>
		<label class="banto-field banto-field--stacked">
			<input
				class="banto-field-control"
				type="number"
				placeholder=" "
				min="0"
				max="365"
				bind:value={reminderDraft}
			/>
			<span class="banto-field-label">{m['backup.reminderDays']()}</span>
		</label>
		<Button onclick={save} loading={saving}>{m['backup.settingsSave']()}</Button>
	</div>
	<p class="note">{m['backup.keepNote']()}{sqlite ? ` ${m['backup.keepNoteSqlite']()}` : ''}</p>
	<p class="note">{m['backup.reminderNote']()}</p>
{/if}

<style>
	.retention {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--banto-space-3);
		margin-top: var(--banto-space-3);
	}
</style>
