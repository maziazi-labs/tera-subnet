-- The schema of the audit family (Dokumentasi.md Appendix A.4).
--
-- The baseline index is the primary key only.

CREATE TABLE audit_log_entries (
  id uuid PRIMARY KEY,
  instance_id uuid,
  payload jsonb NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  ip_address varchar(64) NOT NULL DEFAULT ''
);
