-- Fernleihe operates, Discovery-Suche is in design, Digitalisierung auf
-- Abruf is an idea ready for its decision point (#90); the end of
-- Mikrofilm-Lesegeräte is announced and Zettelkatalog is out of service
-- (SLC-01.9); role Leitung approves the
-- decision points of every service, by DACI.
SELECT (
    SELECT string_agg((field_values ->> 'name') || ' / ' || phase || ' / ' || step, ', '
        ORDER BY field_values ->> 'name')
    FROM services
) = 'Digitalisierung auf Abruf / idea / ready, Discovery-Suche / design / working, Fernleihe / operate / working, Mikrofilm-Lesegeräte / operate / working, Zettelkatalog / operate / working'
AND (
    SELECT string_agg((field_values ->> 'name') || ' / ' || retirement, ', ' ORDER BY field_values ->> 'name')
    FROM services WHERE retirement IS NOT NULL
) = 'Mikrofilm-Lesegeräte / announced, Zettelkatalog / retired'
AND (
    SELECT count(*) = 1 FROM approval_rules a JOIN roles r ON r.id = a.role_id
    WHERE r.name = 'Leitung' AND a.artifact_type = 'SV' AND a.space_id IS NULL AND a.part = 'approve'
)
-- Discovery-Suche's project is the team's space (SLC-09.5); the team takes
-- ideas at its open intake (SLC-09.3).
AND (
    SELECT string_agg(s.field_values ->> 'name', ', ')
    FROM service_projects p JOIN services s ON s.id = p.service_id
) = 'Discovery-Suche'
AND (
    SELECT string_agg(name || ' / ' || open::text, ', ') FROM service_idea_intakes
) = 'Ideen für Team 1.1.1 / true'
-- A colleague was asked about the idea and answered (SLC-09.10, .11).
AND (
    SELECT string_agg(s.field_values ->> 'name' || ' / ' || r.question || ' / ' || f.answer, ', ')
    FROM service_feedback f
    JOIN service_feedback_requests r ON r.id = f.request_id
    JOIN services s ON s.id = r.service_id
    JOIN users u ON u.id = f.user_id AND u.email = 'clara.hoffmann@example.org'
) = 'Digitalisierung auf Abruf / Würden Sie den Dienst in Ihrem Team nutzen? / Ja, für die Fernleihe-Scans.'
