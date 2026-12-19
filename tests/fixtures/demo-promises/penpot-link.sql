-- "Barrierefreie Trefferliste" links one design of Penpot's cloud, with the screenshot of its own space
-- as preview (ANF-10).
SELECT
  (SELECT count(*) = 1 FROM penpot_links l
     JOIN requirements r ON r.id = l.requirement_id
     JOIN space_files f ON f.id = l.preview_file_id AND f.space_id = r.space_id
     WHERE r.title = 'Barrierefreie Trefferliste' AND l.url LIKE 'https://design.penpot.app/%')
