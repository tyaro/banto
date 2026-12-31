/**
 * A resource's navigation count (`nav.count`, #1366,
 * docs/design/nav-count-design.md §3): the part that needs no component -
 * whether a definition may declare one, and what counting its view asks the
 * `DataProvider`.
 *
 * The count is the number of rows a definition view (`list.views`) matches,
 * counted by the server; pressing it opens that view "on the server,
 * exactly" (`serverStrictViewHref`). The two agree only when the list can
 * show every condition of the view in its server grid - which is what
 * `navCountProblem` checks.
 */
import type { ListParams } from '@banto/admin-core';
import type { FormSchema } from '@banto/forms';
import { listLoadModes } from './listState';
import { hasRequiredViewArg, presetViewContent, viewFitsFields } from './listViews';
import type { ResourceListOptions, ResourceListView, ResourceNavCount } from './types';

/** What the checks read of a resource definition. */
export interface NavCountDefinition {
	name: string;
	nav?: false | { count?: ResourceNavCount };
	list?: ResourceListOptions;
	/** The resource's `FormSchema`. */
	schema?: unknown;
}

/**
 * The fields the server grid has a column for: `id`, then every schema field
 * that becomes a column (`resourceColumns` - `password` and `file` fields do
 * not; `columns.test.ts` holds the two together).
 */
export function serverListFieldIds(definition: Pick<NavCountDefinition, 'schema'>): string[] {
	const fields = (definition.schema as FormSchema | undefined)?.fields ?? [];
	return [
		'id',
		...fields
			.filter((field) => field.type !== 'password' && field.type !== 'file')
			.map((field) => field.name)
	];
}

/** The view `nav.count` names, when the definition has it. */
export function navCountView(definition: NavCountDefinition): ResourceListView | undefined {
	const count = definition.nav ? definition.nav.count : undefined;
	if (!count) return undefined;
	return definition.list?.views?.find((view) => view.id === count.view);
}

/**
 * Why this definition's `nav.count` cannot work, or `null` when it can (or
 * there is none). It needs: a view of that id; no required URL argument (the
 * count has none to give); the `server` load mode (the count is the server's);
 * and a column in the server grid for every sort / filter entry of the view
 * (the list would otherwise not show the rows that were counted).
 */
export function navCountProblem(definition: NavCountDefinition): string | null {
	const count = definition.nav ? definition.nav.count : undefined;
	if (!count) return null;
	const prefix = `resource '${definition.name}': nav.count`;
	const view = navCountView(definition);
	if (!view) return `${prefix} names the view '${count.view}', which list.views does not have.`;
	if (hasRequiredViewArg(view)) {
		return `${prefix} names the view '${view.id}', which has a required argument.`;
	}
	if (!listLoadModes(definition).includes('server')) {
		return `${prefix} needs the 'server' load mode (list.loadModes): the count is the server's.`;
	}
	const content = presetViewContent(view);
	if (!viewFitsFields(content, serverListFieldIds(definition))) {
		const known = new Set(serverListFieldIds(definition));
		const missing = [...content.filters, ...content.sort]
			.map((entry) => entry.field)
			.find((field) => !known.has(field));
		return `${prefix} names the view '${view.id}', whose condition on '${missing}' has no column in the server list.`;
	}
	return null;
}

/** Throws for a `nav.count` that cannot work (`navCountProblem`). A definition without one passes. */
export function assertNavCount(definition: NavCountDefinition): void {
	const problem = navCountProblem(definition);
	if (problem !== null) throw new Error(problem);
}

/**
 * What counting a view asks: its `filters` and `search`, no rows
 * (`limit: 0` - the answer's `totalCount` is the count). Read from the view
 * on every call, so a `filters` getter builds "today" each time.
 */
export function navCountListParams(view: ResourceListView): ListParams {
	const content = presetViewContent(view);
	const search = content.search.trim();
	return {
		sort: [],
		filters: content.filters,
		...(search === '' ? {} : { search }),
		pagination: { offset: 0, limit: 0 }
	};
}
