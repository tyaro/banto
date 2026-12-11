/**
 * Pieces of `AppPermissionsField` that need no component (Issue #1195 段 B5b,
 * ADR-0042): the contract with the injected client, the texts (i18n layer 1,
 * conventions §13) and the pure grouping.
 *
 * forms holds no data contract and imports no other package (conventions §4 /
 * §5): the client is injected. `@banto/admin-core`'s `IssuerAdminClient`
 * (`createHttpIssuerAdmin` / `createTauriIssuerAdmin`) fits as it is.
 */

/** One app that joined the issuer (`IssuerRegisteredApp` of admin-core, the fields used here). */
export interface AppPermissionsApp {
	/** `<app kind>:<instance id>`; the first segment is the kind. */
	aud: string;
	label: string;
	/** `false`: revoked, or the credential predates the current `igen`. */
	active: boolean;
}

/** One permission an app delivered (`IssuerPermissionEntry`). */
export interface AppPermissionsEntry {
	/** Dotted name; the first segment is the app kind. */
	key: string;
	/** The delivering app's message keys: the issuer cannot resolve them (see `AppPermissionsField` `entryText`). */
	labelKey: string;
	descriptionKey: string;
}

/** What a write changed (`IssuerPermissionDiff`). */
export interface AppPermissionsDiff {
	added: string[];
	removed: string[];
}

/** The calls the field makes. Rejections should be `ProviderError`-shaped (`body.kind`), see `appPermissionsError`. */
export interface AppPermissionsClient {
	listApps(): Promise<AppPermissionsApp[]>;
	appPermissions(aud: string): Promise<AppPermissionsEntry[]>;
	/** Replaces the permissions of `kind` only; `version` is the account's optimistic lock. */
	setAccountPermissions(
		accountId: number,
		input: { kind: string; permissions: string[]; version: number }
	): Promise<AppPermissionsDiff>;
}

/** The account the field edits: what the host last read from its users list. */
export interface AppPermissionsAccount {
	id: number;
	/** Optimistic-lock version of the account row. */
	version: number;
	/** Every permission the account holds (all kinds). */
	permissions: readonly string[];
}

/** Texts of the field. Functions, so a caller always calls `t.key(...)`. */
export interface AppPermissionsMessages {
	/** The explanation under the group's heading. */
	hint: () => string;
	/** Heading of one kind's group: the kind and the labels of its apps. */
	groupLabel: (kind: string, appLabels: string[]) => string;
	loading: () => string;
	/** The apps / permissions could not be read; `error` is what the client rejected with. */
	loadFailed: (error: unknown) => string;
	reload: () => string;
	/** No app has joined yet. */
	noApps: () => string;
	/** The kind's apps delivered no permission. */
	noPermissions: () => string;
	/** Marks a held permission its apps no longer deliver (unchecking it and saving removes it). */
	unregistered: () => string;
	unregisteredDesc: () => string;
	/** Marks an app that is revoked / needs its credential made again. */
	inactive: () => string;
	save: (kind: string) => string;
	saving: () => string;
	saved: () => string;
	/** Nothing differed (the draft equals what the account holds). */
	unchanged: () => string;
	/** 409: somebody changed the account after it was read. */
	conflict: () => string;
	/**
	 * The refreshed account shows that somebody else changed this kind while it
	 * was being edited here: the draft of the kind was dropped, edit it again.
	 */
	draftConflict: () => string;
	/** Button that asks the host to read the account again. */
	conflictReload: () => string;
	forbidden: () => string;
	/** 422: the server refused the set; `message` is its first field message. */
	rejected: (message: string) => string;
	/** Any other failure of the save. */
	failed: (error: unknown) => string;
	/** Shown while the host has not yet handed over the saved account (`account.version` unchanged). */
	waitingRefresh: () => string;
}

/** The message a rejection carries, else `null`. */
export function appPermissionsErrorText(error: unknown): string | null {
	if (typeof error === 'string') return error.trim() === '' ? null : error;
	if (error && typeof error === 'object' && 'message' in error) {
		const message = (error as { message: unknown }).message;
		if (typeof message === 'string' && message.trim() !== '') return message;
	}
	return null;
}

export const defaultAppPermissionsMessages: AppPermissionsMessages = {
	hint: () => 'アプリごとに権限を付け外しします。種類ごとに保存します',
	groupLabel: (kind, appLabels) =>
		appLabels.length > 0 ? `${appLabels.join('・')}（${kind}）` : kind,
	loading: () => '読み込み中…',
	loadFailed: (error) => appPermissionsErrorText(error) ?? '読み込めませんでした',
	reload: () => '読み直す',
	noApps: () => '参加しているアプリがありません',
	noPermissions: () => 'このアプリが届けた権限はありません',
	unregistered: () => '届いていません',
	unregisteredDesc: () =>
		'アプリが届けていない権限です。保存するには外してください（保存すると取り除かれます）',
	inactive: () => '無効',
	save: (kind) => `${kind} の権限を保存`,
	saving: () => '保存中…',
	saved: () => '保存しました',
	unchanged: () => '変更はありません',
	conflict: () => '他の人が先に変更しました。読み直してからやり直してください',
	draftConflict: () =>
		'他の人がこの種類の権限を変更したため、編集中の内容を取り消しました。最新の状態を確かめて、編集し直してください',
	conflictReload: () => '読み直す',
	forbidden: () => 'この操作をする権限がありません',
	rejected: (message) => `保存できません: ${message}`,
	failed: (error) => appPermissionsErrorText(error) ?? '保存できませんでした',
	waitingRefresh: () => '保存しました。最新の状態を読み込んでいます…'
};

