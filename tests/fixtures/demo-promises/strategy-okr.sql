-- The key results keep their values in thousandths as written in the
-- demo plan: the share of open digitised items goes from 40 % to 70 %
-- and stands at 52 %, and no key result has equal baseline and target.
SELECT (
    SELECT count(*) = 1
    FROM okr_key_results
    WHERE baseline_milli = 40000 AND target_milli = 70000 AND current_milli = 52000
)
AND NOT EXISTS (SELECT 1 FROM okr_key_results WHERE baseline_milli = target_milli)
