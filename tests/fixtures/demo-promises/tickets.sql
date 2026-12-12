-- The answered demo ticket is due three days after it opened (to the second).
SELECT count(*) > 0 AND bool_and(manual_due_at = date_trunc('second', created_at) + interval '3 days')
FROM tickets WHERE manual_due_at IS NOT NULL
