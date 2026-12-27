<script lang="ts">
	/**
	 * How many backups to keep (Issue #1331), for SQLite and PostgreSQL alike.
	 * Saving deletes nothing: the next backup that is created does.
	 */
	import { onMount } from 'svelte';
	import { Button } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { getBackupConfig, setBackupConfig } from '#lib/banto/backupsAdmin.js';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import { errorMessage } from './shared';

	let { sqlite = false }: { sqlite?: boolean } = $props();

	const notify = createUserNotify();
	// Issue #1326: the field and the save button exist only once it is read.
	const read = new ValueRead(getBackupConfig);
	// 0 = unlimited, as on the audit-log retention fields.
	let draft = $state(0);
	let saving = $state(false);

	async function load(): Promise<void> {
		if ((await read.load()) && read.value) draft = read.value.keepCount ?? 0;
	}

	onMount(() => void load());

	async function save(): Promise<void> {
		saving = true;
		try {
			const saved = await setBackupConfig({ keepCount: draft > 0 ? draft : null });
			read.value = saved;
			draft = saved.keepCount ?? 0;
			notify('success', m['backup.keepSaved']());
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
		<Button onclick={save} loading={saving}>{m['backup.keepSave']()}</Button>
	</div>
	<p class="note">{m['backup.keepNote']()}{sqlite ? ` ${m['backup.keepNoteSqlite']()}` : ''}</p>
{/if}

<style>
	.retention {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--banto-space-3);
	}
</style>
