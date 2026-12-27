<script lang="ts">
	/**
	 * How old the last backup is (Issue #1356), on the SQLite and PostgreSQL
	 * cards. Read again whenever `revision` changes.
	 */
	import { untrack } from 'svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { getBackupStatus, type BackupStatus } from '#lib/banto/backupsAdmin.js';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';

	let { revision }: { revision: unknown } = $props();

	const read = new ValueRead(getBackupStatus);

	$effect(() => {
		void revision;
		untrack(() => void read.load());
	});

	function text(status: BackupStatus): string {
		if (status.historyUnavailable) return m['backup.lastUnknown']();
		if (status.lastBackupAt === null) return m['backup.lastNone']();
		const date = formatStoredDateTime(status.lastBackupAt);
		const days = status.elapsedDays ?? 0;
		if (days === 0) return m['backup.lastWithinDay']({ date });
		if (days === 1) return m['backup.lastOneDay']({ date });
		return m['backup.lastDays']({ days, date });
	}
</script>

<!-- A failed read must not leave an older answer standing as the current one. -->
{#if read.error}
	{#if !read.refused}
		<p class="note">{m['backup.lastUnknown']()}</p>
	{/if}
{:else if read.value?.available}
	<p>{text(read.value)}</p>
{/if}
