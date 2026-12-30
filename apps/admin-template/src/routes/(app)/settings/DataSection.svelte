<script lang="ts">
	/**
	 * データ管理カテゴリ（choiapp-feedback-2026-09 §3）: 監査ログ保持 /
	 * バックアップ・リストア（危険操作カード）。`+page.svelte` の
	 * `<section id="data">` ラッパー（admin かつ実バックエンド）から描画される
	 * （settings-split refactor: markup/state/CSS の移動のみ、挙動は変えない）。
	 *
	 * settings/+layout.svelte が取得した DB 種別に応じてバックアップを切り替える。
	 */
	import { untrack } from 'svelte';
	import { DatabaseBackup, ScrollText } from '@lucide/svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { Button, SurfaceCard } from '@banto/ui';
	import {
		getAuditConfig,
		isAuditLogAvailable,
		setAuditConfig,
		type AuditSettings
	} from '#lib/banto/auditLogAdmin.js';
	import {
		cancelPendingRestore,
		createBackup,
		deleteBackup,
		downloadBackup,
		importBackupFile,
		isTooLargeToImport,
		MAX_BACKUP_IMPORT_BYTES,
		getPendingRestore,
		isBackupsAvailable,
		listBackups,
		openBackupsFolder,
		stageRestoreFromBackup,
		uploadAndStageRestore,
		type BackupInfo
	} from '#lib/banto/backupsAdmin.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isAdmin } from '#lib/permissions.js';
	import { errorMessage, formatBytes, tauri } from './shared';
	import PostgresBackups from './PostgresBackups.svelte';
	import BackupRetention from './BackupRetention.svelte';
	import LastBackup from './LastBackup.svelte';
	import DocumentsDirCard from './DocumentsDirCard.svelte';
	import { systemInfoStore } from './systemInfoStore.svelte';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	// --- M14: audit-log retention policy (Tauri + LAN browser) --------------
	// Unlike server/auth-mode settings, this section is not Tauri-only:
	// `auditLogAdmin.ts` has a REST fallback (`GET`/`PUT /api/audit-log/config`,
	// spec M14 Phase B) so a LAN browser admin can also see/change the
	// retention policy, not just the desktop app - so this section is gated
	// on `auditAvailable` (real backend, not the plain-browser demo) rather
	// than `tauri`.
	const auditAvailable = isAuditLogAvailable();

	// Issue #1326: the fields and the save button exist only once it is read.
	const auditRead = new ValueRead(getAuditConfig);
	const auditConfig = $derived(auditRead.value);
	// 0 is the wire sentinel for "unlimited" on both fields (spec M14,
	// `SettingsService::set_audit_config`/`normalize_retention`) - shown to
	// the admin as a plain 0 with an explanatory note below, rather than a
	// separate checkbox, mirroring the Rust-side convention exactly.
	let retentionDaysDraft = $state(90);
	let retentionRowsDraft = $state(100_000);
	let applyingAudit = $state(false);

	function applyAuditConfigToDrafts(config: AuditSettings): void {
		retentionDaysDraft = config.retentionDays ?? 0;
		retentionRowsDraft = config.retentionRows ?? 0;
	}

	async function loadAuditConfig(): Promise<void> {
		// An overtaken or failed read leaves what is being typed alone.
		if ((await auditRead.load()) && auditRead.value) applyAuditConfigToDrafts(auditRead.value);
	}

	$effect(() => {
		if (!auditAvailable || !isAdmin(sessionStore.role)) return;
		untrack(() => void loadAuditConfig());
	});

	async function saveAuditConfig(): Promise<void> {
		applyingAudit = true;
		try {
			const saved = await setAuditConfig({
				retentionDays: retentionDaysDraft > 0 ? retentionDaysDraft : null,
				retentionRows: retentionRowsDraft > 0 ? retentionRowsDraft : null
			});
			auditRead.value = saved;
			applyAuditConfigToDrafts(saved);
			notify('success', m['settings.auditUpdated']());
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			applyingAudit = false;
		}
	}

	// --- M17: SQLite backup/restore (Tauri + LAN browser, admin only) -------
	// Same availability gate as the audit-log section above (real backend,
	// not the plain-browser demo) - `backupsAdmin.ts`'s REST fallback means a
	// LAN browser admin gets this section too, not just the desktop app.
	const backupsAvailable = isBackupsAvailable();

	// The list and the staged restore share one card but are read apart, so that
	// a failure of one never hides what the other answered. The reservation is
	// wrapped: "none" (`pending: null`) is not the same as not read.
	const backupsRead = new ValueRead(listBackups);
	const pendingRead = new ValueRead(async () => ({ pending: await getPendingRestore() }));
	const backups = $derived(backupsRead.value ?? []);
	const pendingRestore = $derived(pendingRead.value?.pending ?? null);
	// Refused (403 / 401) on either: the whole card goes until that one is read again.
	const refusedError = $derived(
		(backupsRead.refused ? backupsRead.error : null) ??
			(pendingRead.refused ? pendingRead.error : null)
	);
	const nothingAnswered = $derived(
		!backupsRead.value && !backupsRead.error && !pendingRead.value && !pendingRead.error
	);

	function loadBackups(): void {
		void backupsRead.load();
		void pendingRead.load();
	}
	let creatingBackup = $state(false);
	let settingsSaves = $state(0);
	let stagingRestore = $state(false);
	let importingBackup = $state(false);
	let deletingBackup = $state(false);
	let cancellingRestore = $state(false);
	let restoreFileInput: HTMLInputElement | undefined = $state();
	let importFileInput: HTMLInputElement | undefined = $state();

	const dialect = $derived(systemInfoStore.value?.dbDialect);

	$effect(() => {
		if (!backupsAvailable || !isAdmin(sessionStore.role) || dialect !== 'sqlite') return;
		untrack(loadBackups);
	});

	async function handleCreateBackup(): Promise<void> {
		creatingBackup = true;
		try {
			await createBackup();
			notify('success', m['backup.created']());
			await backupsRead.load();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			creatingBackup = false;
		}
	}

	async function handleDeleteBackup(backup: BackupInfo): Promise<void> {
		const confirmed = await confirmAction({
			title: m['backup.deleteConfirmTitle'](),
			message: m['backup.deleteConfirm']({ target: backup.fileName }),
			confirmLabel: m['common.delete'](),
			danger: true
		});
		if (!confirmed || deletingBackup) return;
		deletingBackup = true;
		try {
			await deleteBackup(backup);
			notify('success', m['backup.deleted']());
		} catch (err) {
			notify('error', errorMessage(err));
		}
		// Also after a failure: the list may be what was out of date.
		await backupsRead.load();
		deletingBackup = false;
	}

	async function handleDownloadBackup(fileName: string): Promise<void> {
		try {
			await downloadBackup(fileName);
		} catch (err) {
			notify('error', errorMessage(err));
		}
	}

	async function handleOpenBackupsFolder(): Promise<void> {
		try {
			const result = await openBackupsFolder();
			if (!result.opened) {
				notify('info', m['backup.openFolderUnsupported']({ path: result.path }));
			}
		} catch (err) {
			notify('error', errorMessage(err));
		}
	}

	// Confirmation copy is fixed per spec M17 ("現在のデータは適用時に自動
	// バックアップされます。適用には再起動が必要です" must be explicit) -
	// only the leading line describing the source (existing file vs upload)
	// varies between the two callers below. The restore replaces every record,
	// so the user types the backup's file name (Issue #556): it is the one thing
	// the two sources share, and it makes the user check WHICH backup comes back.
	function confirmRestore(sourceDescription: string, fileName: string): Promise<boolean> {
		return confirmAction({
			title: m['backup.restoreConfirmTitle'](),
			message: m['backup.restoreConfirm']({ source: sourceDescription }),
			confirmLabel: m['backup.restoreConfirmSubmit'](),
			danger: true,
			requireText: fileName
		});
	}

	// Issue #1162: what a backup holds besides the database. `null` (no
	// attachment files at all - restoring it leaves the current ones alone) is
	// said out loud; a count is shown when there is something to count.
	function attachmentsLabel(count: number | null | undefined): string | null {
		if (count === null || count === undefined) return m['backup.noAttachments']();
		return count > 0 ? m['backup.attachmentCount']({ count }) : null;
	}

	function metaLine(...parts: (string | null)[]): string {
		return parts.filter((part) => part !== null).join(' ・ ');
	}

	async function handleRestoreFromExisting(backup: BackupInfo): Promise<void> {
		const fileName = backup.fileName;
		let source: string = m['backup.restoreSourceExisting']({ fileName });
		if (backup.attachmentCount === null || backup.attachmentCount === undefined) {
			source += `\n\n${m['backup.restoreNoAttachments']()}`;
		}
		if (!(await confirmRestore(source, fileName))) return;
		stagingRestore = true;
		try {
			await stageRestoreFromBackup(fileName);
			notify('success', m['backup.restoreStaged']());
			// Applied at the next start: never leave the earlier "none" on screen.
			await pendingRead.renew();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			stagingRestore = false;
		}
	}

	function handleRestoreFileButtonClick(): void {
		restoreFileInput?.click();
	}

	async function handleRestoreFileChange(event: Event): Promise<void> {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = ''; // allow re-selecting the same file (e.g. after fixing it) later
		if (!file) return;
		const source = m['backup.restoreSourceUpload']({ fileName: file.name });
		if (!(await confirmRestore(source, file.name))) return;

		stagingRestore = true;
		try {
			await uploadAndStageRestore(file);
			notify('success', m['backup.restoreStaged']());
			// Applied at the next start: never leave the earlier "none" on screen.
			await pendingRead.renew();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			stagingRestore = false;
		}
	}

	function handleImportFileButtonClick(): void {
		importFileInput?.click();
	}

	// Issue #1169 (desktop): bring a backup file from anywhere into the list.
	// It only saves the file; restoring stays a separate step from the list.
	async function handleImportFileChange(event: Event): Promise<void> {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = ''; // allow re-selecting the same file later
		if (!file) return;
		// Refused before the file is read into memory; the way in for a big
		// file is a copy by hand into the folder.
		if (isTooLargeToImport(file)) {
			notify(
				'error',
				m['backup.importTooLarge']({ maxMb: MAX_BACKUP_IMPORT_BYTES / (1024 * 1024) })
			);
			return;
		}
		importingBackup = true;
		try {
			const info = await importBackupFile(file);
			notify('success', m['backup.imported']({ fileName: info.fileName }));
			await backupsRead.load();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			importingBackup = false;
		}
	}

	async function handleCancelRestore(): Promise<void> {
		cancellingRestore = true;
		try {
			await cancelPendingRestore();
			notify('success', m['backup.restoreCancelled']());
			if (!pendingRead.refused) pendingRead.value = { pending: null };
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			cancellingRestore = false;
		}
	}
