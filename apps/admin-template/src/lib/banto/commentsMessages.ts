/**
 * `@banto/comments` `messages` prop from Paraglide (conventions §13, the same
 * layer as `attachmentsMessages()`). A file of its own so `pnpm scaffold`
 * removes the optional asset by deleting it.
 *
 * Every item is mapped (`Required`): an item left out would show the package's
 * Japanese default under the English locale.
 */
import type { CommentsMessages } from '@banto/comments';
import * as m from '#lib/paraglide/messages.js';

export function commentsMessages(): Required<CommentsMessages> {
	return {
		count: (shown) => m['comments.count']({ shown }),
		countOrMore: (shown) => m['comments.countOrMore']({ shown }),
		loading: () => m['comments.loading'](),
		retry: () => m['comments.retry'](),
		empty: () => m['comments.empty'](),
		unavailable: () => m['comments.unavailable'](),
		refreshFailed: (reason) => m['comments.refreshFailed']({ reason }),

		composerLabel: () => m['comments.composerLabel'](),
		submitHint: () => m['comments.submitHint'](),
		submit: () => m['comments.submit'](),
		submitting: () => m['comments.submitting'](),
		counter: (length, max) => m['comments.counter']({ length, max }),
		required: () => m['comments.required'](),
		tooLong: (max) => m['comments.tooLong']({ max }),
		invalidChar: () => m['comments.invalidChar'](),
		writeRefused: () => m['comments.writeRefused'](),
		posted: () => m['comments.posted'](),

		edited: () => m['comments.edited'](),
		edit: () => m['comments.edit'](),
		remove: () => m['comments.remove'](),
		actionLabel: (action, author, when) => m['comments.actionLabel']({ action, author, when }),
		editLabel: (author, when) => m['comments.editLabel']({ author, when }),
		save: () => m['comments.save'](),
		saving: () => m['comments.saving'](),
		cancel: () => m['comments.cancel'](),
		saved: () => m['comments.saved'](),
		discardHint: () => m['comments.discardHint'](),
		editConflict: () => m['comments.editConflict'](),
		currentBody: () => m['comments.currentBody'](),
		editGone: () => m['comments.editGone'](),
		editUnavailable: () => m['comments.editUnavailable'](),

		deleteConfirm: (author, when) => m['comments.deleteConfirm']({ author, when }),
		deleted: () => m['comments.deleted'](),
		deleteConflict: () => m['comments.deleteConflict'](),
		deleteGone: () => m['comments.deleteGone'](),
		deleteRefused: () => m['comments.deleteRefused'](),

		older: () => m['comments.older'](),
		olderLoading: () => m['comments.olderLoading'](),
		olderLoaded: (count) => m['comments.olderLoaded']({ count }),
		noOlder: () => m['comments.noOlder'](),

		unknownError: () => m['comments.unknownError']()
	};
}
