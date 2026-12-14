SELECT t.id, t.created_at, t.amount,
       (SELECT count(*) FROM app_txn t2 WHERE t2.tenant_id = t.tenant_id AND t2.customer_id = t.customer_id AND t2.created_at <= t.created_at) AS customer_seq
FROM app_txn t WHERE t.tenant_id = $1
ORDER BY t.created_at DESC, t.id DESC OFFSET $2 LIMIT 50;
