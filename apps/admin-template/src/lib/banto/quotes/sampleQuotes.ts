/** The demo's quotes (#1360), in the shape the server returns from `get`. */
export function sampleQuotes(): Record<string, unknown>[] {
	const quote = (
		id: number,
		title: string,
		customer: string,
		issuedOn: string | null,
		updatedAt: string,
		lines: [id: number, description: string, quantity: number, unitPrice: number][]
	) => ({
		id,
		title,
		customer,
		issuedOn,
		total: lines.reduce((sum, [, , quantity, unitPrice]) => sum + quantity * unitPrice, 0),
		updatedAt,
		version: 1,
		lines: lines.map(([lineId, description, quantity, unitPrice]) => ({
			id: lineId,
			description,
			quantity,
			unitPrice
		}))
	});
	return [
		quote(1, '12 月分の飲料', '青空商事', '2026-06-15', '2026-06-15', [
			[1, '緑茶 500ml（24 本入り）', 10, 2880],
			[2, '麦茶 2L（6 本入り）', 5, 1080],
			[3, '配送料', 1, 1200]
		]),
		quote(2, '展示会の備品', '山川工業', '2026-06-20', '2026-06-22', [
			[4, '紙コップ（100 個）', 8, 350],
			[5, 'コーヒー 1L', 24, 220]
		]),
		quote(3, '定期納品（下書き）', '', null, '2026-07-01', [[6, '炭酸水 500ml', 48, 110]])
	];
}
