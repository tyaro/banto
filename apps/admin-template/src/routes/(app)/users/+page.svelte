<script lang="ts">
	/**
	 * ユーザー管理画面（spec M10 RBAC）。`admin` のみ到達（+page.ts が非adminを
	 * ダッシュボードへリダイレクト）。デモモード（プレーンな vite dev/preview、
	 * バックエンドなし）ではアカウントDBそのものが存在しないため、読み取り専用の
	 * 見本ユーザーを表示し、書き込みは provider が拒否する（#712。注意書きの出し分けは
	 * isUsersAdminWritable() で、画面は環境を見ない）。
	 *
	 * 一覧が主で、作成は「新規作成」（商品の一覧と同じ位置・見た目）から開くパネル
	 * （#1347。設定の「入力の表示」に従い Drawer か Modal。未保存の確認は商品の詳細
	 * パネルと同じ文言）。編集の欄は行を選んだときだけ出し、それまで一覧は全幅。
	 *
	 * 一覧はBantoGrid（クライアントモード、全件を一度に取得）。BantoGridの
	 * セル編集は「1カラム=1値」のインライン編集向けで、行ごとの複数ボタン（削除
	 * ＋パスワードリセット）を埋め込む手段がないため、行クリックで選択→横（狭い
	 * 画面では下）に詳細/編集/リセット/削除パネルを表示する構成にしている（items.[id]ページの
	 * 「クリックで編集ページへ」と同じ発想を、別ページ遷移ではなくページ内表示
	 * にしたもの）。
	 *
	 * 行の右クリック（キーボードは Shift+F10・Menu キー）で、その行の「編集」「削除」
	 * の文脈メニューを開く（「無効にする」／「有効に戻す」も。#1351。#889 の見本。BantoGrid の onRowContextMenu の座標を
	 * `@banto/ui` の Menu.openAt に渡す。閉じるとフォーカスは表へ戻る）。
	 */
	import { onDestroy, tick, untrack, type Component } from 'svelte';
	import { BantoGrid, type GridColumn } from '@banto/grid-svelte';
	import { BantoForm, PasswordInput, UnsavedChangesNotice, createFormStore } from '@banto/forms';
	import {
		formValidationMessages,
		gridMessages,
		formMessages,
		passwordInputMessages
	} from '#lib/banto/i18n.js';
	import type { FormSchema } from '@banto/forms';
	import { createRequestOwner, isProviderError } from '@banto/admin-core';
	import {
		Eye,
		KeyRound,
		LogOut,
		Pencil,
		Plus,
		ShieldAlert,
		ShieldCheck,
		Trash2,
		UserCheck,
		UserX,
		Users,
		X
	} from '@lucide/svelte';
	import * as m from '#lib/paraglide/messages.js';
	import { confirmAction } from '#lib/confirm.svelte.js';
	import {
		PageHeader,
		SurfaceCard,
		StatusBadge,
		type StatusBadgeVariant,
		LoadingState,
		Button,
		Drawer,
		IconButton,
		Modal,
		Menu,
		MenuItem
	} from '@banto/ui';
	import {
		createUser,
		deleteUser,
		disableBlockedReason,
		isUsersAdminWritable,
		listPermissionCatalog,
		listUsers,
		permissionRows,
		permissionsToSend,
		rebasePermissions,
		resetUserPassword,
		samePermissions,
		setUserDisabled,
		setUserMustChangePassword,
		shouldAdvanceEditVersion,
		updateUser,
		withPermission,
		type PermissionEntry,
		type UserPermission,
		type UserSummary
	} from '#lib/banto/usersAdmin.js';
	import type { Role } from '#lib/permissions.js';
	import { formatStoredDateTime } from '#lib/banto/dateTime.js';
	import { roleLabel } from '#lib/banto/roleLabel.js';
	import PermissionsField from './PermissionsField.svelte';
	import { endAllConfirmText, endUserSessions } from '#lib/banto/sessionsAdmin.js';
	import { createUserNotify } from '#lib/banto/errorToastOwner.js';
	import { sessionStore } from '#lib/session.svelte.js';
	import { settings } from '#lib/settings.svelte.js';
	import { guardUnsavedChanges } from '#lib/unsavedChanges.js';

	// Silent once the user this screen was built for is gone (#1326).
	const notify = createUserNotify();

	// Ids for the password boxes' sibling labels (a wrapping <label> would take the eye button's name).
	const uid = $props.id();

	const roleOptions: { value: Role; label: string }[] = [
		{ value: 'admin', label: roleLabel('admin') },
		{ value: 'editor', label: roleLabel('editor') },
		{ value: 'viewer', label: roleLabel('viewer') }
	];

	// StatusBadge (visual-refresh-design.md §10): role never relies on color
	// alone - admin gets the "info" variant, editor/viewer both "neutral" but
	// keep distinct icons so they stay visually distinguishable from each
	// other too.
	const roleBadgeVariant: Record<Role, StatusBadgeVariant> = {
		admin: 'info',
		editor: 'neutral',
		viewer: 'neutral'
	};
	const roleBadgeIcon: Record<Role, Component> = {
		admin: ShieldCheck,
		editor: Pencil,
		viewer: Eye
	};

	function errorMessage(err: unknown): string {
		return isProviderError(err) ? err.message : String(err);
	}

	const demoReadOnly = !isUsersAdminWritable();

	const createSchema: FormSchema = {
		fields: [
			{
				name: 'username',
				label: m['common.username'](),
				type: 'text',
				required: true,
				min: 1,
				max: 32
			},
			{
				name: 'password',
				label: m['common.passwordMinLabel'](),
				type: 'password',
				required: true,
				min: 8
			},
			{
				name: 'displayName',
				label: m['common.displayName'](),
				type: 'text',
				required: true,
				min: 1
			},
			{
				name: 'role',
				label: m['common.role'](),
				type: 'select',
				required: true,
				default: 'viewer',
				placeholder: m['common.selectPlaceholder'](),
				options: roleOptions
			},
			{
				// #1351: on by default, so a temporary password does not stay.
				name: 'mustChangePassword',
				label: m['users.requirePasswordChange'](),
				type: 'checkbox',
				default: true
			}
		]
	};

	const newCreateStore = () => createFormStore(createSchema, undefined, formValidationMessages());
	let createStore = $state(newCreateStore());
	let creating = $state(false);

	// #1347: the create panel. `Drawer` or `Modal` from the "form display" setting,
	// fixed when it opens (swapping the component would drop the typed input).
	let createOpen = $state(false);
	let createPresentation = $state(settings.formPresentation);
	const CreatePanel = $derived(createPresentation === 'dialog' ? Modal : Drawer);
	const panelMessages = { overlayClose: () => m['common.close']() };
	/** The discard question is on screen: a second close request waits for it. */
	let confirmingDiscard = false;

	// Leaving the page (menu, back button, window close) asks like the items form does.
	const createGuard = guardUnsavedChanges({
		isDirty: () => createOpen && createStore.isDirty,
		isSaving: () => creating
	});

	function openCreate(): void {
		createPresentation = settings.formPresentation;
		createOpen = true;
	}

	/** Close and drop what was typed (the password must not outlive the panel). */
	function closeCreateNow(): void {
		createOpen = false;
		createStore = newCreateStore();
	}

	/** Esc / scrim / × / the form's close button: `false` keeps the panel open. */
	function requestCloseCreate(): boolean {
		// A create in flight cannot be called off, so "discard" would be a lie.
		if (creating) return false;
		if (!createStore.isDirty) return true;
		void confirmDiscardCreate();
		return false;
	}

	async function confirmDiscardCreate(): Promise<void> {
		if (confirmingDiscard) return;
		confirmingDiscard = true;
		try {
			const discard = await confirmAction({
				title: m['resource.discardTitle'](),
				message: m['resource.discardMessage'](),
				confirmLabel: m['unsaved.discard'](),
				danger: true
			});
			if (discard) closeCreateNow();
		} finally {
			confirmingDiscard = false;
		}
	}

	function closeCreateFromForm(): void {
		if (requestCloseCreate()) closeCreateNow();
	}

	let users: UserSummary[] = $state([]);
	let loading = $state(false);
	let loadToken = 0;

	async function reload(): Promise<void> {
		const token = ++loadToken;
		loading = true;
		try {
			const loaded = await listUsers();
			if (token !== loadToken) return;
			users = loaded;
			// The selected account is gone (deleted elsewhere): close its panel.
			if (selected && !loaded.some((user) => user.id === selected?.id)) void closeEdit();
		} catch (err) {
			if (token === loadToken) notify('error', errorMessage(err));
		} finally {
			if (token === loadToken) loading = false;
		}
	}

	// Issue #697: the permissions the app registered. Read once per page (they
	// only change with the app's own build), independent of which user is
	// selected - so closing or switching the edit panel while it loads cannot
	// misapply it. An empty catalog (the template's own) hides the field.
	let catalog: PermissionEntry[] = $state([]);
	let catalogStatus: 'idle' | 'loading' | 'ready' | 'error' = 'idle';
	const catalogRequests = createRequestOwner();
	onDestroy(() => catalogRequests.dispose());

	async function loadCatalog(): Promise<void> {
		if (catalogStatus === 'loading' || catalogStatus === 'ready') return;
		const request = catalogRequests.begin('catalog');
		catalogStatus = 'loading';
		try {
			const loaded = await listPermissionCatalog();
			if (!request.isCurrent()) return;
			catalog = loaded;
			catalogStatus = 'ready';
		} catch (err) {
			if (!request.isCurrent()) return;
			catalogStatus = 'error';
			notify('error', errorMessage(err));
		} finally {
			request.finish();
		}
	}

	$effect(() => {
		untrack(() => {
			void reload();
			void loadCatalog();
		});
	});

	async function handleCreate(values: Record<string, unknown>): Promise<void> {
		if (creating) return;
		creating = true;
		try {
			await createUser({
				username: String(values.username),
				password: String(values.password),
				displayName: String(values.displayName),
				role: values.role as Role,
				mustChangePassword: values.mustChangePassword === true
			});
			notify('success', m['users.created']());
			closeCreateNow();
			await reload();
		} catch (err) {
			if (isProviderError(err) && err.body.kind === 'validation') {
				createStore.setServerErrors(err.body.field_errors);
			} else {
				notify('error', errorMessage(err));
			}
		} finally {
			creating = false;
		}
	}

	const columns: GridColumn<UserSummary>[] = [
		{ id: 'id', header: 'ID', accessor: 'id', width: 70, align: 'right' },
		{
			id: 'username',
			header: m['common.username'](),
			accessor: 'username',
			width: 160,
			filterable: true,
			filterType: 'text'
		},
		{
			id: 'displayName',
			header: m['common.displayName'](),
			accessor: 'displayName',
			width: 160,
			filterable: true,
			filterType: 'text'
		},
		{
			id: 'role',
			header: m['common.role'](),
			accessor: 'role',
			width: 110,
			format: (value) => roleLabel(value as Role)
		},
		{
			// Said in words, not by colour (#1351). The built-in row is no login account.
			id: 'status',
			header: m['common.accountStatus'](),
			accessor: (row) =>
				row.kind === 'builtin'
					? '-'
					: row.disabledAt
						? m['common.accountDisabled']()
						: row.mustChangePassword
							? m['common.accountPasswordPending']()
							: m['common.accountEnabled'](),
			width: 120
		},
		{
			// Only a password login is recorded (#1351). The built-in row has no password.
			id: 'lastLoginAt',
			header: m['users.colLastLoginAt'](),
			accessor: 'lastLoginAt',
			width: 220,
			format: (value, row) =>
				row.kind === 'builtin'
					? '-'
					: value
						? formatStoredDateTime(String(value))
						: m['users.noLoginRecord']()
		},
		{
			id: 'createdAt',
			header: m['users.colCreatedAt'](),
			accessor: 'createdAt',
			width: 220,
			format: (value) => formatStoredDateTime(String(value))
		}
	];

	let selected: UserSummary | null = $state(null);
	// Issue #206 / roadmap M10: identity alone cannot distinguish A → B → A
	// from the original edit session.
	let selectionEpoch = 0;
	let editDisplayName = $state('');
	let editRole: Role = $state('viewer');
	// Issue #651 (optimistic lock): the version the edit form was opened with
	// (or last saved / reset to). Deliberately NOT the list's current row: a
	// list reload or SSE refresh while the form is open must not move it, or a
	// change made by someone else in between would be overwritten silently.
	let editVersion = $state(0);
	let saving = $state(false);
	// Issue #697: the permission draft. `null` = no trustworthy copy (after a
	// conflict, until the list is read again): the field is disabled and a
	// save sends nothing for permissions, so a stale choice can never
	// overwrite someone else's change. "Did it change" is judged against the
	// selected row (what the server holds), not against the draft.
	let editPermissions: UserPermission[] | null = $state([]);
	const basePermissions: readonly UserPermission[] = $derived.by(() => selected?.permissions ?? []);
	const permissionList = $derived(
		permissionRows(catalog, basePermissions, m as unknown as Record<string, unknown>)
	);

	function selectUser(user: UserSummary): void {
		// The built-in `admin` row is read-only (ADR-0034 §2): no edit, password
		// or delete form is offered for it.
		if (user.kind === 'builtin') return;
		selectionEpoch++;
		selected = user;
		editDisplayName = user.displayName;
		editRole = user.role;
		editVersion = user.version;
		editPermissions = [...(user.permissions ?? [])];
		resetPassword = '';
		resetBoxKey++;
		resetMustChange = true;
		if (catalogStatus === 'error') void loadCatalog();
	}

	let pageEl: HTMLDivElement | undefined = $state();
	let editEl: HTMLDivElement | undefined = $state();

	/**
	 * Close the edit panel: the list takes the full width again. If focus was in
	 * the panel (or already lost with a removed control), it goes to the list.
	 */
	async function closeEdit(): Promise<void> {
		if (!selected) return;
		const active = document.activeElement;
		const moveFocus = !active || active === document.body || (editEl?.contains(active) ?? false);
		selectionEpoch++;
		selected = null;
		resetPassword = '';
		resetBoxKey++;
		if (!moveFocus) return;
		await tick();
		pageEl?.querySelector<HTMLElement>('[role="grid"]')?.focus();
	}

	/** The `current` of a `conflict` error (the other side's latest row), or null when absent / not a user row. */
	function conflictCurrent(err: unknown): UserSummary | null {
		if (!isProviderError(err) || err.body.kind !== 'conflict') return null;
		const current = err.body.current as Partial<UserSummary> | null | undefined;
		if (
			current &&
			typeof current.id === 'number' &&
			typeof current.version === 'number' &&
			typeof current.displayName === 'string' &&
			typeof current.role === 'string'
		) {
			return current as UserSummary;
		}
		return null;
	}

	/**
	 * Put the form on the other side's latest row (and its version as the new
	 * base), if this selection is still the one that conflicted. The conflict
	 * body is the account row WITHOUT its permissions (Issue #697), so unless it
	 * carries them the permission draft becomes unknown (`null`) until
	 * `syncPermissions` reads them from the list.
	 */
	function showLatest(current: UserSummary | null, targetId: number, epoch: number): void {
		if (!current || epoch !== selectionEpoch || selected?.id !== targetId) return;
		const known = Array.isArray(current.permissions);
		selected = known ? current : { ...current, permissions: selected.permissions ?? [] };
		editDisplayName = current.displayName;
		editRole = current.role;
		editVersion = current.version;
		editPermissions = known ? [...current.permissions] : null;
	}

	/** What `showLatest` put in the form, so `syncPermissions` can tell input made while the list was re-read. */
	function conflictSnapshot(): { displayName: string; role: Role; version: number } {
		return { displayName: editDisplayName, role: editRole, version: editVersion };
	}

	/**
	 * After a conflict and the list re-read: take the permissions (and the row)
	 * from the list, if the selection did not move. The name and role fields
	 * stay editable during the re-read, so input made since `showLatest` (the
	 * `snapshot`) is kept:
	 * - same version as the form: only the permissions are filled in;
	 * - a newer version: the form follows it only when nothing was typed;
	 *   otherwise it is left alone (permissions stay unknown, the base version
	 *   is not advanced), so the next save conflicts again instead of
	 *   overwriting the newer change.
	 */
	function syncPermissions(
		targetId: number,
		epoch: number,
		snapshot: { displayName: string; role: Role; version: number }
	): void {
		if (editPermissions !== null || epoch !== selectionEpoch || selected?.id !== targetId) return;
		const row = users.find((user) => user.id === targetId);
		if (!row || row.version < editVersion) return;
		const edited = editDisplayName !== snapshot.displayName || editRole !== snapshot.role;
		if (row.version > editVersion && edited) return;
		selected = row;
		if (!edited) {
			editDisplayName = row.displayName;
			editRole = row.role;
		}
		editVersion = row.version;
		editPermissions = [...row.permissions];
	}

	async function saveEdit(): Promise<void> {
		if (!selected || saving) return;
		const targetId = selected.id;
		const epoch = selectionEpoch;
		// The base version is the one the form was opened with, read now (before
		// the await), never re-read from the list afterwards.
		const draft = { displayName: editDisplayName, role: editRole, version: editVersion };
		// Only a changed set is sent; otherwise the server leaves it alone.
		const sentPermissions = editPermissions ? [...editPermissions] : null;
		const permissions = permissionsToSend(sentPermissions, basePermissions);
		saving = true;
		try {
			const updated = await updateUser(targetId, { ...draft, permissions });
			notify('success', m['users.updated']());
			if (epoch === selectionEpoch && selected?.id === targetId) {
				selected = updated;
				editVersion = updated.version;
				// Fields remain editable while saving; retain input made after submission.
				if (editDisplayName === draft.displayName) editDisplayName = updated.displayName;
				if (editRole === draft.role) editRole = updated.role;
				if (
					editPermissions === null ||
					(sentPermissions && samePermissions(editPermissions, sentPermissions))
				) {
					editPermissions = [...updated.permissions];
				}
			} else if (
				// Selection moved on (e.g. reselected the same user from a stale list
				// row) before our reply: advance only the base version so the next
				// save does not conflict with our own write. Draft/panel untouched.
				shouldAdvanceEditVersion({
					selectedId: selected?.id,
					targetId,
					editVersion,
					sentVersion: draft.version,
					savedVersion: updated.version
				})
			) {
				editVersion = updated.version;
				// Permissions are sent as a complete set, so their base must follow
				// the version: otherwise the next save (now at the new version) would
				// silently drop what this save just granted. Changes made in the
				// reselected form are replayed on top of the saved set.
				if (selected) {
					const oldBase = selected.permissions ?? [];
					if (editPermissions !== null) {
						editPermissions = rebasePermissions(editPermissions, oldBase, updated.permissions);
					}
					selected = { ...selected, permissions: [...updated.permissions] };
				}
			}
			await reload();
		} catch (err) {
			if (isProviderError(err) && err.body.kind === 'conflict') {
				// Someone else saved first: show their latest values (the form's
				// base version follows) instead of overwriting them.
				showLatest(conflictCurrent(err), targetId, epoch);
				const snapshot = conflictSnapshot();
				notify('error', m['users.conflictNotSaved']());
				await reload();
				syncPermissions(targetId, epoch, snapshot);
			} else {
				notify('error', errorMessage(err));
			}
		} finally {
			saving = false;
		}
	}

	let resetPassword = $state('');
	// Bumped to remount the reset box, so a shown password goes back to hidden (PasswordInput only
	// resets on a form submit or unmount; this box sits outside any form).
	let resetBoxKey = $state(0);
	let resetting = $state(false);
	// #1351: "ask for a change at the next login", on by default. Not offered for
	// one's own account (as the mark itself): that sends `false`.
	let resetMustChange = $state(true);

	async function saveReset(): Promise<void> {
		if (!selected || resetting) return;
		if (resetPassword.length < 8) {
			notify('error', m['auth.passwordTooShort']());
			return;
		}
		const targetId = selected.id;
		const epoch = selectionEpoch;
		const password = resetPassword;
		const mustChange = selectedBlock !== 'self' && resetMustChange;
		const before = { mark: selected.mustChangePassword, version: selected.version };
		resetting = true;
		try {
			await resetUserPassword(targetId, password, mustChange);
			notify('success', m['users.passwordReset']());
			if (epoch === selectionEpoch && selected?.id === targetId && resetPassword === password) {
				resetPassword = '';
				resetBoxKey++;
			}
			await reload();
			// The row's version moves only when the mark does (#1351): follow our
			// own write, so the next save does not conflict with it.
			const row = users.find((user) => user.id === targetId);
			if (row && selected?.id === targetId) {
				if (
					before.mark !== mustChange &&
					shouldAdvanceEditVersion({
						selectedId: selected.id,
						targetId,
						editVersion,
						sentVersion: before.version,
						savedVersion: row.version
					})
				) {
					editVersion = row.version;
				}
				selected = { ...selected, mustChangePassword: row.mustChangePassword };
			}
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			resetting = false;
		}
	}

	let deleting = $state(false);

	// Row context menu (#889): the row it was opened for, and the Menu to open.
	let rowMenu: ReturnType<typeof Menu> | undefined = $state();
	let menuUser: UserSummary | null = $state(null);

	function openRowMenu(user: UserSummary, position: { x: number; y: number }): void {
		menuUser = user;
		rowMenu?.openAt(position);
	}

	function editFromMenu(): void {
		if (menuUser) selectUser(menuUser);
	}

	function deleteFromMenu(): void {
		if (!menuUser) return;
		selectUser(menuUser);
		void handleDelete();
	}

	// #1351: disable / re-enable.
	let togglingDisabled = $state(false);
	let toggleEl: HTMLDivElement | undefined = $state();
	const selectedBlock = $derived(
		selected ? disableBlockedReason(selected, sessionStore.identity) : null
	);
	const menuBlock = $derived(
		menuUser ? disableBlockedReason(menuUser, sessionStore.identity) : null
	);

	/** From the row menu: acts on that row without reselecting, so typed input stays. */
	function toggleFromMenu(): void {
		if (menuUser) void handleSetDisabled(menuUser, !menuUser.disabledAt);
	}

	async function handleSetDisabled(user: UserSummary, disabled: boolean): Promise<void> {
		const { id: targetId, username } = user;
		const busy = () =>
			togglingDisabled || togglingMustChange || deleting || (saving && selected?.id === targetId);
		if (busy()) return;
		const epoch = selectionEpoch;
		// The open form's base version if it is this account, else the row's.
		const version = selected?.id === targetId ? editVersion : user.version;
		const confirmed = await confirmAction(
			disabled
				? {
						title: m['users.disableConfirmTitle'](),
						message: m['users.disableConfirm']({ username }),
						confirmLabel: m['users.disable'](),
						danger: true
					}
				: {
						title: m['users.enableConfirmTitle'](),
						message: m['users.enableConfirm']({ username }),
						confirmLabel: m['users.enable']()
					}
		);
		if (!confirmed || busy()) return;
		togglingDisabled = true;
		try {
			const updated = await setUserDisabled(targetId, disabled, version);
			notify(
				'success',
				disabled ? m['users.disabled']({ username }) : m['users.enabled']({ username })
			);
			if (selected?.id === targetId) {
				// Only the state changes: the typed input stays. The base version
				// follows our own write, so the next save does not conflict with it.
				if (
					shouldAdvanceEditVersion({
						selectedId: selected.id,
						targetId,
						editVersion,
						sentVersion: version,
						savedVersion: updated.version
					})
				) {
					editVersion = updated.version;
				}
				selected = { ...selected, disabledAt: updated.disabledAt };
			}
			await reload();
		} catch (err) {
			if (isProviderError(err) && err.body.kind === 'conflict') {
				showLatest(conflictCurrent(err), targetId, epoch);
				const snapshot = conflictSnapshot();
				notify(
					'error',
					disabled ? m['users.conflictNotDisabled']() : m['users.conflictNotEnabled']()
				);
				await reload();
				syncPermissions(targetId, epoch, snapshot);
			} else {
				notify('error', errorMessage(err));
			}
		} finally {
			togglingDisabled = false;
			// The button was disabled while the request ran, which drops focus.
			await tick();
			if (!document.activeElement || document.activeElement === document.body) {
				toggleEl?.querySelector('button')?.focus();
			}
		}
	}

	// #1351: set / clear the "must change the password" mark, keeping the password.
	let togglingMustChange = $state(false);
	let mustChangeEl: HTMLDivElement | undefined = $state();

	async function handleMustChange(user: UserSummary, required: boolean): Promise<void> {
		const { id: targetId, username } = user;
		const busy = () => togglingMustChange || togglingDisabled || deleting || saving;
		if (busy()) return;
		const epoch = selectionEpoch;
		const version = selected?.id === targetId ? editVersion : user.version;
		// Setting it ends the account's sessions, so ask first; clearing does not.
		if (
			required &&
			!(await confirmAction({
				title: m['users.mustChangeConfirmTitle'](),
				message: m['users.mustChangeConfirm']({ username }),
				confirmLabel: m['users.mustChange'](),
				danger: true
			}))
		) {
			return;
		}
		if (busy()) return;
		togglingMustChange = true;
		try {
			const updated = await setUserMustChangePassword(targetId, required, version);
			notify(
				'success',
				required
					? m['users.mustChangeRequired']({ username })
					: m['users.mustChangeCleared']({ username })
			);
			if (selected?.id === targetId) {
				// As in `handleSetDisabled`: the typed input stays.
				if (
					shouldAdvanceEditVersion({
						selectedId: selected.id,
						targetId,
						editVersion,
						sentVersion: version,
						savedVersion: updated.version
					})
				) {
					editVersion = updated.version;
				}
				selected = { ...selected, mustChangePassword: updated.mustChangePassword };
			}
			await reload();
		} catch (err) {
			if (isProviderError(err) && err.body.kind === 'conflict') {
				showLatest(conflictCurrent(err), targetId, epoch);
				const snapshot = conflictSnapshot();
				notify('error', m['users.conflictMustChange']());
				await reload();
				syncPermissions(targetId, epoch, snapshot);
			} else {
				notify('error', errorMessage(err));
			}
		} finally {
			togglingMustChange = false;
			await tick();
			if (!document.activeElement || document.activeElement === document.body) {
				mustChangeEl?.querySelector('button')?.focus();
			}
		}
	}

	// #1363: end every session of the account. Not a lock-out: the confirmation
	// says so. On one's own account the current session stays.
	let endingSessions = $state(false);
	let endSessionsEl: HTMLDivElement | undefined = $state();

	async function handleEndSessions(user: UserSummary): Promise<void> {
		const { id: targetId, username } = user;
		if (endingSessions || deleting) return;
		const self = sessionStore.identity?.id === username;
		const confirmed = await confirmAction({
			title: m['settings.sessionsEndAll'](),
			message: endAllConfirmText(username, self),
			confirmLabel: m['settings.sessionsEndAll'](),
			danger: true
		});
		if (!confirmed || endingSessions || deleting) return;
		endingSessions = true;
		try {
			await endUserSessions(targetId, self);
			notify('success', m['settings.sessionsEndedAll']({ username }));
		} catch (err) {
			notify('error', errorMessage(err));
		} finally {
			endingSessions = false;
			await tick();
			if (!document.activeElement || document.activeElement === document.body) {
				endSessionsEl?.querySelector('button')?.focus();
			}
		}
	}

	async function handleDelete(): Promise<void> {
		if (!selected || deleting) return;
		// Cannot be undone: the user types the user name to confirm (Issue #556).
		const { id: targetId, username } = selected;
		const epoch = selectionEpoch;
		const version = editVersion;
		const confirmed = await confirmAction({
			title: m['users.deleteConfirmTitle'](),
			message: m['users.deleteConfirm']({ username }),
			confirmLabel: m['common.delete'](),
			danger: true,
			requireText: username
		});
		if (!confirmed || deleting) return;
		deleting = true;
		try {
			await deleteUser(targetId, version);
			notify('success', m['users.deleted']());
			// roadmap M10: even a new selection of this ID no longer exists.
			// Advance the epoch so pending saves cannot reopen the deleted user.
			if (selected?.id === targetId) await closeEdit();
			await reload();
		} catch (err) {
			if (isProviderError(err) && err.body.kind === 'conflict') {
				// Someone else changed the account first: nothing was deleted.
				// Show their latest values and re-read the list.
				showLatest(conflictCurrent(err), targetId, epoch);
				const snapshot = conflictSnapshot();
				notify('error', m['users.conflictNotDeleted']());
				await reload();
				syncPermissions(targetId, epoch, snapshot);
			} else {
				notify('error', errorMessage(err));
			}
		} finally {
			deleting = false;
		}
	}
