-- Fernleihe operates, Discovery-Suche is in design, Digitalisierung auf
-- Abruf is an idea ready for its decision point (#90); role Leitung approves
-- the decision points of every service, by DACI.
SELECT (
    SELECT string_agg((field_values ->> 'name') || ' / ' || phase || ' / ' || step, ', '
        ORDER BY field_values ->> 'name')
    FROM services
) = 'Digitalisierung auf Abruf / idea / ready, Discovery-Suche / design / working, Fernleihe / operate / working'
AND (
    SELECT count(*) = 1 FROM approval_rules a JOIN roles r ON r.id = a.role_id
    WHERE r.name = 'Leitung' AND a.artifact_type = 'SV' AND a.space_id IS NULL AND a.part = 'approve'
)
