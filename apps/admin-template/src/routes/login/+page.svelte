<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { getAuthProvider, notify } from '@banto/admin-core';
	import * as m from '#lib/paraglide/messages.js';
	import { deviceGrant } from '#lib/banto/deviceGrant.js';
	import { bantoReady, getBantoMode } from '#lib/banto/setup.js';
	import { Button, SurfaceCard } from '@banto/ui';
	import { PasswordInput } from '@banto/forms';
	import { passwordInputMessages } from '#lib/banto/i18n.js';
	import { loginBrand } from '#lib/banto/loginBrand.js';
	import AuthFrame from '#lib/components/AuthFrame.svelte';

	// Ids for the password boxes' sibling labels (a wrapping <label> would take the eye button's name).
	const uid = $props.id();

	// There is one form: the login form. An app has no first-run setup
	// (ADR-0034 §5) - a new database is entered without a login (the desktop
	// window never shows this page then), and accounts are created from user
	// management. Nothing is rendered until `status()` has answered, so the
	// form does not appear and then grow a "continue as viewer" button.
	let ready = $state(false);

	let username = $state('');
	let password = $state('');
	let error: string | null = $state(null);
	let submitting = $state(false);

	// "ログイン状態を保持する" (spec M11 "LAN Remember me"): only meaningful
	// for a LAN browser client (`createHttpAuthProvider` switches its token's
	// storage between sessionStorage/localStorage based on this flag). Inside
	// the Tauri webview a session already lives exactly as long as the window
	// does, and the plain-browser demo provider has no persistence story at
	// all - showing the checkbox there would offer a choice that does
	// nothing, so it's gated on `getBantoMode() === 'server'`. Set once
	// `bantoReady` resolves (below) - `getBantoMode()` reads the real
	// environment only after that probe finishes, same as `mode`.
	let showRemember = $state(false);
	let remember = $state(false);

	// The demo-credentials panel only applies where those credentials
	// actually work (plain-browser demo mode) - on a Tauri/LAN login they
	// would be misleading noise.
	let showDemoNote = $state(false);

	// "閲覧のみで続ける" (viewer-public-plan §3.1-6, ADR-0012): LAN browser
	// only (`server` mode, same gate as `showRemember`) - a Tauri window has
	// no LAN-facing viewer-public surface (M11 already covers "no login in
	// this window") and the plain-browser demo has no backend to mint a
	// token from. Set once `status()` resolves below.
	let showContinueAsViewer = $state(false);

	$effect(() => {
		void (async () => {
			await bantoReady; // provider selection (spec §11.1's three-way probe) must finish first
			showRemember = getBantoMode() === 'server';
			showDemoNote = getBantoMode() === 'demo';
			// `status()` is optional on an `AuthProvider` (spec §3.3); without
			// it there is no grant to offer.
			const status = await getAuthProvider().status?.();
			showContinueAsViewer =
				getBantoMode() === 'server' &&
				status?.grants?.publicViewer === true &&
				!deviceGrant(status);
			ready = true;
		})();
	});

	// The (app) route guard mints the synthetic viewer session itself
	// (`+layout.ts`'s `grantFallback` -> `enterGrant('publicViewer')`) - this just needs to land
	// on a gated route so that guard runs.
	function continueAsViewer(): void {
		goto(resolve(`dashboard`));
	}

	async function submitLogin(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		submitting = true;
		try {
			const params: Record<string, unknown> = { username, password };
			// Only sent when the checkbox is actually shown (LAN browser mode -
			// see `showRemember` above); omitting it elsewhere keeps the wire
			// body identical to the pre-M11 shape.
			if (showRemember && remember) params.remember = true;
			const result = await getAuthProvider().login(params);
			if (result.success) {
				goto(resolve(`dashboard`));
			} else if (result.superseded) {
				// Issue #260 (design §6.1): another login/logout finished first
				// (here or in another tab) and this one stored nothing. The
				// protected guard confirms whatever session is stored now.
				notify('info', m['auth.loginSuperseded']());
				goto(resolve(`dashboard`));
			} else {
				error = result.error ?? m['auth.loginFailed']();
			}
		} finally {
			submitting = false;
		}
	}
</script>

<AuthFrame>
	{#if ready}
		<form onsubmit={submitLogin}>
			<h1>{loginBrand.name}</h1>
			<p class="note">
				{m['auth.loginNote']()}
			</p>

			<label class="banto-field">
				<input
					class="banto-field-control"
					type="text"
					placeholder=" "
					bind:value={username}
					autocomplete="username"
				/>
				<span class="banto-field-label">{m['common.username']()}</span>
			</label>

			<div class="banto-field">
				<PasswordInput
					id="{uid}-pw-1"
					class="banto-field-control"
					placeholder=" "
					bind:value={password}
					autocomplete="current-password"
					messages={passwordInputMessages()}
				/>
				<label class="banto-field-label" for="{uid}-pw-1">{m['common.password']()}</label>
			</div>

			{#if showRemember}
				<label class="remember">
					<input type="checkbox" bind:checked={remember} />
					{m['auth.remember']()}
				</label>
			{/if}

			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}

			<Button type="submit" variant="primary" loading={submitting}>
				{m['auth.login']()}
			</Button>

			{#if showContinueAsViewer}
				<button
					type="button"
					class="banto-btn banto-btn--ghost continue-as-viewer"
					onclick={continueAsViewer}
				>
					{m['auth.continueAsViewer']()}
				</button>
			{/if}
		</form>

		{#if showDemoNote}
			<SurfaceCard title={m['auth.demoTitle']()}>
				<p class="demo-note">
					{m['auth.demoNotePrefix']()}<strong>admin / admin</strong>{m['auth.demoNoteSuffix']()}
				</p>
			</SurfaceCard>
		{/if}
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

	.demo-note {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		text-wrap: pretty;
	}

	.remember {
		display: flex;
		font-size: var(--banto-font-size-md);
		color: var(--banto-text-muted);
		flex-direction: row;
		align-items: center;
		gap: var(--banto-space-2);
		cursor: pointer;
	}

	.remember input {
		padding: 0;
		width: auto;
	}

	.error {
		margin: 0;
		text-align: center;
		color: var(--banto-danger);
		font-size: var(--banto-font-size-sm);
	}

	.continue-as-viewer {
		justify-content: center;
	}
</style>
