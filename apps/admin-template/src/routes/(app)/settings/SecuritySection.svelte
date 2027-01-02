<script lang="ts">
	/**
	 * セキュリティカテゴリ（choiapp-feedback-2026-09 §3）: 認証を無効化（M11の
	 * escape hatch 含む）。`+page.svelte` の `<section id="security">`
	 * ラッパー（Tauri かつ管理可）から描画される（settings-split refactor:
	 * markup/state/CSS の移動のみ、挙動は変えない）。
	 *
	 * このセクションは `authSettingsStore`（authSettingsStore.svelte.ts、
	 * AccountSection.svelte / ConnectivitySection.svelte とも共有）を実際に
	 * モードを変更する唯一のコントロールとして持つ。初期ロード effect は
	 * settings-routes step 2（Copilot review on PR #198）で
	 * `settings/+layout.svelte` へ移した（`/settings/account` 等への直接
	 * 遷移でもこの値が要るため）- エラー表示は下の `authSettingsStore.error`
	 * を直接読む。`disabledDraft`/`disabledRoleDraft` は `authSettingsStore.value`
	 * が変わるたび（このセクション自身の保存でも、AccountSection の自動ログイン
	 * 操作による再取得でも）下の `$effect` で再同期する - 元の単一
	 * `applyAuthSettingsToDrafts()` が両方を同時に更新していたのと同じ結合を
	 * 保つため。
	 */
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { ShieldAlert } from '@lucide/svelte';
	import { UnsavedChangesNotice } from '@banto/forms';
	import * as m from '#lib/paraglide/messages.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import { Button, SurfaceCard } from '@banto/ui';
	import {
		applyAuthSettings,
		getPermissionCatalog,
		type UserPermission
	} from '#lib/banto/authAdmin.js';
	import { isAdmin, type Role } from '#lib/permissions.js';
	import { navItems, resolveAppPath } from '#lib/navigation.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { toastStore } from '#lib/toast.svelte.js';
	import { guardUnsavedChanges } from '#lib/unsavedChanges.js';
	import { errorMessage } from './shared';
	import { authSettingsStore } from './authSettingsStore.svelte';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { ValueRead } from '#lib/resource/valueRead.svelte.js';
	import {
		draftFromSaved,
		permissionDescription,
		permissionLabel,
		permissionsDirty,
		permissionsToSend,
		showPermissionsField,
		withPermission
	} from './disabledPermissions';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	const authDisabledRoleOptions: { value: Role; label: string }[] = [
		{ value: 'admin', label: m['role.admin']() },
		{ value: 'editor', label: m['role.editor']() },
		{ value: 'viewer', label: m['role.viewer']() }
	];

	let disabledDraft = $state(false);
	let disabledRoleDraft = $state<Role>('admin');
	let applyingAuth = $state(false);

	// Issue #697 PR-2b: the permissions login-not-required mode's session holds.
	// The vocabulary is the app's catalog (empty for the template -> no field).
	// `null` = not loaded, failed, or not asked: only an admin can read it (the
	// escape hatch's non-admin session never sees the field). A save then sends
	// no `permissions`, i.e. leaves them as they are.
	const catalogRead = new ValueRead(getPermissionCatalog);
	const catalog = $derived(catalogRead.value);
	let permissionsDraft = $state<UserPermission[]>([]);

	/** An app's message key -> its text; a key the app has no message for gives `undefined` (the label falls back to the permission key). */
	function lookupMessage(messageKey: string): string | undefined {
		const message = (m as unknown as Record<string, (() => string) | undefined>)[messageKey];
		return typeof message === 'function' ? message() : undefined;
	}

	onMount(() => {
		if (isAdmin(sessionStore.role)) void catalogRead.load();
	});

	// The draft follows the saved value (and the catalog once it arrives; the
	// field is not shown before that, so no edit can be lost to this).
	$effect(() => {
		const value = authSettingsStore.value;
		if (value && catalog) permissionsDraft = draftFromSaved(value.disabledPermissions, catalog);
	});

	// Keep the disable-mode drafts in sync with the shared AuthSettings value
	// whenever it changes (see module doc comment above).
	$effect(() => {
		const value = authSettingsStore.value;
		if (value) {
			disabledDraft = value.disabled;
			disabledRoleDraft = value.disabledRole;
		}
	});

	// Issue #214: drafts differ from the saved AuthSettings. While the value
	// is not loaded (`null`) there is nothing to compare, so never unsaved.
	// A successful save re-syncs the drafts to the new value (see
	// `saveAuthSettings`), so this turns false; a failed save leaves both as
	// they were, so the unsaved marker stays.
	const dirty = $derived.by(() => {
		const value = authSettingsStore.value;
		return (
			value !== null &&
			(disabledDraft !== value.disabled ||
				disabledRoleDraft !== value.disabledRole ||
				permissionsDirty(permissionsDraft, value.disabledPermissions, catalog))
		);
	});
	const guard = guardUnsavedChanges({ isDirty: () => dirty, isSaving: () => applyingAuth });
	// ADR-0034 §6: a login can be required only once an administrator account
	// that can log in exists (the server refuses the save otherwise). While
	// the mode is on and there is none, the switch cannot be turned off; the
	// note below says why and points at user management - where this app has
	// that screen (a derived app without it creates the account with
	// `banto-serve create-admin`).
	const needsAdminAccount = $derived(
		authSettingsStore.value?.disabled === true && authSettingsStore.value.hasAdminAccount === false
	);
	const usersNav = navItems.find((item) => (item.path as string) === '/users');
	// Owner review on PR #232: without the saved AuthSettings the drafts are
	// placeholders with nothing to compare against - an edit could never be
	// detected as unsaved - so they stay disabled until it loads (retry below).
	const editable = $derived(authSettingsStore.value !== null);

	/** Put the drafts back to the saved AuthSettings (the "discard" button, and after a save). */
	function resetDraftsToSaved(): void {
		const value = authSettingsStore.value;
		if (!value) return;
		disabledDraft = value.disabled;
		disabledRoleDraft = value.disabledRole;
		permissionsDraft = catalog ? draftFromSaved(value.disabledPermissions, catalog) : [];
	}

	async function saveAuthSettings(): Promise<void> {
		if (disabledDraft) {
			const confirmed = await confirmAction({
				title: m['settings.authDisableConfirmTitle'](),
				message: m['settings.authDisableConfirm'](),
				confirmLabel: m['settings.authDisableConfirmSubmit'](),
				danger: true
			});
			if (!confirmed) return;
		}

		applyingAuth = true;
		try {
			// `permissions` only when the field is shown and changed; otherwise the
			// server leaves them as they are.
			const saved = authSettingsStore.value?.disabledPermissions ?? [];
			authSettingsStore.value = await applyAuthSettings(
				disabledDraft,
				disabledRoleDraft,
				permissionsToSend(permissionsDraft, saved, catalog)
			);
			// Not `notify`: saving this can itself change who the session is
			// (authentication off/on), and the result must still be told.
			toastStore.push('success', m['settings.authSettingsUpdated']());
			// Issue #214: the save is done - clear the unsaved state NOW, not
			// after `refreshAll()` below. Its `guardCategory` redirect (when
			// セキュリティ is no longer visible) goes through `beforeNavigate`,
			// and a still-pending guard would prompt on it. Drafts are synced
			// here directly instead of waiting for the re-sync effect above.
			resetDraftsToSaved();
			applyingAuth = false;

			// Copilot review on PR #198: `settings/+layout.ts`'s visible-category
			// snapshot (`categories`) is computed once from `sessionStore.authDisabled`
			// at load time and does NOT rerun on its own - left stale, a non-admin
			// whose auth was just re-enabled would keep seeing the セキュリティ
			// category in the nav (or the opposite: re-disabling it wouldn't restore
			// it) until some unrelated navigation happened to reload the layout.
			// `refreshAll()` reruns every load() in the hierarchy -
			// `(app)/+layout.ts` (the SessionController confirms the session again:
			// the Rust side now answers `kind: 'local'` or `'account'`) ->
			// `settings/+layout.ts` (categories, from `sessionStore.authDisabled`,
			// which is derived from that confirmation) -> this route's own
			// `+page.ts` (`guardCategory`, redirecting away if セキュリティ is no
			// longer visible) - the same chain a fresh navigation to this URL would
			// trigger. Issue #260 (S-61): `authDisabled` is no longer assigned here
			// from the save's answer; it follows the confirmed session only, so a
			// stale answer can never set it.
			await refreshAll();
		} catch (err) {
			// 排他違反（LANアクセス有効中の有効化など）はサーバ側の日本語メッセージ
			// (kind: 'other') をそのままトーストに出す（spec M11）。
			notify('error', errorMessage(err));
		} finally {
			applyingAuth = false;
		}
	}
