<script lang="ts">
	/**
	 * アカウントカテゴリ（choiapp-feedback-2026-09 §3）: パスワード変更 /
	 * 自動ログイン。`+page.svelte` の `<section id="account">` ラッパーから
	 * 描画される（settings-split refactor: markup/state/CSS の移動のみ、
	 * 挙動は変えない）。
	 *
	 * `authSettingsStore`（authSettingsStore.svelte.ts）は
	 * SecuritySection.svelte と共有する - このセクションは自動ログインの
	 * 表示にだけ読み、有効化/無効化後は `load()` で再取得するのみ（disable
	 * mode 自体の draft/保存は SecuritySection が所有）。
	 */
	import { KeyRound } from '@lucide/svelte';
	import { getAuthProvider } from '@banto/admin-core';
	import { PasswordInput, UnsavedChangesNotice } from '@banto/forms';
	import { passwordInputMessages } from '#lib/banto/i18n.js';
	import * as m from '#lib/paraglide/messages.js';
	import { Button, SurfaceCard } from '@banto/ui';
	import { sessionStore } from '#lib/session.svelte.js';
	import { isAdmin } from '#lib/permissions.js';
	import { enableAutologin, disableAutologin } from '#lib/banto/authAdmin.js';
	import { guardUnsavedChanges } from '#lib/unsavedChanges.js';
	import { errorMessage, tauri } from './shared';
	import { authSettingsStore } from './authSettingsStore.svelte';
	import ResourceLoadError from '#lib/resource/ResourceLoadError.svelte';
	import ResourceLoadFailure from '#lib/resource/ResourceLoadFailure.svelte';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	// Ids for the password boxes' sibling labels (a wrapping <label> would take the eye button's name).
	const uid = $props.id();

	// Optional on `AuthProvider` (spec §3.3): older/custom providers may not
	// implement it, in which case the section below shows a note instead of
	// the form (all three built-in providers - demo/Tauri/HTTP - do
	// implement it, demo's just always fails with a fixed message).
	const changePassword = getAuthProvider().changePassword;

	let currentPassword = $state('');
	let newPassword = $state('');
	let newPasswordConfirm = $state('');
	let passwordError: string | null = $state(null);
	let changingPassword = $state(false);

	// Issue #214: an unsubmitted replacement password. The current password
	// only authenticates the change; autofilling it is not an unsaved edit.
	// Guard only while the form is actually shown (same conditions as the
	// markup below). A failed
	// change keeps the fields, so the marker stays; a successful one clears
	// them. (The Tauri-only autologin form below is not guarded yet.)
	const passwordFormShown = $derived(
		!sessionStore.publicViewer && !sessionStore.authDisabled && !!changePassword
	);
	const passwordDirty = $derived(
		passwordFormShown && (newPassword !== '' || newPasswordConfirm !== '')
	);
	const passwordGuard = guardUnsavedChanges({
		isDirty: () => passwordDirty,
		isSaving: () => changingPassword
	});

	/** The "discard" button: clear the typed password fields. */
	function discardPasswordDraft(): void {
		currentPassword = '';
		newPassword = '';
		newPasswordConfirm = '';
		passwordError = null;
	}

	async function submitChangePassword(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		passwordError = null;

		if (newPassword.length < 8) {
			passwordError = m['auth.passwordTooShort']();
			return;
		}
		if (newPassword !== newPasswordConfirm) {
			passwordError = m['auth.passwordMismatch']();
			return;
		}
		if (!changePassword) return;

		changingPassword = true;
		try {
			const result = await changePassword(currentPassword, newPassword);
			if (result.success) {
				currentPassword = '';
				newPassword = '';
				newPasswordConfirm = '';
				notify('success', m['settings.passwordChanged']());
			} else {
				passwordError = result.error ?? m['settings.passwordChangeFailed']();
			}
		} finally {
			changingPassword = false;
		}
	}

	let autologinUsername = $state('');
	let autologinPassword = $state('');
	let enablingAutologin = $state(false);
	let disablingAutologin = $state(false);

	async function submitEnableAutologin(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		enablingAutologin = true;
		try {
			await enableAutologin(autologinUsername, autologinPassword);
			autologinPassword = '';
			notify('success', m['settings.autologinEnabledToast']());
			await authSettingsStore.load();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			enablingAutologin = false;
		}
	}

	async function submitDisableAutologin(): Promise<void> {
		disablingAutologin = true;
		try {
			await disableAutologin();
			notify('success', m['settings.autologinDisabledToast']());
			await authSettingsStore.load();
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			disablingAutologin = false;
		}
	}
</script>

