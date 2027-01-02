<script lang="ts">
	/**
	 * 監査ログ閲覧画面（spec M14）。`admin` のみ到達（+page.ts が非adminを
	 * ダッシュボードへリダイレクト）。
	 *
	 * 一覧は BantoGrid の「サーバーモード」（items 一覧ページの
	 * ItemsServerGrid.svelte と同じ発想）: ソート/フィルタ/ページングは
	 * すべて `listAuditLog()`（Rust側 `ListParams` -> SQL）が行い、
	 * ブロック単位でスクロールに応じて遅延取得する。
	 *
	 * ブロック読み込みは `@banto/admin-core` の `createSnapshotListResource`
	 * （Issue #248、`packages/admin-core/src/snapshot.svelte.ts`）に任せる。
	 * 監査ログは通知（`invalidate`）なしに行が増え、保持期間の削除で減るので、
	 * 世代の最初の応答で境界（`asOfId`）を固定し、後続のブロックに渡す
	 * （ブロックの合間の追加で重複・欠落しない）。境界の中で件数が変わったら
	 * 失効として続きを読まず、「再読み込み」で新しい世代にする。以前は
	 * `WindowedListResource` の縮小コピー（`AuditLogWindow`）をこのページ内に
	 * 持っていて、失敗がトーストでしか見えず、`{0, 0}` から回復できず、
	 * 応答しない要求に期限が無く、境界も無かった（#248）。
	 *
	 * デモモード（プレーンな vite dev/preview、バックエンドなし）では
	 * 監査ログDBそのものが存在しないため、provider が読み取り専用の見本を返し、
	 * 画面は見本である旨の注意書きだけを出す（#712。環境は見ず、
	 * isAuditLogAvailable() の否定を「見本データ」の合図に使う）。
	 */
	import { untrack } from 'svelte';
	import {
		BantoGrid,
		FilterChips,
		GridState,
		type FilterState,
		type GridColumn,
		type SortState
	} from '@banto/grid-svelte';
	import { createSnapshotListResource } from '@banto/admin-core';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import * as m from '#lib/paraglide/messages.js';
	import { formatCount } from '#lib/banto/i18n.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { roleLabel } from '#lib/banto/roleLabel.js';
	import { PageHeader, StatusBadge } from '@banto/ui';
	import {
		getAuditConfig,
		exportAuditLog,
		isAuditLogAvailable,
		listAuditLog,
		type AuditLogEntry
	} from '#lib/banto/auditLogAdmin.js';
	import {
		auditLogFiltersFromQuery,
		auditRecordScope,
		hasAuditLogQuery
	} from '#lib/banto/auditLogQuery.js';
	import { auditLogCsv } from '#lib/banto/auditLogCsv.js';
	import {
		auditActorKindLabel,
		auditResourceDetail,
		auditResourceLabel
	} from '#lib/banto/auditLogLabels.js';
	import { saveAuditCsvFile } from '#lib/banto/csvFile.js';
	import { gridMessages } from '#lib/banto/i18n.js';
	import AuditChanges from '#lib/resource/AuditChanges.svelte';
	import {
		auditDetailRest,
		auditRefusalReason,
		auditSessionFields,
		auditSessionRest,
		parseAuditChanges
	} from '#lib/resource/auditChanges.js';
	import { auditTargetHref } from '#lib/resource/auditTarget.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	const sampleData = !isAuditLogAvailable();

	const actionLabels: Record<string, string> = {
		export: m['audit.actionExport'](),
		create: m['audit.actionCreate'](),
		update: m['audit.actionUpdate'](),
		delete: m['audit.actionDelete'](),
		disable: m['audit.actionDisable'](),
		enable: m['audit.actionEnable'](),
		require_password_change: m['audit.actionRequirePasswordChange'](),
		clear_password_change: m['audit.actionClearPasswordChange'](),
		revoke: m['audit.actionRevoke'](),
		end_sessions: m['audit.actionEndSessions'](),
		login: m['audit.actionLogin'](),
		login_failed: m['audit.actionLoginFailed'](),
		logout: m['audit.actionLogout'](),
		password_reset: m['audit.actionPasswordReset'](),
		settings_change: m['audit.actionSettingsChange'](),
		firewall_change: m['audit.actionFirewallChange'](),
		denied: m['audit.actionDenied'](),
		purge: m['audit.actionPurge'](),
		restore: m['audit.actionRestore'](),
		bulk_delete: m['audit.actionBulkDelete'](),
		import: m['audit.actionImport'](),
		password_change: m['audit.actionPasswordChange'](),
		backup: m['audit.actionBackup'](),
		restore_staged: m['audit.actionRestoreStaged'](),
		restore_cancelled: m['audit.actionRestoreCancelled'](),
		restore_applied: m['audit.actionRestoreApplied'](),
		publish: m['audit.actionPublish'](),
		discard: m['audit.actionDiscard'](),
		revert: m['audit.actionRevert'](),
		unlock: m['audit.actionUnlock']()
	};

	const resultLabels: Record<string, string> = {
		ok: m['audit.resultOk'](),
		denied: m['audit.resultDenied'](),
		failed: m['audit.resultFailed']()
	};

	const originLabels: Record<string, string> = {
		tauri: m['audit.originTauri'](),
		rest: m['audit.originRest']()
	};

	function actionLabel(action: string): string {
		return actionLabels[action] ?? action;
	}

	function resultLabel(result: string): string {
		return resultLabels[result] ?? result;
	}

	function originLabel(origin: string): string {
		return originLabels[origin] ?? origin;
	}

	const columns: GridColumn<AuditLogEntry>[] = [
		{
			id: 'ts',
			header: m['audit.colTs'](),
			accessor: 'ts',
			width: 220,
			filterable: true,
			filterType: 'datetime',
			format: (value) => formatStoredDateTime(String(value))
		},
		{
			id: 'actorUsername',
			header: m['audit.colUser'](),
			accessor: (row) => row.actorUsername ?? '-',
			width: 140,
			filterable: true,
			filterType: 'text'
		},
		{
			id: 'actorRole',
			header: m['common.role'](),
			accessor: (row) => row.actorRole ?? '-',
			width: 90,
			format: (value) => roleLabel(String(value))
		},
		{
			id: 'action',
			header: m['audit.colAction'](),
			accessor: 'action',
			width: 130,
			filterable: true,
			filterType: 'text',
			format: (value) => actionLabel(String(value)),
			filterValueLabel: (value) => actionLabel(String(value))
		},
		{
			id: 'resource',
			header: m['audit.colResource'](),
			accessor: 'resource',
			width: 140,
			filterable: true,
			filterType: 'text',
			format: (value) => auditResourceLabel(String(value)),
			filterValueLabel: (value) => auditResourceLabel(String(value))
		},
		{
			id: 'entityId',
			header: m['audit.colEntityId'](),
			accessor: (row) => row.entityId ?? '-',
			width: 90,
			align: 'right',
			filterable: true,
			filterType: 'text'
		},
		{
			id: 'recordResource',
			header: m['audit.colRecordResource'](),
			accessor: (row) => auditRecordScope(row).resource,
			width: 140,
			hidden: true,
			filterable: true,
			filterType: 'text',
			format: (value) => auditResourceLabel(String(value)),
			filterValueLabel: (value) => auditResourceLabel(String(value))
		},
		{
			id: 'recordId',
			header: m['audit.colRecordId'](),
			accessor: (row) => auditRecordScope(row).id ?? '-',
			width: 90,
			hidden: true,
			filterable: true,
			filterType: 'text'
		},
		{
			id: 'origin',
			header: m['audit.colOrigin'](),
			accessor: 'origin',
			width: 110,
			format: (value) => originLabel(String(value))
		},
		{
			id: 'result',
			header: m['audit.colResult'](),
			accessor: 'result',
			width: 90,
			format: (value) => resultLabel(String(value))
		}
	];

	const gridState = new GridState<AuditLogEntry>(columns);
	// 既定ソート: 新しい記録が先頭に来るよう ts 降順（spec M14）。
	gridState.sort = [{ field: 'ts', direction: 'desc' }];
	// `?recordResource=` / `?recordId=` (the record drawer's history link): the
	// grid starts filtered, before the first fetch, so the first answer already
	// carries it. An effect below handles a later URL and removes the query.
	const initialUrl = page.url;
	gridState.filters = auditLogFiltersFromQuery(initialUrl.searchParams);

	/**
	 * 監査ログのブロック読み込み（Issue #248）。取得 1 本は
	 * `listAuditLog(params, asOfId, signal)`: 世代の最初は `asOfId: null`
	 * （サーバーが境界を決めて返す）、後続は固定した境界。境界付きの取得では
	 * サーバーは保持期間の削除を走らせない。期限（既定 30 秒）・失敗の持ち方・
	 * 世代違いの応答の破棄はリソース側が行う。リソース自身が作る失敗の文言
	 * （期限切れ・境界の食い違い・応答の形の不正）は `messages` で Paraglide の
	 * 文言に差し替える（banto #342）。
	 */
	const auditLog = createSnapshotListResource<AuditLogEntry>(
		(request, signal) =>
			listAuditLog(
				{ pagination: request.pagination, sort: request.sort, filters: request.filters },
				request.asOfId,
				signal
			),
		{
			params: { sort: gridState.sort, filters: gridState.filters },
			// A failed block is said on the page (with the reload): no toast too.
			notify: false,
			messages: {
				timeout: (ms) => m['audit.loadTimeout']({ seconds: Math.round(ms / 1000) }),
				boundaryMismatch: () => m['audit.boundaryMismatch'](),
				malformed: () => m['audit.malformedResult']()
			}
		}
	);

	// 画面に出す読み込み失敗: 失敗したままのブロックのうち、いちばん前のもの
	// （`failures` はブロック順）。失効（`expired`）は別の案内で出す。
	const loadFailure = $derived(auditLog.failures.find((failure) => failure.kind === 'error'));

	// `untrack` (spec M14, mirrors ItemsServerGrid.svelte's split-effects
	// comment): the initial load runs once on mount. The resource reads only
	// private copies of its params, but the effect must not start depending on
	// the state `ensureRange()` publishes (`loading` etc.) either. The cleanup
	// aborts whatever is still in flight when the page is left.
	$effect(() => {
		untrack(() => auditLog.ensureRange(0, 100));
		return () => {
			auditLog.dispose();
			exportController.abort();
		};
	});

	// 並べ替え・絞り込みの変更 = 新しい問い合わせ（前の行・件数・失敗は
	// 持ち越さない）。表示範囲が `{0, 0}`（0 件の後）でも先頭ブロックを取る。
	function handleParamsChange(params: { sort: SortState[]; filters: FilterState[] }): void {
		auditLog.setParams(params);
	}

	let pageEl: HTMLDivElement | undefined = $state();
	function focusGrid(): void {
		pageEl?.querySelector<HTMLElement>('[role="grid"]')?.focus();
	}

	// The query is consumed once: it is applied (initially above, or here for a
	// link to this screen while it is open) and then removed from the URL, so a
	// filter the user later clears does not come back on reload. Same rule as
	// the list's `?view=`. A newer request replaces the grid's filters and
	// supersedes any block still in flight (`setParams` starts a new query).
	$effect(() => {
		const url = page.url;
		if (!hasAuditLogQuery(url.searchParams)) return;
		untrack(() => {
			if (url !== initialUrl) {
				gridState.filters = auditLogFiltersFromQuery(url.searchParams);
				auditLog.setParams({ sort: gridState.sort, filters: gridState.filters });
			}
			const next = new URL(url.href);
			next.searchParams.delete('resource');
			next.searchParams.delete('entityId');
			next.searchParams.delete('recordResource');
			next.searchParams.delete('recordId');
			try {
				replaceState(next, page.state);
			} catch {
				// Router not ready yet: the query stays, which only means a
				// reload applies it again.
			}
		});
	});

	function handleVisibleRangeChange(range: { start: number; end: number }): void {
		auditLog.ensureRange(range.start, range.end);
	}

	// 「再読み込み」= 新しい世代（同じ問い合わせのまま新しい記録も入る）。
	// 失敗したブロックも取り直す。処理中でも押せる: 処理中の要求は中断され、
	// 新しい世代の要求に置き換わる（応答しない要求のせいで回復の手段が
	// 使えなくならない）。
	function reload(): void {
		auditLog.refresh();
	}

	// A late response must not download another user's audit log after leaving the page.
	const exportController = new AbortController();
	let exporting = $state(false);
	async function exportCsv(): Promise<void> {
		if (exporting || sampleData) return;
		exporting = true;
		const { signal } = exportController;
		try {
			const snapshot = await exportAuditLog(
				{ sort: gridState.sort, filters: gridState.filters },
				signal
			);
			if (signal.aborted) return;
			if (snapshot === null) {
				notify('error', m['audit.exportDirectoryRequired']());
				return;
			}
			const { rows, totalCount, limit } = snapshot;
			if (totalCount > limit) {
				notify(
					'error',
					m['audit.exportLimit']({ count: formatCount(totalCount), limit: formatCount(limit) })
				);
				return;
			}
			if (rows.length !== totalCount) throw new Error(m['audit.malformedResult']());
			const { path } = await saveAuditCsvFile(
				auditLogCsv(rows),
				`audit-log-${new Date().toISOString().replaceAll(':', '-')}.csv`
			);
			if (signal.aborted) return;
			notify(
				'success',
				path === null
					? m['resource.exported']({ count: rows.length })
					: m['resource.exportedToPath']({ count: rows.length, path })
			);
		} catch (err) {
			if (!signal.aborted)
				notify(
					'error',
					`${m['audit.exportFailed']()} ${err instanceof Error ? err.message : String(err)}`
				);
		} finally {
			exporting = false;
		}
	}

	// spec M14: result='denied'/'failed' の行を控えめな左ボーダーで視覚的に
	// 区別する（生色禁止・--banto-danger を使用）。BantoGrid の rowClass
	// prop が返すクラスに対して、下のスタイル内で :global() セレクタを
	// 当てている。
	// Display only: adds a left-accent highlight to whichever row is
	// currently selected, so the detail panel below reads as connected to
	// it (design.md §Phase 4 "選択行との関係が分かるレイアウト"). Reads the
	// existing `selected` state below - selection itself is unchanged.
	function auditRowClass(row: AuditLogEntry): string | undefined {
		const classes: string[] = [];
		if (row.result === 'denied' || row.result === 'failed') classes.push('audit-row-alert');
		if (selected?.id === row.id) classes.push('audit-row-selected');
		return classes.length > 0 ? classes.join(' ') : undefined;
	}

	let selected: AuditLogEntry | null = $state(null);

	function selectRow(row: AuditLogEntry): void {
		selected = row;
	}

	// #597: an `update` record with `changes` shows the field table instead of
	// the raw JSON (the rest of detail stays below); older records and other operations keep the JSON.
	const selectedChanges = $derived.by(() => parseAuditChanges(selected?.action, selected?.detail));
	const selectedSessionFields = $derived.by(() =>
		auditSessionFields(selected?.action, selected?.resource, selected?.detail)
	);
	const selectedSessionRest = $derived.by(() =>
		auditSessionRest(selected?.action, selected?.resource, selected?.detail)
	);
	const selectedReason = $derived.by(() => auditRefusalReason(selected?.action, selected?.detail));
	// #597 stage 2: the link to the record the audit record is about (none for
	// delete, an unregistered resource, or no entity id). Sample rows (demo) have
	// no link either: their entity ids do not match any record shown elsewhere (#712).
	const selectedTargetHref = $derived.by(() =>
		selected && !sampleData
			? auditTargetHref(selected.resource, selected.entityId, selected.action)
			: null
	);
	const selectedRest = $derived.by(() => auditDetailRest(selected?.detail, selected?.resource));

	const selectedDetail = $derived.by((): string | null => {
		if (!selected?.detail) return null;
		try {
			return JSON.stringify(JSON.parse(selected.detail), null, 2);
		} catch {
			return selected.detail;
		}
	});

	// --- 保持ポリシー（表示のみ・設定変更は「設定」画面で行う） -----------
	let retentionNote: string | null = $state(null);

	$effect(() => {
		void (async () => {
			try {
				const config = await getAuditConfig();
				const days =
					config.retentionDays !== null
						? m['audit.retentionDaysValue']({ days: config.retentionDays })
						: m['audit.retentionUnlimited']();
				const rows =
					config.retentionRows !== null
						? m['audit.retentionRowsValue']({ rows: formatCount(config.retentionRows) })
						: m['audit.retentionRowsUnlimited']();
				retentionNote = m['audit.retentionNote']({ days, rows });
			} catch {
				// 表示専用の補足情報なので、取得に失敗しても画面は壊さない。
				retentionNote = null;
			}
		})();
	});
