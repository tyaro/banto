/**
 * Command palette (Ctrl+K / Cmd+K) command definitions (spec M16).
 *
 * `buildCommands()` derives one navigation command per `navItems` entry
 * (navigation.ts) - a page just needs an entry there to show up in the
 * palette too, no separate registration step - plus hand-written theme
 * (M12 settings API) and session (logout) commands. RBAC gating for nav
 * entries follows `navSections()` (navigation.ts) - the same pure function the
 * sidebar and the dock use - so a LAN viewer-public session (ADR-0012) and a
 * non-admin role never see a page they cannot open.
 *
 * Recency (spec M16: "最近使ったコマンドの並び上げ"; per signed-in user,
 * Issue #258) lives in `./recentCommands.ts`.
 */
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import * as m from '#lib/paraglide/messages.js';
import type { PaletteCommand } from '@banto/admin-core';
import { logoutAndLeave } from './banto/logout.svelte';
import { notifyLogoutOutcome } from './banto/logoutNotice';
import {
	messageOverridesEditable,
	reopenWithMessages,
	standardMessagesTab
} from './banto/messageOverridesLoader';
import { messageTrial } from './banto/messageTrial';
import { resources } from './banto/resources';
import { resourcePermissions } from './resource/permissions';
import {
	navItems,
	navLabel,
	navSections,
	resolveAppPath,
	type AppPath,
	type NavItem
} from './navigation';
import { settings } from './settings.svelte';
import { sessionStore } from './session.svelte';

export function isNavItemVisible(item: NavItem): boolean {
	const { main, admin } = navSections({
		publicViewer: sessionStore.publicViewer,
		role: sessionStore.role
	});
	return main.includes(item) || admin.includes(item);
}

function navigationCommands(): PaletteCommand[] {
	return navItems.map((item) => ({
		id: `nav.${item.path}`,
		title: navLabel(item),
		group: m['commandPalette.groupNavigation'](),
		// The group name only where the bar shows the group: adminOnly entries ignore it (navBarEntries).
		keywords: item.group && !item.adminOnly ? [item.path, m[item.group]()] : [item.path],
		// Spec M10 RBAC + viewer-public allowlist (ADR-0012): visible iff the
		// sidebar would list it. Evaluated per call so it follows the session.
		visible: () => isNavItemVisible(item),
		run: () => {
			void goto(resolveAppPath(item.path));
		}
	}));
}

/**
 * "Create <label>" per resource (ADR-0030 §8), derived from the resource
 * definitions. `visible()` follows `resourcePermissions` and the session role,
 * so a viewer (incl. the LAN viewer-public session) and resources without the
 * `create` capability never get one. The resource list is read per call, so
 * zero resources yields zero commands (display preset). Records are found by
 * `recordSearch.ts` (#711).
 */
function createCommands(): PaletteCommand[] {
	return resources.map((resource) => ({
		id: `create.${resource.name}`,
		title: m['resource.createCommand']({ resource: resource.label }),
		group: m['commandPalette.groupNavigation'](),
		keywords: [resource.path, resource.name, 'new', 'create'],
		visible: () => resourcePermissions(resource, sessionStore.role).create,
		run: () => {
			void goto(resolveAppPath(`${resource.path}/new` as AppPath));
		}
	}));
}

function themeCommands(): PaletteCommand[] {
	const themeGroup = m['commandPalette.groupTheme']();
	return [
		{
			id: 'theme.mode.light',
			title: m['commandPalette.themeLight'](),
			group: themeGroup,
			keywords: ['light', 'theme', '明るい'],
			run: () => settings.setThemeMode('light')
		},
		{
			id: 'theme.mode.dark',
			title: m['commandPalette.themeDark'](),
			group: themeGroup,
			keywords: ['dark', 'theme', '暗い'],
			run: () => settings.setThemeMode('dark')
		},
		{
			id: 'theme.mode.system',
			title: m['commandPalette.themeSystem'](),
			group: themeGroup,
			keywords: ['system', 'theme'],
			run: () => settings.setThemeMode('system')
		},
		{
			id: 'theme.preset.standard',
			title: m['commandPalette.presetStandard'](),
			group: themeGroup,
			keywords: ['standard', 'preset'],
			run: () => settings.setThemePreset('standard')
		},
		{
			id: 'theme.preset.glass',
			title: m['commandPalette.presetGlass'](),
			group: themeGroup,
			keywords: ['glass', 'preset'],
			run: () => settings.setThemePreset('glass')
		},
		{
			id: 'theme.preset.controlRoom',
			title: m['commandPalette.presetControlRoom'](),
			group: themeGroup,
			keywords: ['control room', 'control-room', 'preset'],
			run: () => settings.setThemePreset('control-room')
		}
	];
}

function sessionCommands(): PaletteCommand[] {
	return [
		{
			id: 'session.logout',
			title: m['shell.logout'](),
			group: m['commandPalette.groupSession'](),
			keywords: ['logout', 'sign out'],
			// Same condition as Header.svelte's logout button: hidden in
			// login-not-required mode (spec M11 - there's no session to end).
			visible: () => !sessionStore.authDisabled,
			run: async () => {
				// Issue #215/#255, #260: same as Header.svelte's logout.
				await logoutAndLeave(() => goto(resolve(`login`)), { notify: notifyLogoutOutcome });
			}
		}
	];
}

/**
 * "Reopen with the standard texts" and the way back, for this tab only
 * (ADR-0044 decision 9). For everyone, not just administrators: whoever can no
 * longer read the screen needs it. The keywords are fixed and in both
 * languages, because the title itself is a text that may have been replaced.
 */
function messagesCommands(): PaletteCommand[] {
	const group = m['commandPalette.groupMessages']();
	const keywords = ['標準の文言', '画面の文言', 'standard texts', 'screen texts', 'messages'];
	return [
		{
			id: 'messages.standard',
			title: m['commandPalette.messagesStandard'](),
			group,
			keywords,
			visible: () => messageOverridesEditable() && !standardMessagesTab(),
			run: () => reopenWithMessages('standard')
		},
		{
			id: 'messages.custom',
			title: m['commandPalette.messagesCustom'](),
			group,
			keywords,
			visible: () => messageOverridesEditable() && standardMessagesTab(),
			run: () => reopenWithMessages('custom')
		},
		{
			// Only on a tab that tries an added language out (ADR-0044 "試し表示").
			id: 'messages.trialEnd',
			title: m['commandPalette.messagesTrialEnd'](),
			group,
			keywords: [...keywords, '試し表示', 'trial', 'preview'],
			visible: () =>
				messageOverridesEditable() && !['off', 'leaving'].includes(messageTrial().status),
			run: () => reopenWithMessages('custom')
		}
	];
}

/** All palette commands, in a fixed order (navigation, create, then theme, then screen texts, then session) - `searchCommands` re-sorts/filters this for display. */
export function buildCommands(): PaletteCommand[] {
	return [
		...navigationCommands(),
		...createCommands(),
		...themeCommands(),
		...messagesCommands(),
		...sessionCommands()
	];
}
