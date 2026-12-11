<script lang="ts">
	/**
	 * Demo of the parts for a joining app's screens (Issue #1195 段 B5c,
	 * ADR-0042): `@banto/ui` `UserManagementNotice` / `IdentityLoginNotice` /
	 * `IdentityLinkBanner` and `@banto/admin-core` `createIdentityLinkMonitor`.
	 * A route of its own under `/ui-demo` (reached by URL; the `/ui-demo` page
	 * is a visual baseline and stays as it is). The template's real screens
	 * (users, login, layout) do not draw these: the template is not a joining
	 * app (ADR-0042 「オーナーの決定」3). A downstream that is one wires them to
	 * `authProvider.status()` / `login()` / `identityLink()`.
	 *
	 * Everything here is mock data. The band runs the REAL monitor over a mock
	 * reader: the buttons change what the "server" would answer and ask for a
	 * read, "switch the user" answers the read in flight late to show that an
	 * old session's answer is dropped. Nothing is sent anywhere.
	 */
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import {
		createIdentityLinkMonitor,
		type AuthOperationResult,
		type IdentityLinkReading,
		type UserManagement
	} from '@banto/admin-core';
	import {
		Button,
		IdentityLinkBanner,
		IdentityLoginNotice,
		SegmentedControl,
		UserManagementNotice,
		identityLoginText,
		type SegmentedOption
	} from '@banto/ui';
	import { formatVerifiedAt, joinerMessages } from '#lib/banto/i18n.js';
	import * as m from '#lib/paraglide/messages.js';

	// 1. Where users are managed: what `status().userManagement` would hold.
	let withUrl = $state(true);
	const management = $derived<UserManagement>(
		withUrl
			? { name: m['uiDemo.joiner.management.name'](), url: 'https://id.example.test/users' }
			: { name: m['uiDemo.joiner.management.name']() }
	);

	// 2. Login: what `authProvider.login()` would resolve with.
	type LoginCase = 'unreachable' | 'unverified' | 'wrongPassword' | 'ownUnavailable';
	let loginCase = $state<LoginCase>('unreachable');
	const loginOptions = $derived<SegmentedOption<LoginCase>[]>([
		{ value: 'unreachable', label: m['uiDemo.joiner.login.unreachable']() },
		{ value: 'unverified', label: m['uiDemo.joiner.login.unverified']() },
		{ value: 'wrongPassword', label: m['uiDemo.joiner.login.wrongPassword']() },
		{ value: 'ownUnavailable', label: m['uiDemo.joiner.login.ownUnavailable']() }
	]);
	const loginResult = $derived.by((): AuthOperationResult => {
		switch (loginCase) {
			case 'unreachable':
				// `error` is the server's own (Japanese) text; the screen words the kind itself.
				return {
					success: false,
					error: '503 Service Unavailable',
					errorKind: 'identity_unreachable'
				};
			case 'unverified':
				return {
					success: false,
					error: '503 Service Unavailable',
					errorKind: 'identity_unverified'
				};
			case 'wrongPassword':
				return { success: false, error: m['uiDemo.joiner.login.wrongPasswordText']() };
			case 'ownUnavailable':
				return { success: false, error: m['uiDemo.joiner.login.ownUnavailableText']() };
		}
	});
	// What a login page does with its existing error slot.
	const plainError = $derived(
		identityLoginText(loginResult.errorKind, joinerMessages()) === undefined
			? loginResult.error
			: undefined
	);

	// 3. The band: the real monitor over a mock "server".
	type LinkCase = 'verified' | 'unreachable' | 'unverified' | 'none';
	let linkCase = $state<LinkCase>('unreachable');
	const linkOptions = $derived<SegmentedOption<LinkCase>[]>([
		{ value: 'verified', label: m['uiDemo.joiner.link.verified']() },
		{ value: 'unreachable', label: m['uiDemo.joiner.link.unreachable']() },
		{ value: 'unverified', label: m['uiDemo.joiner.link.unverified']() },
		{ value: 'none', label: m['uiDemo.joiner.link.none']() }
	]);
	let reads = $state(0);
	// The issuer last vouched for the session 17 minutes before the page opened.
	const lastVerified = Date.now() - 17 * 60_000;

	function answer(which: LinkCase): IdentityLinkReading {
		if (which === 'none' || which === 'unverified') return { status: which };
		const since = which === 'verified' ? 0 : (Date.now() - lastVerified) / 1_000;
		return { status: which, verifiedSecondsAgo: since };
	}

	const monitor = createIdentityLinkMonitor({
		read: async () => {
			const asked = linkCase;
			reads += 1;
			await new Promise((done) => setTimeout(done, 150));
			return answer(asked);
		}
	});

	onMount(() => {
		monitor.start();
		return () => monitor.stop();
	});

	function pickLink(next: LinkCase): void {
		linkCase = next;
		monitor.refresh();
	}

	function switchUser(): void {
		// A read for the old user is in flight when the user changes: the new
		// user's session has no link, and the old answer must not show.
		monitor.refresh();
		linkCase = 'none';
		monitor.reset();
	}
