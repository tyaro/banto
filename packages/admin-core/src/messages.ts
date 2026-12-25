/**
 * Fixed sentences that admin-core itself builds (Issue #1266). The defaults are
 * Japanese, as before; an app swaps them with `setAdminCoreMessages` before it
 * builds providers. Each sentence is read when used, never fixed at module load.
 * A ProviderError's text is decided when the error is created; changing the
 * display language reloads the page, so a stale language cannot linger.
 * Server-built sentences are out of scope (ADR-0044).
 */
export interface AdminCoreMessages {
	/** `forbidden` error body. */
	forbidden: () => string;
	/** `conflict` error body. */
	conflict: () => string;
	/** Toast after a form saves. */
	saved: () => string;
	/** Toast after a form deletes. */
	deleted: () => string;
	/** The server did not answer. */
	networkError: () => string;
	/** A login was overtaken by another session. */
	loginSuperseded: () => string;
	/** A panel window cannot log in. */
	panelLoginUnavailable: () => string;
	/** A panel window cannot change the password. */
	panelPasswordUnavailable: () => string;
	/** The request body cannot be turned into JSON. */
	bodyNotJson: () => string;
	/**
	 * `storage` error body (Issue #1328): the server failed internally. The
	 * correlation id is appended after it, as ` (ID: 1a2b3c4d)`.
	 */
	internalError: () => string;
}

export const defaultAdminCoreMessages: Required<AdminCoreMessages> = {
	forbidden: () => 'この操作を行う権限がありません',
	conflict: () => '他の人が先に変更しました。最新の内容を確かめてください',
	saved: () => '保存しました',
	deleted: () => '削除しました',
	networkError: () => 'サーバーに接続できません',
	loginSuperseded: () => '別のセッションが先に確定したため、このログインは適用されませんでした',
	panelLoginUnavailable: () => 'この窓ではログインできません。メインの窓でログインしてください',
	panelPasswordUnavailable: () =>
		'この窓ではパスワードを変更できません。メインの窓で変更してください',
	bodyNotJson: () => '送る内容を JSON にできません',
	internalError: () => 'サーバーの内部でエラーが発生しました。管理者に ID を伝えてください'
};

let current: Required<AdminCoreMessages> = defaultAdminCoreMessages;

/** Replace the fixed sentences. Unspecified entries fall back to the defaults. */
export function setAdminCoreMessages(messages: Partial<AdminCoreMessages>): void {
	const next = { ...defaultAdminCoreMessages };
	for (const key of Object.keys(messages) as (keyof AdminCoreMessages)[]) {
		const fn = messages[key];
		if (fn) next[key] = fn;
	}
	current = next;
}

/**
 * Internal: the sentence in effect now. An app's function that throws gives the
 * default: the text only describes a result, so it must not turn a save that
 * reached the server into a failure (the user would save again).
 */
export function adminCoreMessage(key: keyof AdminCoreMessages): string {
	try {
		return current[key]();
	} catch (err) {
		console.warn(`[banto] the message "${key}" could not be built; using the default`, err);
		return defaultAdminCoreMessages[key]();
	}
}
