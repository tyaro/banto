import { guardCategory } from '../categories';

/** Shown when one of its cards is (`securityCards.ts`); `guardCategory` bounces anyone else to the first visible category. */
export async function load({ parent }) {
	const { categories, securityCards } = await parent();
	guardCategory(categories, 'security');
	return { securityCards };
}
