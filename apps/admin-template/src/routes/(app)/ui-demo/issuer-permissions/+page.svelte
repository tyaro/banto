<script lang="ts">
	/**
	 * Demo of `@banto/forms` `AppPermissionsField` (Issue #1195 段 B5b, ADR-0042):
	 * the per-app permissions of ONE account on an issuer's users screen. A route
	 * of its own under `/ui-demo` (reached by URL; the `/ui-demo` page is a visual
	 * baseline and stays as it is). The template's real users screen does not
	 * draw this field (the template is not an issuer); a downstream that is one
	 * imports the field and `createHttpIssuerAdmin` / `createTauriIssuerAdmin`
	 * from `@banto/admin-core`.
	 *
	 * Everything here is mock data: a client with the same three calls as
	 * `IssuerAdminClient`, backed by an in-memory account. It keeps the server's
	 * rules the field has to cope with: the replace is per kind, `version` is
	 * checked (409 when somebody else wrote first), an undelivered name is a 422
	 * on `permissions`. Nothing is saved anywhere.
	 */
	import { resolve } from '$app/paths';
	import { ProviderError, permissionKind, type IssuerAdminClient } from '@banto/admin-core';
	import { AppPermissionsField, type AppPermissionsEntry } from '@banto/forms';
	import { Button } from '@banto/ui';
	import { appPermissionsMessages } from '#lib/banto/i18n.js';
	import * as m from '#lib/paraglide/messages.js';

	const ACCOUNT_ID = 1;
	const ACCOUNT_NAME = 'tanaka';

	// What each app delivered. `wh:sub` is a second instance of the `wh` kind
	// (it shares the kind's permissions) and is not active.
	const entry = (key: string): AppPermissionsEntry => ({ key, labelKey: key, descriptionKey: key });
	const catalogs: Record<string, AppPermissionsEntry[]> = {
		'wh:main': [entry('wh.stock.read'), entry('wh.stock.write')],
		'wh:sub': [entry('wh.stock.read')],
		'mes:1': [entry('mes.run'), entry('mes.plan')],
		'qa:1': [entry('qa.inspect')]
	};
	const texts: Record<string, { label: () => string; description: () => string }> = {
		'wh.stock.read': {
			label: () => m['uiDemo.issuerPerms.perm.whStockRead'](),
			description: () => m['uiDemo.issuerPerms.perm.whStockReadDesc']()
		},
		'wh.stock.write': {
			label: () => m['uiDemo.issuerPerms.perm.whStockWrite'](),
			description: () => m['uiDemo.issuerPerms.perm.whStockWriteDesc']()
		},
		'mes.run': {
			label: () => m['uiDemo.issuerPerms.perm.mesRun'](),
			description: () => m['uiDemo.issuerPerms.perm.mesRunDesc']()
		},
		'mes.plan': {
			label: () => m['uiDemo.issuerPerms.perm.mesPlan'](),
			description: () => m['uiDemo.issuerPerms.perm.mesPlanDesc']()
		},
		'qa.inspect': {
			label: () => m['uiDemo.issuerPerms.perm.qaInspect'](),
			description: () => m['uiDemo.issuerPerms.perm.qaInspectDesc']()
		}
	};

	// The "server": the account row. `wh.old` is held but no app delivers it any more.
	const server = { version: 4, permissions: ['wh.stock.read', 'mes.run', 'wh.old'] };

	const client: IssuerAdminClient = {
		listApps: async () => [
			{
				aud: 'wh:main',
				label: m['uiDemo.issuerPerms.app.wh'](),
				active: true,
				createdAt: 1,
				credentialAt: 1
			},
			{
				aud: 'wh:sub',
				label: m['uiDemo.issuerPerms.app.whSub'](),
				active: false,
				createdAt: 2,
				credentialAt: 2
			},
			{
				aud: 'mes:1',
				label: m['uiDemo.issuerPerms.app.mes'](),
				active: true,
				createdAt: 3,
				credentialAt: 3
			},
			{
				aud: 'qa:1',
				label: m['uiDemo.issuerPerms.app.qa'](),
				active: true,
				createdAt: 4,
				credentialAt: 4
			}
		],
		appPermissions: async (aud) => catalogs[aud] ?? [],
		setAccountPermissions: async (id, input) => {
			await new Promise((done) => setTimeout(done, 150));
			if (id !== ACCOUNT_ID)
				throw new ProviderError({ kind: 'not_found', resource: 'account', id: String(id) });
			if (input.version !== server.version) {
				throw new ProviderError({ kind: 'conflict', message: 'the account changed' });
			}
			const delivered = new Set(Object.values(catalogs).flatMap((list) => list.map((e) => e.key)));
			const unknown = input.permissions.find(
				(key) => permissionKind(key) !== input.kind || !delivered.has(key)
			);
			if (unknown !== undefined) {
				throw new ProviderError({
					kind: 'validation',
					field_errors: [{ field: 'permissions', message: `not delivered: ${unknown}` }]
				});
			}
			const before = server.permissions;
			const kept = before.filter((key) => permissionKind(key) !== input.kind);
			const after = [...kept, ...new Set(input.permissions)].sort();
			const added = after.filter((key) => !before.includes(key));
			const removed = before.filter((key) => !after.includes(key));
			if (added.length > 0 || removed.length > 0) {
				server.permissions = after;
				server.version += 1;
			}
			return { added, removed };
		}
	};

	const read = () => ({
		id: ACCOUNT_ID,
		version: server.version,
		permissions: [...server.permissions]
	});
	let account = $state(read());
	let note = $state('');

	const entryText = (e: AppPermissionsEntry): { label?: string; description?: string } => {
		const text = texts[e.key];
		return text ? { label: text.label(), description: text.description() } : {};
	};

	function refresh(): void {
		account = read();
	}

	function race(): void {
		// Another admin writes first: the account moves on, this screen has not read it.
		server.permissions = [
			...server.permissions.filter((key) => key !== 'mes.run'),
			'qa.inspect'
		].sort();
		server.version += 1;
		note = m['uiDemo.issuerPerms.raceDone']();
	}

	function reload(): void {
		refresh();
		note = m['uiDemo.issuerPerms.reloaded']();
	}
</script>

<section class="page" data-testid="issuer-permissions-demo">
	<h1>{m['uiDemo.issuerPerms.title']()}</h1>
	<p class="intro">{m['uiDemo.issuerPerms.intro']()}</p>
	<p>
		<a href={resolve('ui-demo')}>{m['uiDemo.issuerPerms.back']()}</a>
	</p>

	<p class="account" data-testid="issuer-perms-account">
		{m['uiDemo.issuerPerms.account']({ name: ACCOUNT_NAME, version: account.version })}
	</p>

	<AppPermissionsField
		{client}
		{account}
		messages={appPermissionsMessages()}
		{entryText}
		onsaved={refresh}
		onreload={reload}
	/>

	<div class="side">
		<h2>{m['uiDemo.issuerPerms.held']()}</h2>
		<p data-testid="issuer-perms-held">
			{account.permissions.length > 0
				? account.permissions.join(', ')
				: m['uiDemo.issuerPerms.heldNone']()}
		</p>
		<Button variant="secondary" onclick={race}>{m['uiDemo.issuerPerms.race']()}</Button>
		<p role="status" data-testid="issuer-perms-note">{note}</p>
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

	.intro,
	.account {
		margin: 0;
		color: var(--banto-text-muted);
	}

	.side {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--banto-space-2);
		padding-top: var(--banto-space-3);
		border-top: var(--banto-border-width) solid var(--banto-border);
	}

	.side p {
		margin: 0;
	}
</style>
