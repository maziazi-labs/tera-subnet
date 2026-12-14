-- The schema of the Django family (Dokumentasi.md Appendix A.5).
--
-- The baseline indexes are the indexes that the ORM creates for the foreign keys.

CREATE TABLE app_txn (
  id bigserial PRIMARY KEY,
  tenant_id int NOT NULL,
  customer_id int NOT NULL,
  created_at timestamptz NOT NULL,
  amount numeric(12,2) NOT NULL
);

CREATE INDEX app_txn_tenant_id_idx ON app_txn (tenant_id);
CREATE INDEX app_txn_customer_id_idx ON app_txn (customer_id);