/** The permission-name prefix of a key or `aud` (`'wh'` for `wh.stock.read` and `wh:main`). */
export function kindOf(keyOrAud: string): string {
	const cut = keyOrAud.search(/[.:]/);
	return cut < 0 ? keyOrAud : keyOrAud.slice(0, cut);
}

/** One kind's group of the screen: its apps and the permissions they delivered (deduped, delivery order). */
export interface AppPermissionsGroup {
	kind: string;
	/** Every app of the kind, the inactive ones too (their names are shown). */
	apps: AppPermissionsApp[];
	/** What the ACTIVE apps delivered: the permissions that can be granted. */
	entries: AppPermissionsEntry[];
	/**
	 * What only inactive apps delivered. The server's registry leaves inactive
	 * apps out, so these cannot be granted (422); they only give a held one its
	 * display text (`rowsOf` shows it as not delivered, so it can be removed).
	 */
	inactiveEntries: AppPermissionsEntry[];
}

/**
 * Groups the apps by kind (order of first appearance) and merges what each of
 * them delivered. Apps of one kind share the permission names, so the unit of
 * a save is the kind, as on the server (`PUT .../permissions {kind}`).
 * `catalogs` is parallel to `apps`.
 *
 * Only the ACTIVE apps' permissions become `entries` (what can be granted):
 * the server builds its registry the same way (`catalog_with_apps` skips the
 * inactive apps), so offering what only an inactive app delivered would end
 * in a 422. Those go to `inactiveEntries`.
 */
export function groupByKind(
	apps: readonly AppPermissionsApp[],
	catalogs: readonly (readonly AppPermissionsEntry[])[]
): AppPermissionsGroup[] {
	const groups = new Map<string, AppPermissionsGroup>();
	apps.forEach((app, index) => {
		const kind = kindOf(app.aud);
		let group = groups.get(kind);
		if (!group) {
			group = { kind, apps: [], entries: [], inactiveEntries: [] };
			groups.set(kind, group);
		}
		group.apps.push(app);
		const into = app.active ? group.entries : group.inactiveEntries;
		for (const entry of catalogs[index] ?? []) {
			if (kindOf(entry.key) !== kind) continue;
			if (!into.some((e) => e.key === entry.key)) into.push(entry);
		}
	});
	for (const group of groups.values()) {
		const active = new Set(group.entries.map((e) => e.key));
		group.inactiveEntries = group.inactiveEntries.filter((e) => !active.has(e.key));
	}
	return [...groups.values()];
}

/** One checkbox row. */
export interface AppPermissionRow {
	key: string;
	/** The delivered entry; for a row that is not delivered, what an inactive app delivered, else `null`. */
	entry: AppPermissionsEntry | null;
	/** `false`: the account holds it but no active app of the kind delivers it (any more). */
	delivered: boolean;
}

/**
 * Rows of a kind: every permission an active app delivered, then the keys of
 * this kind the account holds (`held`: the server's state, not the draft, so
 * unchecking one does not make its row vanish under the cursor) that no active
 * app delivers, sorted. A permission only an inactive app delivered is thus
 * never offered as a new grant, and one already held can still be removed.
 */
export function rowsOf(group: AppPermissionsGroup, held: readonly string[]): AppPermissionRow[] {
	const delivered = new Set(group.entries.map((e) => e.key));
	const rows: AppPermissionRow[] = group.entries.map((entry) => ({
		key: entry.key,
		entry,
		delivered: true
	}));
	const extra = held.filter((key) => kindOf(key) === group.kind && !delivered.has(key));
	const inactive = new Map(group.inactiveEntries.map((e) => [e.key, e]));
	for (const key of [...new Set(extra)].sort()) {
		rows.push({ key, entry: inactive.get(key) ?? null, delivered: false });
	}
	return rows;
}

/** Do the two sets hold the same keys? */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
	const left = new Set(a);
	const right = new Set(b);
	return left.size === right.size && [...left].every((key) => right.has(key));
}

/** What a rejection of the client says: its `ErrorBody` kind and first field message. */
export function appPermissionsErrorKind(error: unknown): {
	kind: string | null;
	fieldMessage: string | null;
} {
	const body = (error as { body?: { kind?: unknown; field_errors?: unknown } } | null)?.body;
	const kind = typeof body?.kind === 'string' ? body.kind : null;
	let fieldMessage: string | null = null;
	if (Array.isArray(body?.field_errors)) {
		const first = body.field_errors[0] as { message?: unknown } | undefined;
		if (first && typeof first.message === 'string') fieldMessage = first.message;
	}
	return { kind, fieldMessage };
}
