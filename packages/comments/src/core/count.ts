/**
 * The count next to the heading. The server does not tell the total, so it is
 * the number of comments shown, "or more" while older ones are not loaded.
 */
export interface CountMessages {
	count: (shown: number) => string;
	countOrMore: (shown: number) => string;
}

export function countText(shown: number, hasMore: boolean, messages: CountMessages): string {
	return hasMore ? messages.countOrMore(shown) : messages.count(shown);
}