</script>

<div class="page" bind:this={pageEl}>
	<PageHeader hideTitle title={m['nav.users']()} description={m['users.pageDescription']()}>
		{#snippet actions()}
			<!-- Same button, same place as the items list (ResourceListPage). -->
			<button type="button" class="banto-btn banto-btn--primary" onclick={openCreate}>
				<Plus size={16} aria-hidden="true" />
				{m['resource.create']()}
			</button>
		{/snippet}
	</PageHeader>

	{#if demoReadOnly}
		<p class="demo-note">{m['users.demoNotice']()}</p>
	{/if}
	<!-- The list takes the full width until a row is selected; then >=1100px
		     puts the edit panel beside it, narrower screens stack it below. -->
	<div class={['workspace', { editing: selected !== null }]}>
		<div class="list-column">
			<SurfaceCard>
				<div class="card-head">
					<Users size={20} aria-hidden="true" />
					<div>
						<h2>{m['users.listHeading']()}</h2>
						<p>{m['users.listDesc']()}</p>
					</div>
				</div>
				{#if loading && users.length === 0}
					<LoadingState label={m['common.loading']()} />
				{:else}
					<div class="grid-wrap">
						<BantoGrid
							rows={users}
							{columns}
							getRowId={(user) => user.id}
							messages={gridMessages()}
							onRowClick={selectUser}
							onRowContextMenu={openRowMenu}
						/>
						<Menu
							bind:this={rowMenu}
							label={m['users.rowMenu']({ username: menuUser?.username ?? '' })}
						>
							<MenuItem
								label={m['users.rowMenuEdit']()}
								icon={Pencil}
								disabled={menuUser?.kind === 'builtin'}
								onSelect={editFromMenu}
							/>
							{#if menuUser?.disabledAt}
								<MenuItem label={m['users.enable']()} icon={UserCheck} onSelect={toggleFromMenu} />
							{:else}
								<MenuItem
									label={menuBlock === 'self'
										? m['users.rowMenuDisableSelf']()
										: m['users.disable']()}
									icon={UserX}
									disabled={menuBlock !== null}
									onSelect={toggleFromMenu}
								/>
							{/if}
							<MenuItem
								label={m['common.delete']()}
								icon={Trash2}
								danger
								disabled={menuUser?.kind === 'builtin'}
								onSelect={deleteFromMenu}
							/>
						</Menu>
					</div>
				{/if}
			</SurfaceCard>
		</div>

		{#if selected}
			<div class="edit-column" bind:this={editEl}>
				<SurfaceCard>
					<div class="card-head">
						<Pencil size={20} aria-hidden="true" />
						<div>
							<h2>{m['users.editHeading']({ username: selected.username })}</h2>
							<p>{m['users.editDesc']()}</p>
						</div>
						<span class="card-close">
							<IconButton label={m['common.close']()} icon={X} size="sm" onclick={closeEdit} />
						</span>
					</div>

					{#if selected.disabledAt}
						<p class="disabled-notice">
							<UserX size={16} aria-hidden="true" />
							<span>
								{m['users.disabledNotice']({ at: formatStoredDateTime(selected.disabledAt) })}
							</span>
						</p>
					{/if}

					{#if selected.mustChangePassword}
						<p class="pending-notice">
							<KeyRound size={16} aria-hidden="true" />
							<span>{m['users.mustChangeNotice']()}</span>
						</p>
					{/if}

					<div class="role-row">
						<StatusBadge
							variant={roleBadgeVariant[selected.role]}
							label={roleLabel(selected.role)}
							icon={roleBadgeIcon[selected.role]}
						/>
					</div>

					<label class="banto-field banto-field--stacked edit-field">
						<input class="banto-field-control" type="text" bind:value={editDisplayName} />
						<span class="banto-field-label">{m['common.displayName']()}</span>
					</label>
					<label class="banto-field banto-field--stacked edit-field">
						<select class="banto-field-control" bind:value={editRole}>
							{#each roleOptions as option (option.value)}
								<option value={option.value}>{option.label}</option>
							{/each}
						</select>
						<span class="banto-field-label">{m['common.role']()}</span>
					</label>
					{#if catalog.length > 0}
						<PermissionsField
							rows={permissionList}
							checked={editPermissions ?? basePermissions}
							disabled={editPermissions === null}
							onchange={(key, on) => {
								if (editPermissions) editPermissions = withPermission(editPermissions, key, on);
							}}
						/>
					{/if}
					<Button
						variant="primary"
						onclick={saveEdit}
						loading={saving}
						disabled={togglingDisabled || togglingMustChange}
					>
						{m['common.save']()}
					</Button>

					<!-- Danger zone (plan Phase 5): password reset, disable/enable and
						     delete are visually separated from the normal save action above.
						     Confirmation is still required before disabling or deleting. -->
					<div class="danger-zone">
						<h3>
							<ShieldAlert size={16} aria-hidden="true" />{m['users.dangerZone']()}
						</h3>

						<div class="danger-section">
							<p class="note">{m['users.resetDesc']()}</p>
							<div class="banto-field banto-field--stacked edit-field">
								{#key resetBoxKey}
									<PasswordInput
										id="{uid}-pw-1"
										class="banto-field-control"
										bind:value={resetPassword}
										autocomplete="new-password"
										messages={passwordInputMessages()}
									/>
								{/key}
								<label class="banto-field-label" for="{uid}-pw-1">
									{m['common.newPasswordMinLabel']()}
								</label>
							</div>
							{#if selectedBlock !== 'self'}
								<label class="check">
									<input type="checkbox" bind:checked={resetMustChange} />
									{m['users.requirePasswordChange']()}
								</label>
							{/if}
							<Button variant="danger" icon={KeyRound} onclick={saveReset} loading={resetting}>
								{m['users.resetPassword']()}
							</Button>
						</div>

						<div class="danger-section" bind:this={mustChangeEl}>
							<p class="note">
								{selected.mustChangePassword
									? m['users.mustChangeClearDesc']()
									: m['users.mustChangeDesc']()}
							</p>
							{#if selectedBlock === 'self' && !selected.mustChangePassword}
								<p class="note" id="{uid}-must-self">{m['users.mustChangeSelf']()}</p>
							{/if}
							<Button
								variant={selected.mustChangePassword ? 'secondary' : 'danger'}
								icon={KeyRound}
								onclick={() => selected && handleMustChange(selected, !selected.mustChangePassword)}
								loading={togglingMustChange}
								disabled={saving ||
									deleting ||
									togglingDisabled ||
									(!selected.mustChangePassword && selectedBlock !== null)}
								aria-describedby={selectedBlock === 'self' && !selected.mustChangePassword
									? `${uid}-must-self`
									: undefined}
							>
								{selected.mustChangePassword
									? m['users.mustChangeClear']()
									: m['users.mustChange']()}
							</Button>
						</div>

						<div class="danger-section" bind:this={toggleEl}>
							<p class="note">
								{selected.disabledAt ? m['users.enableDesc']() : m['users.disableDesc']()}
							</p>
							{#if selectedBlock === 'self' && !selected.disabledAt}
								<p class="note" id="{uid}-disable-self">{m['users.disableSelf']()}</p>
							{/if}
							<Button
								variant={selected.disabledAt ? 'secondary' : 'danger'}
								icon={selected.disabledAt ? UserCheck : UserX}
								onclick={() => selected && handleSetDisabled(selected, !selected.disabledAt)}
								loading={togglingDisabled}
								disabled={saving ||
									deleting ||
									togglingMustChange ||
									(!selected.disabledAt && selectedBlock !== null)}
								aria-describedby={selectedBlock === 'self' && !selected.disabledAt
									? `${uid}-disable-self`
									: undefined}
							>
								{selected.disabledAt ? m['users.enable']() : m['users.disable']()}
							</Button>
						</div>

						<div class="danger-section" bind:this={endSessionsEl}>
							<p class="note">{m['users.endSessionsDesc']()}</p>
							<Button
								variant="danger"
								icon={LogOut}
								onclick={() => selected && handleEndSessions(selected)}
								loading={endingSessions}
								disabled={deleting}
							>
								{m['settings.sessionsEndAll']()}
							</Button>
						</div>

						<div class="danger-section">
							<p class="note">{m['users.deleteDesc']()}</p>
							<Button
								variant="danger"
								icon={Trash2}
								onclick={handleDelete}
								loading={deleting}
								disabled={togglingDisabled || togglingMustChange}
							>
								{m['common.delete']()}
							</Button>
						</div>
					</div>
				</SurfaceCard>
			</div>
		{/if}
	</div>
</div>

<!-- The create panel (#1347): the drawer or, per the appearance setting, a centred dialog. -->
<CreatePanel
	open={createOpen}
	title={m['users.createHeading']()}
	width="40rem"
	messages={panelMessages}
	onRequestClose={requestCloseCreate}
	onclose={closeCreateNow}
>
	{#if createOpen}
		<!-- class="create": the e2e specs scope their locators to `section.create`. -->
		<section class="create">
			<p class="note">{m['users.createDesc']()}</p>
			<BantoForm
				appearance="underline"
				schema={createSchema}
				store={createStore}
				onSubmit={handleCreate}
				submitting={creating}
				submitLabel={m['common.create']()}
				passwordMessages={passwordInputMessages()}
				formMessages={formMessages()}
			>
				<UnsavedChangesNotice pending={createGuard.pending} label={m['unsaved.notice']()} />
				<button type="button" class="banto-btn banto-btn--ghost" onclick={closeCreateFromForm}>
					{m['common.close']()}
				</button>
			</BantoForm>
		</section>
	{/if}
</CreatePanel>

<style>
	.page {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	.demo-note {
		margin: 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	.workspace {
		display: grid;
		/* minmax(0, …): a wide grid scrolls inside itself, not the page (375px). */
		grid-template-columns: minmax(0, 1fr);
		align-items: start;
		gap: var(--banto-space-4);
	}

	@media (min-width: 1100px) {
		.workspace.editing {
			grid-template-columns: minmax(0, 1fr) minmax(360px, 420px);
		}
	}

	.list-column,
	.edit-column {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-4);
	}

	.card-head {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-3);
		margin-bottom: var(--banto-space-3);
		color: var(--banto-text-muted);
	}

	.card-head h2 {
		margin: 0;
		font-size: var(--banto-font-size-base);
		color: var(--banto-text);
	}

	.card-head p {
		margin: var(--banto-space-1) 0 0;
		font-size: var(--banto-font-size-sm);
		color: var(--banto-text-muted);
	}

	.card-close {
		margin-left: auto;
	}

	.disabled-notice {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-2);
		margin: 0 0 var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-danger);
		border-radius: var(--banto-radius-md);
		font-size: var(--banto-font-size-sm);
		overflow-wrap: anywhere;
	}

	.disabled-notice :global(svg) {
		flex-shrink: 0;
		color: var(--banto-danger);
	}

	/* Not an alarm (unlike the disabled notice): the account still works. */
	.pending-notice {
		display: flex;
		align-items: flex-start;
		gap: var(--banto-space-2);
		margin: 0 0 var(--banto-space-3);
		padding: var(--banto-space-2) var(--banto-space-3);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-md);
		font-size: var(--banto-font-size-sm);
	}

	.pending-notice :global(svg) {
		flex-shrink: 0;
	}

	.check {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		margin-bottom: var(--banto-space-3);
		font-size: var(--banto-font-size-sm);
		cursor: pointer;
	}

	.check input {
		width: auto;
		margin: 0;
		padding: 0;
	}

	.role-row {
		margin-bottom: var(--banto-space-3);
	}

	.note {
		margin: 0 0 var(--banto-space-2);
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
	}

	/* The list is the page's main content: it takes the height left below the header. */
	.grid-wrap {
		height: max(320px, calc(100vh - var(--banto-shell-header-height) - 15rem));
	}

	/* Stacked (narrow): shorten the list while editing, so the panel comes into view. */
	@media (max-width: 1099.98px) {
		.workspace.editing .grid-wrap {
			height: 320px;
		}
	}

	.edit-field {
		margin-bottom: var(--banto-space-3);
	}

	.danger-zone {
		margin-top: var(--banto-space-5);
		padding-top: var(--banto-space-5);
		border-top: var(--banto-border-width) solid var(--banto-danger);
	}

	.danger-zone h3 {
		display: flex;
		align-items: center;
		gap: var(--banto-space-2);
		margin: 0 0 var(--banto-space-3);
		font-size: var(--banto-font-size-md);
		color: var(--banto-danger);
	}

	.danger-section + .danger-section {
		margin-top: var(--banto-space-4);
		padding-top: var(--banto-space-4);
		border-top: var(--banto-border-width) dashed var(--banto-border);
	}

	.danger-section :global(.banto-btn) {
		margin-top: var(--banto-space-1);
	}
</style>