<div class="settings-grid">
	<SurfaceCard>
		<div class="card-head">
			<KeyRound size={20} aria-hidden="true" />
			<div>
				<h3>{m['settings.passwordHeading']()}</h3>
				<p>{m['settings.passwordDesc']()}</p>
			</div>
		</div>
		{#if sessionStore.publicViewer}
			<!-- viewer-public-plan §3.1-6 (ADR-0012): "change-password は失敗
			     する（users に行が無い）" - this page is not in the
			     public-viewer nav allowlist so it should be unreachable
			     anyway; hide the account UI here too as a second line of
			     defense (belt-and-braces). -->
		{:else if sessionStore.authDisabled}
			<p class="note">
				{m['settings.passwordChangeUnavailableAuth']()}
			</p>
		{:else if changePassword}
			<form onsubmit={submitChangePassword}>
				<div class="banto-field banto-field--stacked">
					<PasswordInput
						id="{uid}-pw-1"
						class="banto-field-control"
						placeholder=" "
						bind:value={currentPassword}
						autocomplete="current-password"
						messages={passwordInputMessages()}
					/>
					<label class="banto-field-label" for="{uid}-pw-1">
						{m['settings.currentPassword']()}
					</label>
				</div>
				<div class="banto-field banto-field--stacked">
					<PasswordInput
						id="{uid}-pw-2"
						class="banto-field-control"
						placeholder=" "
						bind:value={newPassword}
						autocomplete="new-password"
						messages={passwordInputMessages()}
					/>
					<label class="banto-field-label" for="{uid}-pw-2">
						{m['common.newPasswordMinLabel']()}
					</label>
				</div>
				<div class="banto-field banto-field--stacked">
					<PasswordInput
						id="{uid}-pw-3"
						class="banto-field-control"
						placeholder=" "
						bind:value={newPasswordConfirm}
						autocomplete="new-password"
						messages={passwordInputMessages()}
					/>
					<label class="banto-field-label" for="{uid}-pw-3">
						{m['settings.newPasswordConfirm']()}
					</label>
				</div>

				{#if passwordError}
					<p class="error">{passwordError}</p>
				{/if}

				<Button type="submit" variant="primary" loading={changingPassword}>
					{m['settings.changePassword']()}
				</Button>
				{#if passwordGuard.pending}
					<div class="save-row">
						<button
							type="button"
							class="banto-btn banto-btn--ghost"
							onclick={discardPasswordDraft}
							disabled={changingPassword}
						>
							{m['unsaved.discard']()}
						</button>
						<UnsavedChangesNotice pending label={m['unsaved.notice']()} />
					</div>
				{/if}
			</form>
		{:else}
			<p class="note">{m['settings.passwordChangeUnsupported']()}</p>
		{/if}
	</SurfaceCard>

	{#if tauri && isAdmin(sessionStore.role)}
		<SurfaceCard>
			<div class="card-head">
				<KeyRound size={20} aria-hidden="true" />
				<div>
					<h3>{m['settings.autologinHeading']()}</h3>
					<p>{m['settings.autologinDesc']()}</p>
				</div>
			</div>

			{#if sessionStore.authDisabled}
				<p class="note">{m['settings.autologinUnneeded']()}</p>
			{:else if !authSettingsStore.value}
				<!-- Issue #1326: not read is not "disabled". -->
				{#if authSettingsStore.error}
					<ResourceLoadFailure
						error={authSettingsStore.error}
						onReload={() => void authSettingsStore.load()}
					/>
				{:else}
					<p class="note" role="status">{m['common.loading']()}</p>
				{/if}
			{:else}
				{#if authSettingsStore.error}
					<ResourceLoadError
						error={authSettingsStore.error}
						onReload={() => void authSettingsStore.load()}
					/>
				{/if}
				<p class="status">
					{m['settings.statusLabel']()}
					<strong>
						{authSettingsStore.value?.autologinEnabled
							? m['settings.autologinEnabledWith']({
									username: authSettingsStore.value.autologinUsername ?? ''
								})
							: m['settings.autologinStatusDisabled']()}
					</strong>
				</p>

				{#if authSettingsStore.value?.autologinEnabled}
					<Button variant="secondary" onclick={submitDisableAutologin} loading={disablingAutologin}>
						{m['settings.autologinDisable']()}
					</Button>
				{:else}
					<form onsubmit={submitEnableAutologin}>
						<label class="banto-field">
							<input
								class="banto-field-control"
								type="text"
								placeholder=" "
								bind:value={autologinUsername}
								autocomplete="username"
							/>
							<span class="banto-field-label">{m['common.username']()}</span>
						</label>
						<div class="banto-field">
							<PasswordInput
								id="{uid}-pw-4"
								class="banto-field-control"
								placeholder=" "
								bind:value={autologinPassword}
								autocomplete="current-password"
								messages={passwordInputMessages()}
							/>
							<label class="banto-field-label" for="{uid}-pw-4">{m['common.password']()}</label>
						</div>
						<Button type="submit" variant="primary" loading={enablingAutologin}>
							{m['settings.autologinEnable']()}
						</Button>
					</form>
				{/if}

				<p class="note">
					{m['settings.autologinNote']()}
				</p>
			{/if}
		</SurfaceCard>
	{/if}
</div>
