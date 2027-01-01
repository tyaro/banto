/**
 * Public entry point of @banto/comments (`docs/design/record-comments-design.md`
 * §4.5).
 */
export type { CommentPage, CommentRow, CommentsClient } from './types';
export { default as CommentsPanel } from './CommentsPanel.svelte';
export { defaultCommentsMessages, type CommentsMessages } from './messages';
export { MAX_COMMENT_CHARS } from './core/body';
