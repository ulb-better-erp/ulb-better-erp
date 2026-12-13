-- The second mail (the purchase proposal) carries the attachment; the
-- cancelled appointment has no Exchange item, the other one has.
SELECT (
    SELECT string_agg(m.subject || ' / ' || a.name, ', ')
    FROM mail_gateway_attachments a JOIN mail_gateway_messages m ON m.id = a.message_id
) = 'Anschaffungsvorschlag / vorschlag.txt'
AND (
    SELECT count(*) = 2 AND bool_and((item_id IS NULL) = cancelled)
    FROM mail_gateway_appointments
)