</script>

<div class="settings-grid">
	{#if auditAvailable}
		<SurfaceCard>
			<div class="card-head">
				<ScrollText size={20} aria-hidden="true" />
				<div>
					<h3>{m['settings.auditHeading']()}</h3>
					<p>{m['settings.auditDesc']()}</p>
				</div>
			</div>

			{#if auditRead.error && !auditConfig}
				<ResourceLoadFailure error={auditRead.error} onReload={() => void loadAuditConfig()} />
			{:else if !auditConfig}
				<p class="note" role="status">{m['common.loading']()}</p>
			{:else}
				<div class="server-fields">
					<label class="banto-field banto-field--stacked">
						<input
							class="banto-field-control"
							type="number"
							placeholder=" "
							min="0"
							bind:value={retentionDaysDraft}
						/>
						<span class="banto-field-label">{m['settings.retentionDays']()}</span>
					</label>
					<label class="banto-field banto-field--stacked">
						<input
							class="banto-field-control"
							type="number"
							placeholder=" "
							min="0"
							bind:value={retentionRowsDraft}
						/>
						<span class="banto-field-label">{m['settings.retentionRows']()}</span>
					</label>
				</div>

				<Button variant="primary" onclick={saveAuditConfig} loading={applyingAudit}>
					{m['common.save']()}
				</Button>

				<p class="status">
					{m['settings.currentConfig']()}
					<strong>
						{auditConfig.retentionDays !== null
							? m['audit.retentionDaysValue']({ days: auditConfig.retentionDays })
							: m['audit.retentionUnlimited']()}
						/ {auditConfig.retentionRows !== null
							? m['audit.retentionRowsValue']({
									rows: formatCount(auditConfig.retentionRows)
								})
							: m['audit.retentionRowsUnlimited']()}
					</strong>
				</p>
			{/if}

			<p class="note">
				{m['settings.auditNote']()}
			</p>
		</SurfaceCard>
	{/if}

	{#if backupsAvailable && isAdmin(sessionStore.role)}
		<div class="danger-card">
			<SurfaceCard>
				<div class="card-head card-head--danger">
					<DatabaseBackup size={20} aria-hidden="true" />
					<div>
						<h3>{dialect === 'postgres' ? m['backup.pgHeading']() : m['backup.heading']()}</h3>
						{#if dialect === 'sqlite'}<p>{m['backup.desc']()}</p>{/if}
					</div>
				</div>

				{#if dialect === 'postgres'}
					<PostgresBackups />
				{:else if dialect !== 'sqlite'}
					{#if systemInfoStore.error}
						<ResourceLoadFailure
							error={systemInfoStore.error}
							onReload={() => void systemInfoStore.load()}
						/>
					{:else}
						<p role="status">{m['common.loading']()}</p>
					{/if}
				{:else if refusedError}
					<ResourceLoadFailure error={refusedError} onReload={loadBackups} />
				{:else if nothingAnswered}
					<p class="note" role="status">{m['common.loading']()}</p>
				{:else}
					{#if backupsRead.value}
						{#if backupsRead.error}
							<ResourceLoadError
								error={backupsRead.error}
								onReload={() => void backupsRead.load()}
							/>
						{/if}
						<!-- Read again after whatever changes the list or the settings. -->
						<LastBackup revision={[backupsRead.value, settingsSaves]} />
						<div class="backup-toolbar">
							<Button variant="primary" onclick={handleCreateBackup} loading={creatingBackup}>
								{m['backup.createNow']()}
							</Button>
							{#if tauri}
								<button
									type="button"
									class="banto-btn banto-btn--secondary"
									onclick={handleOpenBackupsFolder}
								>
									{m['backup.openFolder']()}
								</button>
								<button
									type="button"
									class="banto-btn banto-btn--secondary"
									onclick={handleImportFileButtonClick}
									disabled={importingBackup}
								>
									{m['backup.importFromFile']()}
								</button>
								<input
									class="file-input"
									type="file"
									accept=".sqlite3"
									aria-label={m['backup.importFromFile']()}
									bind:this={importFileInput}
									onchange={handleImportFileChange}
								/>
							{/if}
						</div>
						{#if tauri}
							<p class="note">{m['backup.copyHint']()}</p>
						{/if}
						<BackupRetention sqlite onSaved={() => settingsSaves++} />
					{/if}

					{#if pendingRead.error}
						<p class="note">{m['backup.pendingUnknown']()}</p>
						<ResourceLoadError error={pendingRead.error} onReload={() => void pendingRead.load()} />
					{/if}
					{#if !pendingRead.value && !pendingRead.error}
						<p class="note" role="status">{m['common.loading']()}</p>
					{/if}
					{#if pendingRestore}
						<p class="pending-restore">
							{m['backup.pendingApplied']()}<strong>
								{formatStoredDateTime(pendingRestore.stagedAt)}
							</strong>（{metaLine(
								formatBytes(pendingRestore.sizeBytes),
								attachmentsLabel(pendingRestore.attachmentCount)
							)}）
							<Button variant="secondary" onclick={handleCancelRestore} loading={cancellingRestore}>
								{m['backup.cancel']()}
							</Button>
						</p>
					{/if}

					{#if backupsRead.value}
						{#if backups.length === 0}
							<p class="note">{m['backup.empty']()}</p>
						{:else}
							<ul class="backup-list">
								{#each backups as backup (backup.fileName)}
									<li>
										<div class="backup-info">
											<span class="file-name">{backup.fileName}</span>
											<span class="meta">
												{metaLine(
													formatBytes(backup.sizeBytes),
													formatStoredDateTime(backup.createdAt),
													attachmentsLabel(backup.attachmentCount)
												)}
											</span>
										</div>
										<div class="backup-actions">
											{#if !tauri}
												<button
													type="button"
													class="banto-btn banto-btn--secondary"
													onclick={() => handleDownloadBackup(backup.fileName)}
												>
													{m['backup.download']()}
												</button>
											{/if}
											<button
												type="button"
												class="banto-btn banto-btn--secondary"
												onclick={() => handleRestoreFromExisting(backup)}
												disabled={stagingRestore}
											>
												{m['backup.restoreFromThis']()}
											</button>
											<button
												type="button"
												class="banto-btn banto-btn--secondary backup-delete"
												onclick={() => handleDeleteBackup(backup)}
												disabled={deletingBackup}
												aria-label={m['backup.deleteLabel']({ target: backup.fileName })}
											>
												{m['common.delete']()}
											</button>
										</div>
									</li>
								{/each}
							</ul>
						{/if}

						{#if !tauri}
							<div class="restore-upload">
								<button
									type="button"
									class="banto-btn banto-btn--secondary"
									onclick={handleRestoreFileButtonClick}
									disabled={stagingRestore}
								>
									{m['backup.restoreFromFile']()}
								</button>
								<input
									class="file-input"
									type="file"
									accept=".sqlite3"
									aria-label={m['backup.restoreFromFile']()}
									bind:this={restoreFileInput}
									onchange={handleRestoreFileChange}
								/>
							</div>
						{/if}

						<p class="note">{m['backup.noteApply']()}</p>
						<details class="backup-details">
							<summary>{m['backup.more']()}</summary>
							<p class="note">{m['backup.note']()}</p>
						</details>
					{:else if backupsRead.error}
						<ResourceLoadFailure
							error={backupsRead.error}
							onReload={() => void backupsRead.load()}
						/>
					{:else}
						<p class="note" role="status">{m['common.loading']()}</p>
					{/if}
				{/if}
			</SurfaceCard>
		</div>
	{/if}

	<!-- Issue #1071 / ADR-0040: 手元の PDF の元のフォルダ。設定を書く REST の口は無いので
	     デスクトップの管理者だけ（LAN のブラウザには出さない）。 -->
	{#if tauri && isAdmin(sessionStore.role)}
		<DocumentsDirCard />
	{/if}
</div>
