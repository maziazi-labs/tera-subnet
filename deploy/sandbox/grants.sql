-- The rights of the database (Dokumentasi.md section 8.2).
--
-- This file runs in every database, as the owner of the database, before the tables of the
-- family are loaded.

-- The reader may reach the database, and it may not create a temporary table.
GRANT CONNECT ON DATABASE :"dbname" TO reader;
REVOKE TEMP ON DATABASE :"dbname" FROM PUBLIC;

-- The builder owns the tables, so it may create them in the schema of the dataset.
GRANT USAGE, CREATE ON SCHEMA public TO builder;

-- The reader may read the schema, but it may not create an object in it.
GRANT USAGE ON SCHEMA public TO reader;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
