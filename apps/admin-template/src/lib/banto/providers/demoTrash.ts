/**
 * The demo's answer to "which resources' deletes go to the trash" (Issue
 * #1361): the resources `setup.ts` seeds the InMemory provider with
 * `trash: true` - keep the two in step. A name with no registered resource
 * (the display preset drops items) is never asked about.
 */
export const DEMO_TRASH_RESOURCES: readonly string[] = ['items'];
