-- "Merkliste exportieren" is released in version 1 while version 2 waits for its approval (ANF-01),
-- and "Barrierefreie Trefferliste" shows an image of its space with three markers (ANF-07).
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
