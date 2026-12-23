-- "Merkliste exportieren" is released in version 1 while version 2 waits for its approval (ANF-01),
-- "Barrierefreie Trefferliste" shows an image of its space with three markers (ANF-07), and
-- "Fernleihe im Konto anzeigen" came through the space's open intake from someone outside its team (ANF-11);
-- the sections of "Merkliste exportieren" lead to a closed work item (live) and one whose merge request runs on
-- its review app (on test), and both changes sent their feedback (ANF-02, ANF-03); the mail address in
-- "Rückruf bei Fernleihfragen" has the personal data check propose V3 while the class stays V2 (CLS-02.8).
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
  AND (SELECT string_agg(k.section_key || ':' || w.title, ',' ORDER BY k.section_key) = '1:Normdaten nachladen,2.1:Katalogexport beschleunigen'
         FROM requirement_section_items k
         JOIN requirements r ON r.id = k.requirement_id
         JOIN work_items w ON w.id = k.work_item_id
         WHERE r.title = 'Merkliste exportieren')
  AND (SELECT string_agg(s.section_key || ':' || s.stage, ',' ORDER BY s.section_key) = '1:live,2:released,2.1:on_test,2.2:released'
         FROM requirement_section_stages s
         JOIN requirements r ON r.id = s.requirement_id
         WHERE r.title = 'Merkliste exportieren')
  AND (SELECT string_agg(f.text, ' | ' ORDER BY f.section_key) = 'Merkliste exportieren: Abschnitt 1 „Ziel“ ist jetzt Live. | Merkliste exportieren: Abschnitt 2.1 ist jetzt Auf Test.'
         FROM requirement_feedback f
         JOIN requirements r ON r.id = f.requirement_id
         WHERE r.title = 'Merkliste exportieren')
  AND (SELECT count(*) = 1 FROM artifact_classes c
         JOIN requirements r ON r.id = c.artifact_number AND c.artifact_prefix = 'REQ'
         WHERE r.title = 'Rückruf bei Fernleihfragen' AND c.class = 'V2' AND c.proposal = 'mail')