</script>

<div class="page" bind:this={pageEl}>
	<div class="head">
		<PageHeader hideTitle title={m['nav.auditLog']()}>
			{#snippet actions()}
				<!-- 「再読み込み」は常に出す（#248）: 失敗からの再試行に加え、境界を固定しているので
				     新しい記録を取り込む唯一の導線。処理中でも押せる。 -->
				<button type="button" class="banto-btn banto-btn--secondary" onclick={reload}>
					{m['common.reload']()}
				</button>
				{#if !sampleData}
					<button
						class="banto-btn banto-btn--secondary"
						type="button"
						onclick={exportCsv}
						disabled={exporting}
						aria-describedby="audit-export-note"
					>
						{exporting ? m['audit.exportBusy']() : m['resource.exportCsv']()}
					</button>
					<!-- 閉じた <details> の中身は Chromium の支援技術向けの説明に入らないので、
					     ボタンの説明は折りたたみの外に置く（`hidden` でも説明には使われる）。 -->
					<span id="audit-export-note" hidden>{m['audit.exportNote']()}</span>
				{/if}
			{/snippet}
		</PageHeader>

		<!--
			見出しより後に置き、表示の順は CSS で先にする。件数は「まだ読めていない」
			「読めなかった」「0 件」を別々に出し（#248）、`null` のうちは件数を言わない。
		-->
		<p class="note summary">
			<span>{m['audit.pageDescription']()}</span>
			<span data-testid="audit-count-note">
				{#if auditLog.totalCount === null}
					{auditLog.failures.length > 0 ? m['audit.notLoadedNote']() : m['audit.loadingNote']()}
				{:else if auditLog.totalCount === 0}
					{m['audit.emptyNote']()}
				{:else}
					{m['audit.recordCountNote']({ count: formatCount(auditLog.totalCount) })}
				{/if}
			</span>
		</p>
	</div>

	{#if sampleData}
		<p class="note">{m['audit.demoNotice']()}</p>
	{/if}

	<details class="more">
		<summary>{m['audit.more']()}</summary>
		{#if retentionNote}
			<p class="note">{retentionNote}</p>
		{/if}
		<p class="note">{m['audit.reloadNote']()}</p>
		{#if !sampleData}
			<p class="note">{m['audit.exportNote']()}</p>
		{/if}
	</details>

	{#if loadFailure?.kind === 'error'}
		<div class="load-error" role="alert">
			<p>
				<strong>{m['audit.loadError']()}</strong>
				<span>{m['audit.loadErrorDesc']()}</span>
				<span class="load-error-detail">{loadFailure.error.message}</span>
			</p>
		</div>
	{/if}
	{#if auditLog.expired}
		<div class="load-error" role="alert">
			<p>{m['audit.snapshotExpired']()}</p>
		</div>
	{/if}

	<FilterChips
		state={gridState}
		messages={gridMessages()}
		onEmpty={focusGrid}
		onchange={() => handleParamsChange({ sort: gridState.sort, filters: gridState.filters })}
	/>

	<section class="grid-wrap">
		<BantoGrid
			mode="server"
			state={gridState}
			rows={auditLog.rows}
			totalRows={auditLog.totalCount ?? 0}
			{columns}
			getRowId={(row) => row.id}
			messages={gridMessages()}
			rowClass={auditRowClass}
			onRowClick={selectRow}
			onParamsChange={handleParamsChange}
			onVisibleRangeChange={handleVisibleRangeChange}
		/>
	</section>

	{#if selected}
		<section class="detail">
			<h3>{m['audit.detailHeading']({ id: selected.id })}</h3>
			<dl>
				<dt>{m['audit.colTs']()}</dt>
				<dd>{formatStoredDateTime(selected.ts)}</dd>
				<dt>{m['audit.colUser']()}</dt>
				<dd>{selected.actorUsername ?? '-'}</dd>
				<dt>{m['common.role']()}</dt>
				<dd>{selected.actorRole === null ? '-' : roleLabel(selected.actorRole)}</dd>
				<dt>{m['audit.colActorKind']()}</dt>
				<dd>{auditActorKindLabel(selected.actorKind)}</dd>
				<dt>{m['audit.colAction']()}</dt>
				<dd>{actionLabel(selected.action)}</dd>
				<dt>{m['audit.colResource']()}</dt>
				<dd>{auditResourceDetail(selected.resource)}</dd>
				<dt>{m['audit.colEntityId']()}</dt>
				<dd>
					{selected.entityId ?? '-'}
					{#if selectedTargetHref}
						<a class="open-target" href={selectedTargetHref} data-testid="audit-open-target">
							{m['audit.openTarget']()}
						</a>
					{/if}
				</dd>
				<dt>{m['audit.colOrigin']()}</dt>
				<dd>{originLabel(selected.origin)}</dd>
				<dt>{m['audit.colResult']()}</dt>
				<dd>
					<StatusBadge
						variant={selected.result === 'ok' ? 'success' : 'danger'}
						label={resultLabel(selected.result)}
					/>
				</dd>
				{#each selectedSessionFields ?? [] as field (field.label)}
					<dt>{field.label}</dt>
					<dd>{field.value}</dd>
				{/each}
				{#if selectedReason}
					<dt>{m['audit.colReason']()}</dt>
					<dd>
						{selectedReason === 'account_disabled'
							? m['audit.reasonAccountDisabled']()
							: m['audit.reasonPasswordChangeRequired']()}
					</dd>
				{/if}
			</dl>
			{#if selectedChanges}
				<h4>{m['resource.changesCaption']()}</h4>
				<AuditChanges resource={selected.resource} changes={selectedChanges} />
				{#if selectedRest}
					<h4>{m['audit.detailJson']()}</h4>
					<pre>{selectedRest}</pre>
				{/if}
			{:else if selectedSessionFields}
				{#if selectedSessionRest}
					<h4>{m['audit.detailJson']()}</h4>
					<pre>{selectedSessionRest}</pre>
				{/if}
			{:else if selectedDetail}
				<h4>{m['audit.detailJson']()}</h4>
				<pre>{selectedDetail}</pre>
			{/if}
		</section>
	{/if}
</div>

<style>
	.page {
		height: calc(100vh - var(--banto-shell-header-height) - 2.5rem);
		display: flex;
		flex-direction: column;
		min-height: 0;
		gap: var(--banto-space-2);
	}

	.note {
		flex: 0 0 auto;
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.head {
		flex: 0 0 auto;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--banto-space-2) var(--banto-space-4);
	}

	.summary {
		order: -1;
		flex: 1 1 20rem;
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--banto-space-2);
	}

	.more {
		flex: 0 0 auto;
	}

	.more summary {
		width: fit-content;
		cursor: pointer;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.more summary:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: var(--banto-border-width);
	}

	.more .note {
		margin-top: var(--banto-space-1);
	}

	.load-error {
		flex: 0 0 auto;
		padding: var(--banto-space-2) var(--banto-space-3);
		border-left: 3px solid var(--banto-danger-solid);
		border-radius: var(--banto-radius-sm);
		background: var(--banto-danger-tint);
		color: var(--banto-danger-tint-text);
		font-size: var(--banto-font-size-md);
	}

	.load-error p {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-1) var(--banto-space-2);
	}

	.load-error-detail {
		opacity: 0.8;
	}

	.grid-wrap {
		flex: 1;
		min-height: 0;
	}

	/* spec M14: BantoGrid's `rowClass` prop adds these classes to a row's outer
	   `.row` element; `:global()` is required since that element is rendered by
	   another component. The left bar is drawn on top of the first cell, so it
	   takes no width: a border on the row would shift that row's columns away
	   from the headers. A border (not a shadow or a background) stays in
	   forced colours. */
	:global(.row.audit-row-alert > :first-child::before),
	:global(.row.audit-row-selected > :first-child::before) {
		content: '';
		position: absolute;
		inset-block: 0;
		inset-inline-start: 0;
		border-inline-start: 3px solid var(--banto-danger);
		pointer-events: none;
	}

	/* Selected-row highlight (display-only, design.md §Phase 4): ties the
	   detail panel below to the row it describes. The bar takes the primary
	   hue instead of danger. */
	:global(.row.audit-row-selected) {
		background: color-mix(in srgb, var(--banto-primary) 10%, transparent);
	}

	:global(.row.audit-row-selected > :first-child::before) {
		border-inline-start-color: var(--banto-primary);
	}

	/* The selected tint is gone in forced colours: keep its bar apart. A failed
	   row is also named in the result column. */
	@media (forced-colors: active) {
		:global(.row.audit-row-selected > :first-child::before) {
			border-inline-start-color: Highlight;
		}
	}

	/* Detail panel (design.md §Phase 4 "選択行との関係が分かるレイアウト"):
	   a primary-accent top border visually connects it to the highlighted
	   row above, in the same surface/radius/shadow language as SurfaceCard. */
	.detail {
		flex: 0 0 auto;
		max-height: 40%;
		overflow-y: auto;
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-top: 3px solid var(--banto-primary);
		border-radius: var(--banto-radius-lg);
		box-shadow: var(--banto-shadow-sm);
		padding: var(--banto-space-4) var(--banto-space-5);
	}

	.detail h3 {
		margin: 0 0 var(--banto-space-3);
		font-size: var(--banto-font-size-md);
	}

	.open-target {
		margin-inline-start: var(--banto-space-2);
	}
	.detail h4 {
		margin: var(--banto-space-3) 0 var(--banto-space-2);
		font-size: var(--banto-font-size-md);
		color: var(--banto-text-muted);
	}

	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: var(--banto-space-1) var(--banto-space-4);
		margin: 0;
		font-size: var(--banto-font-size-md);
	}

	dt {
		color: var(--banto-text-muted);
	}

	dd {
		margin: 0;
	}

	pre {
		margin: 0;
		padding: var(--banto-space-3);
		background: var(--banto-bg);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius);
		font-size: var(--banto-font-size-sm);
		white-space: pre-wrap;
		word-break: break-word;
	}
</style>
