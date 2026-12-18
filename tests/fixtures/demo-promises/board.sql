-- One card in "In Arbeit" and one in its sub-column "fertig" (#26), each on
-- the board of its work item's team space.
SELECT (
    SELECT string_agg(w.title || ' / ' || c.name || ' / ' || k.part, ', ' ORDER BY w.title)
    FROM board_cards k
    JOIN work_items w ON w.id = k.work_item_id
    JOIN board_columns c ON c.id = k.column_id
) = 'Katalogexport beschleunigen / In Arbeit / done, Viewer für Handschriften / In Arbeit / doing'
