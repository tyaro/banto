<script lang="ts">
	/**
	 * 資料のフォルダ（設定 `documents.dir`、Issue #1071 後半・ADR-0040）。
	 * 手元の PDF を別窓で開く機能の元のフォルダを、管理者がデスクトップで決める。
	 * 保存の前に Rust 側（`documents_dir_set`）が「絶対パスで、存在するフォルダか」を
	 * 確かめ、だめなら保存せず理由の符号を返す（文言はここ、conventions §13）。
	 * LAN のブラウザには出さない（設定を書く REST の口が無い）。呼び出し側
	 * （data/+page.svelte）が desktop かつ管理者のときだけ描く。
	 */
	import { onMount } from 'svelte';
	import { FolderOpen } from '@lucide/svelte';
	import { Button, SurfaceCard } from '@banto/ui';
	import { isProviderError, type ProviderError } from '@banto/admin-core';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { toLoadError } from '#lib/resource/loadFailure.js';
	import * as m from '#lib/paraglide/messages.js';
	import {
		getDocumentsDir,
		setDocumentsDir,
		type DocumentsDirRefusal
	} from '#lib/banto/documentsDir.js';
	import { errorMessage } from './shared';

	let dir = $state('');
	let loading = $state(true);
	// Issue #1326: a failed read draws no field or save button.
	let loadError = $state<ProviderError | null>(null);
	let saving = $state(false);
	let saved = $state('');
	let problem = $state('');

	function refusalText(code: DocumentsDirRefusal): string {
		return code === 'not-absolute'
			? m['settings.documentsDirNotAbsolute']()
			: m['settings.documentsDirRootUnavailable']();
	}

	function failureText(error: unknown): string {
		if (isProviderError(error) && error.body.kind === 'unauthorized') {
			return m['settings.documentsDirSignInAgain']();
		}
		return errorMessage(error);
	}

	// The retry can be pressed again while a read is in flight: only the latest
	// one may write, so a late answer never replaces what was typed since.
	let latestLoad = 0;

	async function load(): Promise<void> {
		const ticket = ++latestLoad;
		loading = true;
		try {
			const value = await getDocumentsDir();
			if (ticket !== latestLoad) return;
			dir = value;
			loadError = null;
		} catch (error) {
			if (ticket !== latestLoad) return;
			loadError = toLoadError(error);
		}
		loading = false;
	}

	onMount(() => {
		void load();
	});

	async function save(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (saving || loading || loadError) return;
		saving = true;
		saved = '';
		problem = '';
		try {
			const answer = await setDocumentsDir(dir);
			if (answer.result === 'saved') {
				dir = answer.dir;
				saved = answer.dir
					? m['settings.documentsDirSaved']()
					: m['settings.documentsDirSavedOff']();
			} else {
				problem = refusalText(answer.result);
			}
		} catch (error) {
			problem = failureText(error);
		} finally {
			saving = false;
		}
	}
</script>

<SurfaceCard>
	<div class="card-head">
		<FolderOpen size={20} aria-hidden="true" />
		<div>
			<h3>{m['settings.documentsDirHeading']()}</h3>
			<p>{m['settings.documentsDirDesc']()}</p>
		</div>
	</div>
	{#if loadError}
		<ResourceLoadFailure error={loadError} onReload={() => void load()} />
	{:else}
		<form onsubmit={save}>
			<label class="banto-field banto-field--stacked">
				<input
					class="banto-field-control"
					type="text"
					bind:value={dir}
					disabled={loading || saving}
					autocomplete="off"
					spellcheck="false"
					aria-invalid={problem ? 'true' : undefined}
					aria-describedby={problem
						? 'documents-dir-hint documents-dir-problem'
						: 'documents-dir-hint'}
					oninput={() => {
						saved = '';
						problem = '';
					}}
				/>
				<span class="banto-field-label">{m['settings.documentsDirLabel']()}</span>
			</label>
			<p id="documents-dir-hint" class="note">{m['settings.documentsDirHint']()}</p>
			{#if problem}
				<p id="documents-dir-problem" class="error" role="alert">{problem}</p>
			{/if}
			<div class="save-row">
				<Button type="submit" variant="primary" loading={saving} disabled={loading}>
					{m['settings.documentsDirSave']()}
				</Button>
			</div>
			{#if saved}<p class="note" role="status">{saved}</p>{/if}
		</form>
	{/if}
</SurfaceCard>
