-- "Merkliste exportieren" names a team member as product owner and the submitter of "Fernleihe im Konto
-- anzeigen", from outside the team, as stakeholder (STK-02, STK-05).
SELECT
  (SELECT count(*) = 2 FROM requirement_parties p
     JOIN requirements r ON r.id = p.requirement_id
     JOIN users u ON u.id = p.user_id
     WHERE r.title = 'Merkliste exportieren'
       AND ((p.role = 'product_owner' AND u.email = 'clara.hoffmann@example.org')
         OR (p.role = 'stakeholder' AND u.email = 'eva.lindner@example.org')))
