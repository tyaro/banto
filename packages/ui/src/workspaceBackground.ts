/**
 * `WorkspaceBackground`'s `dim` (Issue #1000): how far the image is taken back toward the theme's
 * background colour, 0 (as it is) to 1 (not visible).
 */
export const DEFAULT_WORKSPACE_DIM = 0.5;

/** `dim` as a number in 0-1: out of range is clamped, not a number is the default. */
export function clampWorkspaceDim(dim: unknown): number {
	if (typeof dim !== 'number' || Number.isNaN(dim)) return DEFAULT_WORKSPACE_DIM;
	return Math.min(1, Math.max(0, dim));
}
