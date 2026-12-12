WITH recent AS (
  SELECT e.id, e.payload->>'kind' AS kind, e.created_at
  FROM events e
  WHERE e.created_at >= DATE '2026-01-01' AND e.created_at < DATE '2026-02-01'
    AND e.payload @> '{"a": 1}'::jsonb
    AND e.name ILIKE '%foo%'
)
SELECT t.tenant_id,
       count(*) FILTER (WHERE r.kind = 'x') AS n_x,
       sum(o.amount) OVER (PARTITION BY t.tenant_id ORDER BY o.created_at ROWS BETWEEN 2 PRECEDING AND CURRENT ROW) AS running,
       l.top
FROM tenants t
JOIN recent r ON r.id = t.id
LEFT JOIN LATERAL (SELECT max(o2.amount) AS top FROM orders o2 WHERE o2.tenant_id = t.tenant_id) l ON TRUE
JOIN orders o ON o.tenant_id = t.tenant_id
GROUP BY t.tenant_id, l.top, o.amount, o.created_at
ORDER BY 1 LIMIT 10 OFFSET 0;
