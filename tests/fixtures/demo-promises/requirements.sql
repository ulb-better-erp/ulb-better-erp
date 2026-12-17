-- "Merkliste exportieren" is released in version 1 while version 2 waits for its approval (ANF-01),
-- "Barrierefreie Trefferliste" shows an image of its space with three markers (ANF-07), and
-- "Fernleihe im Konto anzeigen" came through the space's open intake from someone outside its team (ANF-11).
SELECT
  (SELECT count(*) = 1 FROM requirements
     WHERE title = 'Merkliste exportieren' AND released_version = 1 AND current_version = 2)
  AND (SELECT count(*) = 0 FROM approvals WHERE artifact = (
         SELECT 'REQ-' || id FROM requirements WHERE title = 'Merkliste exportieren'))
  AND (SELECT count(*) = 1 FROM requirement_versions v
         JOIN requirements r ON r.id = v.requirement_id
         JOIN space_files f ON f.id = (v.sections -> 1 -> 'images' -> 0 ->> 'file_id')::bigint
           AND f.space_id = r.space_id
         WHERE r.title = 'Barrierefreie Trefferliste'
           AND jsonb_array_length(v.sections -> 1 -> 'images' -> 0 -> 'markers') = 3)
  AND (SELECT count(*) = 1 FROM requirement_submissions s
         JOIN requirements r ON r.id = s.requirement_id
         JOIN requirement_intakes i ON i.id = s.intake_id AND i.space_id = r.space_id AND i.open
         WHERE r.title = 'Fernleihe im Konto anzeigen' AND s.submitted_by = r.created_by)
