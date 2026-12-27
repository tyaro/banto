<script lang="ts">
	/**
	 * Tells an administrator on the dashboard that there has been no backup for
	 * too long (Issue #1356). The server decides; it is asked once, when the
	 * page opens. Nobody else asks (a refusal would be recorded), and the kiosk
	 * shell shows nothing. While loading, and when the read fails, nothing is
	 * drawn. A change of session rebuilds the page, and this with it.
	 */
	import { onMount } from 'svelte';
	import { TriangleAlert } from '@lucide/svelte';
	import { resolve } from '$app/paths';
	import * as m from '#lib/paraglide/messages.js';
	import { getBackupStatus, isBackupsAvailable } from '#lib/banto/backupsAdmin.js';
	import { isAdmin } from '#lib/permissions.js';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { settings } from '#lib/settings.svelte.js';

	const read = new ValueRead(getBackupStatus);
	const wanted = $derived(isAdmin(sessionStore.role) && !settings.kiosk);

	onMount(() => {
		if (wanted && isBackupsAvailable()) void read.load();
	});

	const status = $derived(wanted && read.value?.due ? read.value : null);
</script>

{#if status}
	<div class="backup-reminder">
		<TriangleAlert size={20} aria-hidden="true" />
		<!-- The link stays outside the live region (Issue #1055). -->
		<p role="status">
			{status.elapsedDays === null
				? m['backup.reminderNone']()
				: status.elapsedDays === 1
					? m['backup.reminderAgeOneDay']()
					: m['backup.reminderAge']({ days: status.elapsedDays })}
		</p>
		<a href={resolve(`settings/data`)}>{m['backup.reminderLink']()}</a>
	</div>
{/if}

<style>
	.backup-reminder {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		background:
			linear-gradient(var(--banto-warning-tint), var(--banto-warning-tint)), var(--banto-surface);
		color: var(--banto-warning-tint-text);
	}

	.backup-reminder p {
		min-width: 0;
		margin: 0;
		overflow-wrap: anywhere;
	}

	.backup-reminder a {
		color: inherit;
		text-decoration: underline;
	}

	@media print {
		.backup-reminder {
			display: none;
		}
	}
</style>