</script>

<section class="page" data-testid="joiner-demo">
	<h1>{m['uiDemo.joiner.title']()}</h1>
	<p class="intro">{m['uiDemo.joiner.intro']()}</p>
	<p>
		<a href={resolve('/(app)/ui-demo')}>{m['uiDemo.joiner.back']()}</a>
	</p>

	<div class="card" data-testid="joiner-management">
		<h2>{m['uiDemo.joiner.management.title']()}</h2>
		<p class="desc">{m['uiDemo.joiner.management.desc']()}</p>
		<label class="check">
			<input type="checkbox" bind:checked={withUrl} />
			{m['uiDemo.joiner.management.withUrl']()}
		</label>
		<UserManagementNotice {management} messages={joinerMessages()} />
	</div>

	<div class="card" data-testid="joiner-login">
		<h2>{m['uiDemo.joiner.login.title']()}</h2>
		<p class="desc">{m['uiDemo.joiner.login.desc']()}</p>
		<SegmentedControl
			name="joiner-login-case"
			size="sm"
			label={m['uiDemo.joiner.login.pick']()}
			options={loginOptions}
			bind:value={loginCase}
		/>
		<IdentityLoginNotice kind={loginResult.errorKind} messages={joinerMessages()} />
		{#if plainError !== undefined}
			<p class="plain-error" role="alert" data-testid="joiner-login-plain">{plainError}</p>
		{/if}
	</div>

	<div class="card" data-testid="joiner-link">
		<h2>{m['uiDemo.joiner.link.title']()}</h2>
		<p class="desc">{m['uiDemo.joiner.link.desc']()}</p>
		<SegmentedControl
			name="joiner-link-case"
			size="sm"
			label={m['uiDemo.joiner.link.pick']()}
			options={linkOptions}
			value={linkCase}
			onchange={pickLink}
		/>
		<Button variant="secondary" onclick={switchUser}>
			{m['uiDemo.joiner.link.switchUser']()}
		</Button>
		<div class="band">
			<IdentityLinkBanner
				status={monitor.status}
				verifiedAt={monitor.verifiedAt}
				formatTime={formatVerifiedAt}
				messages={joinerMessages()}
			/>
		</div>
		<p class="desc" data-testid="joiner-link-reads">
			{m['uiDemo.joiner.link.reads']({ count: reads })}
		</p>
	</div>
</section>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		max-width: 44rem;
		padding: var(--banto-space-4);
	}

	h1 {
		margin: 0;
		font-size: var(--banto-font-size-xl);
	}

	h2 {
		margin: 0;
		font-size: var(--banto-font-size-md);
	}

	p {
		margin: 0;
	}

	.intro,
	.desc {
		color: var(--banto-text-muted);
	}

	.card {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--banto-space-3);
		padding-top: var(--banto-space-3);
		border-top: var(--banto-border-width) solid var(--banto-border);
	}

	.check {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
	}

	.band {
		align-self: stretch;
		min-height: var(--banto-space-8);
	}

	.plain-error {
		color: var(--banto-danger);
	}
</style>
