<script lang="ts">
	/**
	 * The permissions of one account that the apps joined to the issuer
	 * delivered (Issue #1195 段 B5b, ADR-0042 "段 B2c で決めたこと"). For the
	 * issuer's users screen; the template's own users screen does not draw it
	 * (a downstream that is an issuer puts it on its own screen).
	 *
	 * - One group per app kind (a `<fieldset>` + `<legend>` naming the apps of
	 *   the kind). Permissions are checked and saved per kind: the save replaces
	 *   that kind's permissions only, the account's other kinds stay.
	 * - Data goes through the injected `client` (`AppPermissionsClient`;
	 *   `@banto/admin-core`'s `createHttpIssuerAdmin` / `createTauriIssuerAdmin`
	 *   fit as they are). The field never reads the account: the host passes
	 *   `account` (id, `version`, held permissions) from its users list.
	 * - A save does not return the new `version`. After a save that changed
	 *   something the field calls `onsaved` and keeps its controls off until
	 *   `account.version` changes: the host must read the account again and
	 *   pass the new one. A 409 (somebody wrote first) drops the drafts, keeps
	 *   the controls off and offers `onreload` the same way.
	 * - Drafts belong to one account: they are dropped only when `account.id`
	 *   changes (the same account read again keeps the other kinds' drafts).
	 *   Each draft remembers what the account held of its kind when the edit
	 *   began; when a refreshed account shows that somebody else changed that
	 *   kind, the draft is dropped with an alert (sending it with the new
	 *   `version` would silently undo their change). A response of a save that
	 *   was sent for a previously shown account is ignored.
	 * - Only what ACTIVE apps delivered can be granted (the server's registry
	 *   leaves inactive apps out). What only an inactive app delivered is shown
	 *   like a "not delivered" one when held, so it can be removed.
	 * - The delivering apps' `labelKey` / `descriptionKey` are THEIR message
	 *   keys: the issuer cannot resolve them, so the permission's name is shown
	 *   unless the host maps it with `entryText`.
	 * - A held permission its apps no longer deliver is shown as "not delivered"
	 *   and can be unchecked (saving removes it). Its row stays while unchecked.
	 *
	 * Accessible: `fieldset`/`legend` per kind, each checkbox in its own
	 * `<label>` with the description tied by `aria-describedby`, results in a
	 * `role="status"` line (errors `role="alert"`). The save button stays
	 * focusable while busy (`aria-disabled`), so focus is never dropped.
	 */
	import { untrack } from 'svelte';
	import {
		appPermissionsErrorKind,
		defaultAppPermissionsMessages,
		groupByKind,
		kindOf,
		rowsOf,
		sameKeys,
		type AppPermissionsAccount,
		type AppPermissionsClient,
		type AppPermissionsDiff,
		type AppPermissionsEntry,
		type AppPermissionsGroup,
		type AppPermissionsMessages
	} from './appPermissions';

	interface Props {
		client: AppPermissionsClient;
		account: AppPermissionsAccount;
		/** Greys every control (the host is busy). */
		disabled?: boolean;
		messages?: Partial<AppPermissionsMessages>;
		/** Display text of a delivered permission. Default: the key, no description. */
		entryText?: (entry: AppPermissionsEntry) => { label?: string; description?: string };
		/** A save changed something (`diff` non-empty): read the account again. */
		onsaved?: (diff: AppPermissionsDiff, kind: string) => void;
		/** 409: the host should read the account again (offered as a button). */
		onreload?: () => void;
		/** Prefix of the element ids; unique per field on the page. */
		idPrefix?: string;
	}

	let {
		client,
		account,
		disabled = false,
		messages,
		entryText,
		onsaved,
		onreload,
		idPrefix = 'app-permissions'
	}: Props = $props();

	const t = $derived({ ...defaultAppPermissionsMessages, ...messages });

	type Status = { tone: 'ok' | 'error'; text: string };

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let loadError = $state<unknown>(null);
	let groups = $state<AppPermissionsGroup[]>([]);
	let inactiveAuds = $state<string[]>([]);
	let draft = $state<Record<string, string[]>>({});
	// Per drafted kind: what the account held of it when the draft began.
	let base: Record<string, string[]> = {};
	// Bumped when another account is shown: a save sent before that is stale.
	let generation = 0;
	let status = $state<Record<string, Status>>({});
	let saving = $state<string | null>(null);
	let waiting = $state(false);
	let conflicted = $state(false);
	let loadToken = 0;

	const busy = $derived(disabled || saving !== null || waiting || conflicted);

	const heldOf = (kind: string): string[] => account.permissions.filter((k) => kindOf(k) === kind);
	const draftOf = (kind: string): string[] => draft[kind] ?? heldOf(kind);

	async function load(): Promise<void> {
		const token = ++loadToken;
		phase = 'loading';
		try {
			const apps = await client.listApps();
			const catalogs = await Promise.all(apps.map((app) => client.appPermissions(app.aud)));
			if (token !== loadToken) return;
			groups = groupByKind(apps, catalogs);
			inactiveAuds = apps.filter((app) => !app.active).map((app) => app.aud);
			phase = 'ready';
		} catch (error) {
			if (token !== loadToken) return;
			loadError = error;
			phase = 'error';
		}
	}

	$effect(() => {
		void client;
		untrack(() => void load());
		return () => {
			loadToken++;
		};
	});

	// svelte-ignore state_referenced_locally
	let seenId = account.id;
	// svelte-ignore state_referenced_locally
	let seenVersion = account.version;

	// The host handed over an account. The effect also runs when the same
	// account is read again (a new object), so the id and the version are
	// compared with the ones last seen.
	$effect(() => {
		const id = account.id;
		const version = account.version;
		untrack(() => {
			if (id !== seenId) {
				// Another account: nothing of the previous one carries over, and
				// a save still on its way belongs to the previous one.
				generation++;
				draft = {};
				base = {};
				status = {};
				saving = null;
				waiting = false;
				conflicted = false;
			} else if (version !== seenVersion) {
				refreshed();
			}
			seenId = id;
			seenVersion = version;
		});
	});

	// The same account, newer: it is the base again.
	function refreshed(): void {
		if (conflicted) {
			draft = {};
			base = {};
			status = {};
			conflicted = false;
		}
		waiting = false;
		const kept: Record<string, string[]> = {};
		const keptBase: Record<string, string[]> = {};
		const notes = { ...status };
		for (const [kind, keys] of Object.entries(draft)) {
			const held = heldOf(kind);
			if (sameKeys(keys, held)) continue;
			if (!sameKeys(base[kind] ?? [], held)) {
				// Somebody else changed this kind since the draft began: the
				// draft was made against a state that is gone.
				notes[kind] = { tone: 'error', text: t.draftConflict() };
				continue;
			}
			kept[kind] = keys;
			keptBase[kind] = base[kind];
		}
		draft = kept;
		base = keptBase;
		status = notes;
	}

	function toggle(kind: string, key: string, checked: boolean): void {
		const current = draftOf(kind);
		if (!(kind in draft)) base[kind] = heldOf(kind);
		draft = {
			...draft,
			[kind]: checked ? [...new Set([...current, key])] : current.filter((k) => k !== key)
		};
		const rest = { ...status };
		delete rest[kind];
		status = rest;
	}

	async function save(kind: string): Promise<void> {
		if (busy) return;
		const permissions = draftOf(kind);
		if (sameKeys(permissions, heldOf(kind))) {
			status = { ...status, [kind]: { tone: 'ok', text: t.unchanged() } };
			return;
		}
		// The account this save is for: if another one is shown when the answer
		// arrives, the answer is not for what is on screen.
		const sent = generation;
		saving = kind;
		status = { ...status, [kind]: { tone: 'ok', text: t.saving() } };
		try {
			const diff = await client.setAccountPermissions(account.id, {
				kind,
				permissions,
				version: account.version
			});
			if (sent !== generation) return;
			const changed = diff.added.length > 0 || diff.removed.length > 0;
			if (changed) waiting = true;
			status = {
				...status,
				[kind]: { tone: 'ok', text: changed ? t.waitingRefresh() : t.saved() }
			};
			if (changed) onsaved?.(diff, kind);
		} catch (error) {
			if (sent !== generation) return;
			const { kind: errorKind, fieldMessage } = appPermissionsErrorKind(error);
			let text: string;
			if (errorKind === 'conflict') {
				conflicted = true;
				text = t.conflict();
			} else if (errorKind === 'forbidden') {
				text = t.forbidden();
			} else if (errorKind === 'validation' && fieldMessage !== null) {
				text = t.rejected(fieldMessage);
			} else {
				text = t.failed(error);
			}
			status = { ...status, [kind]: { tone: 'error', text } };
		} finally {
			if (sent === generation) saving = null;
		}
	}

	const textOf = (entry: AppPermissionsEntry | null, key: string) => ({
		label: (entry && entryText?.(entry)?.label) || key,
		description: (entry && entryText?.(entry)?.description) || null
	});
