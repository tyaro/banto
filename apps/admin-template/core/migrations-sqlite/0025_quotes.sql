-- Line-items sample (Issue #1360): a quote (the parent) and its lines (the
-- children), saved together by `core/src/quotes.rs`. Optional: `pnpm
-- scaffold` removes this file with the sample in every preset but `full`.
--
-- Integers only (quantity, unit price, total): no decimals, no tax, no
-- rounding. `total` is the sum of quantity * unit_price of the lines; the
-- service computes it on every save, so the list can sort and filter by it.
-- `updated_at` / `issued_on` are `YYYY-MM-DD` strings the app writes;
-- `version` is the optimistic-lock counter of the parent (1 on create, +1 on
-- every save, a save of the lines alone included). The lines have none.
CREATE TABLE quotes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    customer TEXT NOT NULL,
    issued_on TEXT,
    total INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1
);

-- `position` is the order within the quote (0-based, rewritten from the
-- order of the saved array). Not unique: it would collide half-way through
-- a reorder. Deleting the quote deletes its lines.
CREATE TABLE quote_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    quote_id INTEGER NOT NULL REFERENCES quotes(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    description TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_price INTEGER NOT NULL
);

CREATE INDEX idx_quote_lines_quote_position ON quote_lines(quote_id, position);
