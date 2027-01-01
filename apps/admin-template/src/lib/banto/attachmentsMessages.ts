/**
 * `@banto/attachments` `messages` prop from Paraglide (conventions §13, the
 * same layer as `gridMessages()` etc. in i18n.ts). A file of its own so
 * `pnpm scaffold` removes the optional asset by deleting it.
 *
 * Every item is mapped (`Required`): an item left out would show the package's
 * Japanese default under the English locale.
 */
import type { AttachmentsMessages } from '@banto/attachments';
import * as m from '#lib/paraglide/messages.js';

export function attachmentsMessages(): Required<AttachmentsMessages> {
	return {
		deleteConfirm: (fileName) => m['attachments.deleteConfirm']({ fileName }),
		uploading: () => m['attachments.uploading'](),
		uploaded: (count) => m['attachments.uploaded']({ count }),
		actionLabel: (action, fileName) => m['attachments.actionLabel']({ action, fileName }),
		upload: () => m['attachments.upload'](),
		uploadAmount: (sent, total) => m['attachments.uploadAmount']({ sent, total }),
		uploadProcessing: () => m['attachments.uploadProcessing'](),
		uploadAriaLabel: (title) => m['attachments.uploadAria']({ title }),
		uploadFailed: (fileName, reason) => m['attachments.uploadFailed']({ fileName, reason }),
		folderRefused: () => m['attachments.folderRefused'](),
		dropHint: () => m['attachments.dropHint'](),
		addHint: () => m['attachments.addHint'](),
		pastedName: () => m['attachments.pastedName'](),
		loading: () => m['attachments.loading'](),
		retry: () => m['attachments.retry'](),
		empty: () => m['attachments.empty'](),
		remove: () => m['attachments.remove'](),
		download: () => m['attachments.download'](),
		open: () => m['attachments.open'](),
		unknownError: () => m['attachments.unknownError']()
	};
}