</script>

<div class="field" data-testid="app-permissions">
	<p class="hint">{t.hint()}</p>

	{#if phase === 'loading'}
		<p role="status">{t.loading()}</p>
	{:else if phase === 'error'}
		<p class="problem" role="alert">{t.loadFailed(loadError)}</p>
		<div class="actions">
			<button type="button" class="action" onclick={() => void load()}>{t.reload()}</button>
		</div>
	{:else if groups.length === 0}
		<p>{t.noApps()}</p>
	{:else}
		{#each groups as group (group.kind)}
			{@const rows = rowsOf(group, heldOf(group.kind))}
			{@const checked = draftOf(group.kind)}
			{@const line = status[group.kind]}
			<fieldset class="group" data-kind={group.kind}>
				<legend>
					{t.groupLabel(
						group.kind,
						group.apps.map((app) => app.label)
					)}
					{#if group.apps.some((app) => inactiveAuds.includes(app.aud))}
						<span class="badge">{t.inactive()}</span>
					{/if}
				</legend>
				{#if rows.length === 0}
					<p class="empty">{t.noPermissions()}</p>
				{:else}
					<ul>
						{#each rows as row, index (row.key)}
							{@const text = textOf(row.entry, row.key)}
							{@const descId = `${idPrefix}-${group.kind}-desc-${index}`}
							{@const description = row.delivered ? text.description : t.unregisteredDesc()}
							<li>
								<label>
									<input
										type="checkbox"
										value={row.key}
										checked={checked.includes(row.key)}
										disabled={busy}
										aria-describedby={description ? descId : undefined}
										onchange={(event) => toggle(group.kind, row.key, event.currentTarget.checked)}
									/>
									<span class="label">{text.label}</span>
									{#if !row.delivered}
										<span class="badge">{t.unregistered()}</span>
									{/if}
								</label>
								{#if description}
									<p class="desc" id={descId}>{description}</p>
								{/if}
							</li>
						{/each}
					</ul>
				{/if}
				<div class="actions">
					<button
						type="button"
						class="action save"
						aria-disabled={busy}
						onclick={() => void save(group.kind)}
					>
						{saving === group.kind ? t.saving() : t.save(group.kind)}
					</button>
					{#if conflicted && onreload && line?.tone === 'error'}
						<button type="button" class="action" onclick={() => onreload?.()}>
							{t.conflictReload()}
						</button>
					{/if}
				</div>
				<p
					class="line"
					class:problem={line?.tone === 'error'}
					role={line?.tone === 'error' ? 'alert' : 'status'}
				>
					{line?.text ?? ''}
				</p>
			</fieldset>
		{/each}
	{/if}
</div>

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		min-width: 0;
	}

	.hint {
		margin: 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.group {
		margin: 0;
		padding: 0;
		border: none;
		min-inline-size: 0;
	}

	legend {
		padding: 0;
		font-size: var(--banto-font-size-sm);
		font-weight: 600;
		color: var(--banto-text);
	}

	ul {
		list-style: none;
		margin: var(--banto-space-2) 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-2);
	}

	label {
		display: inline-flex;
		align-items: center;
		gap: var(--banto-space-2);
		cursor: pointer;
		font-size: var(--banto-font-size-base);
	}

	input {
		accent-color: var(--banto-primary);
	}

	input:disabled,
	input:disabled + .label {
		cursor: default;
	}

	.badge {
		padding: 0 var(--banto-space-2);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-sm);
		font-size: var(--banto-font-size-xs);
		font-weight: 400;
		color: var(--banto-text-muted);
	}

	.desc,
	.empty {
		margin: var(--banto-space-1) 0 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.desc {
		padding-inline-start: var(--banto-space-6);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--banto-space-2);
		margin-top: var(--banto-space-2);
	}

	button {
		box-sizing: border-box;
		border: var(--banto-border-width) solid var(--banto-border-strong);
		border-radius: var(--banto-radius-md);
		background: transparent;
		color: var(--banto-text);
		font: inherit;
		cursor: pointer;
		transition: background var(--banto-duration-fast) var(--banto-ease-out);
	}

	button:hover:not([aria-disabled='true']) {
		background: var(--banto-surface-hover);
	}

	button:focus-visible {
		outline: var(--banto-border-width-strong) solid var(--banto-primary);
		outline-offset: var(--banto-border-width);
		box-shadow: var(--banto-focus-ring);
	}

	button[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.action {
		padding: var(--banto-space-1) var(--banto-space-3);
		font-size: var(--banto-font-size-sm);
	}

	.line {
		margin: var(--banto-space-1) 0 0;
		min-height: 1em;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.problem {
		color: var(--banto-danger);
	}
</style>
