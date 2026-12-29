<script lang="ts">
	/**
	 * パスワード変更の強制（#1351）。印のあるアカウントに出すのはこの画面だけで、
	 * できるのは変更とログアウトだけ（サーバーがほかを断る）。`(app)` の外なので、
	 * シェルも設定の読み込みも始まらない。出入りは `+page.ts` が決める。
	 */
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { getAuthProvider, getSessionController, notify, resolveSettled } from '@banto/admin-core';
	import { Button } from '@banto/ui';
	import * as m from '#lib/paraglide/messages.js';
	import { isLeavingForLogin, logoutAndLeave } from '#lib/banto/logout.svelte.js';
	import { notifyLogoutOutcome } from '#lib/banto/logoutNotice.js';
	import { isNavigationSettled } from '#lib/banto/navigationSettled.svelte.js';
	import { checkNewPassword, passwordChangeRequired } from '#lib/banto/passwordChange.js';
	import AuthFrame from '#lib/components/AuthFrame.svelte';
	import PasswordChangeFields from '#lib/components/PasswordChangeFields.svelte';

	let { data } = $props();

	const controller = getSessionController();

	let currentPassword = $state('');
	let newPassword = $state('');
	let newPasswordConfirm = $state('');
	let error: string | null = $state(null);
	let changing = $state(false);
	let loggingOut = $state(false);

	// The form belongs to the session the guard confirmed. While another one is
	// being confirmed (another tab logged in as somebody else) it is not on
	// screen: what was typed must not reach that account, which can have the
	// same temporary password.
	const live = $derived(
		controller.snapshot.status === 'active' &&
			controller.snapshot.generation === data.sessionGeneration &&
			passwordChangeRequired(controller.snapshot.identity)
	);

	// The session moved under this screen (it ended, another tab logged in, the
	// password was changed elsewhere): re-run the guard, which decides where to
	// go. Same conditions as wiring ① of `(app)/+layout.svelte`. Not during our
	// own change or logout - those leave by themselves.
	let requestedFor = '';
	$effect(() => {
		const snapshot = controller.snapshot;
		if (live || changing || isLeavingForLogin() || !isNavigationSettled()) return;
		const key = `${snapshot.generation}:${passwordChangeRequired(snapshot.identity)}`;
		if (requestedFor !== key) {
			requestedFor = key;
			void refreshAll();
		}
	});

	// Nothing typed here is kept for another session.
	$effect(() => {
		if (live) return;
		currentPassword = '';
		newPassword = '';
		newPasswordConfirm = '';
		error = null;
	});

	let formEl: HTMLFormElement | undefined = $state();
	$effect(() => {
		formEl?.querySelector('input')?.focus();
	});

	async function submit(event: SubmitEvent): Promise<void> {
		event.preventDefault();
		if (!live || changing) return;
		error = checkNewPassword(newPassword, newPasswordConfirm);
		if (error) return;
		const provider = getAuthProvider();
		if (!provider.changePassword) {
			error = m['settings.passwordChangeUnsupported']();
			return;
		}
		changing = true;
		try {
			const result = await provider.changePassword(currentPassword, newPassword, {
				expectRevision: data.credentialRevision
			});
			if (result.superseded) {
				// Nothing was sent: the credential is no longer the one this form
				// was shown for. Find out whose it is.
				currentPassword = '';
				newPassword = '';
				newPasswordConfirm = '';
				await resolveSettled(controller, { cause: 'signal' });
				await refreshAll();
				return;
			}
			if (!result.success) {
				if (live) error = result.error ?? m['settings.passwordChangeFailed']();
				return;
			}
			notify('success', m['settings.passwordChanged']());
			// Read the session again (only the controller writes "who is signed
			// in"), then leave. The guards on the way decide from what it says:
			// still unconfirmed is their retryable error page.
			await resolveSettled(controller, { cause: 'signal' });
			await goto(resolve(`/`), { replaceState: true });
		} finally {
			changing = false;
		}
	}

	async function logout(): Promise<void> {
		loggingOut = true;
		try {
			await logoutAndLeave(() => goto(resolve(`login`)), { notify: notifyLogoutOutcome });
		} finally {
			loggingOut = false;
		}
	}
</script>

<AuthFrame>
	{#if live}
		<form bind:this={formEl} onsubmit={submit}>
			<h1>{m['auth.changeRequiredTitle']()}</h1>
			<p class="note">{m['auth.changeRequiredReason']()}</p>

			<p class="note">
				{m['common.username']()}: <strong>{controller.snapshot.identity?.id}</strong>
			</p>

			<PasswordChangeFields bind:currentPassword bind:newPassword bind:newPasswordConfirm />

			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}

			<Button type="submit" variant="primary" loading={changing}>
				{m['settings.changePassword']()}
			</Button>
			<button
				type="button"
				class="banto-btn banto-btn--ghost logout"
				onclick={logout}
				disabled={changing || loggingOut}
			>
				{m['shell.logout']()}
			</button>
		</form>
	{:else}
		<p class="note" role="status">{m['app.checkingSession']()}</p>
	{/if}
</AuthFrame>

<style>
	form {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	h1 {
		margin: 0;
		text-align: center;
		font-size: var(--banto-font-size-xl);
		font-feature-settings: 'palt';
		text-wrap: balance;
	}

	.note {
		margin: 0;
		text-align: center;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		text-wrap: pretty;
	}

	.error {
		margin: 0;
		text-align: center;
		color: var(--banto-danger);
		font-size: var(--banto-font-size-sm);
	}

	.note strong {
		color: var(--banto-text);
		overflow-wrap: anywhere;
	}

	.logout {
		justify-content: center;
	}
</style>