</script>

<div class="settings-grid">
	<div class="danger-card">
		<SurfaceCard>
			<div class="card-head card-head--danger">
				<ShieldAlert size={20} aria-hidden="true" />
				<div>
					<h3>{m['settings.authDisableHeading']()}</h3>
					<p>{m['settings.authDisableDesc']()}</p>
				</div>
			</div>

			<!-- Issue #1326: never read (or refused) - no field or save button
			     drawn from placeholders. -->
			{#if authSettingsStore.value === null && authSettingsStore.error}
				<ResourceLoadFailure
					error={authSettingsStore.error}
					onReload={() => void authSettingsStore.load()}
				/>
			{:else}
				{#if authSettingsStore.error}
					<ResourceLoadError
						error={authSettingsStore.error}
						onReload={() => void authSettingsStore.load()}
					/>
				{/if}

				<label class="banto-switch-field">
					<input
						type="checkbox"
						role="switch"
						class="banto-switch"
						bind:checked={disabledDraft}
						disabled={!editable || needsAdminAccount}
						aria-describedby={needsAdminAccount ? 'auth-needs-admin-account' : undefined}
					/>
					{m['settings.authDisableToggle']()}
				</label>
				{#if needsAdminAccount}
					<p id="auth-needs-admin-account" class="note">
						{m['settings.authRequireLoginNeedsAdmin']()}
						{#if usersNav}
							<a href={resolveAppPath(usersNav.path)}>
								{m['settings.authRequireLoginOpenUsers']()}
							</a>
						{:else}
							{m['settings.authRequireLoginUseCli']()}
						{/if}
					</p>
				{/if}

				<div class="server-fields">
					<label class="banto-field banto-field--stacked">
						<select
							class="banto-field-control"
							bind:value={disabledRoleDraft}
							disabled={!editable || !disabledDraft}
						>
							{#each authDisabledRoleOptions as option (option.value)}
								<option value={option.value}>{option.label}</option>
							{/each}
						</select>
						<span class="banto-field-label">{m['settings.startupRole']()}</span>
					</label>
				</div>

				{#if catalogRead.error && !catalog}
					<ResourceLoadFailure error={catalogRead.error} onReload={() => void catalogRead.load()} />
				{:else if catalog && showPermissionsField(catalog)}
					<fieldset class="perm-fields" aria-describedby="auth-disabled-permissions-desc">
						<legend>{m['settings.authDisabledPermissionsHeading']()}</legend>
						<p id="auth-disabled-permissions-desc" class="note">
							{m['settings.authDisabledPermissionsDesc']()}
						</p>
						{#each catalog as entry (entry.key)}
							{const description = $derived(permissionDescription(entry, lookupMessage))}
							<label class="perm-option">
								<input
									type="checkbox"
									checked={permissionsDraft.includes(entry.key)}
									disabled={!editable || !disabledDraft || applyingAuth}
									onchange={(event) =>
										(permissionsDraft = withPermission(
											permissionsDraft,
											catalog ?? [],
											entry.key,
											event.currentTarget.checked
										))}
								/>
								<span>
									{permissionLabel(entry, lookupMessage)}
									{#if description}<small class="perm-desc">{description}</small>{/if}
								</span>
							</label>
						{/each}
					</fieldset>
				{/if}

				<p class="note">{m['settings.explicitSaveHint']()}</p>
				<div class="save-row">
					<Button
						variant="primary"
						onclick={saveAuthSettings}
						loading={applyingAuth}
						disabled={!editable}
					>
						{m['settings.saveAndApply']()}
					</Button>
					{#if dirty}
						<button
							type="button"
							class="banto-btn banto-btn--ghost"
							onclick={resetDraftsToSaved}
							disabled={applyingAuth}
						>
							{m['unsaved.discard']()}
						</button>
					{/if}
					<UnsavedChangesNotice pending={guard.pending} label={m['unsaved.notice']()} />
				</div>

				{#if authSettingsStore.value}
					<p class="status">
						{m['settings.statusLabel']()}
						<strong>
							{authSettingsStore.value.disabled
								? m['settings.authDisabledOn']()
								: m['settings.authDisabledOff']()}
						</strong>
					</p>
				{/if}

				<p class="note warning">
					{m['settings.authDisableNote']()}
				</p>
			{/if}
		</SurfaceCard>
	</div>
</div>
