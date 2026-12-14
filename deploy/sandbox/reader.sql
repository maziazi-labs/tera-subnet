-- The rights of the reader on the tables of the dataset (Dokumentasi.md section 8.2).
--
-- This file runs in every database, as the role `builder`, after the tables of the family
-- are loaded: the tables belong to the builder, so the builder writes the grants.

-- The reader may read every table of the dataset, and it may read nothing else.
GRANT SELECT ON ALL TABLES IN SCHEMA public TO reader;

-- A table that the builder creates later is readable as well.
ALTER DEFAULT PRIVILEGES FOR ROLE builder IN SCHEMA public GRANT SELECT ON TABLES TO reader;
