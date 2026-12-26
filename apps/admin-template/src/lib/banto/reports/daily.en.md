# Daily report ({{ date }})

Products: **{{ totalCount | number }}**. Total stock: **{{ stockTotal | number }}** units. Average price: **{{ avgPrice | yen }}**. Low-stock products (fewer than {{ lowStockThreshold }} units in stock): **{{ lowStockCount | number }}**.

## Totals by category

| Category | Products | Total stock |
|---|---:|---:|
{{#each categories}}
| {{ category }} | {{ count | number }} | {{ stock | number }} |
{{/each}}

---

{{#if lowStock}}
## Low-stock products

| Product | Stock |
|---|---:|
{{#each lowStock}}
| {{ name }} | {{ stock | number }} |
{{/each}}
{{/if}}
