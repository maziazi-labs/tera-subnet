SELECT (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'login') AS logins,
       (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'logout') AS logouts,
       (SELECT count(DISTINCT payload->>'actor_id') FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2) AS actors;
