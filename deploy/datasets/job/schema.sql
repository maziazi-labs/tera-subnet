-- The schema of the JOB family (Dokumentasi.md Appendix A.3).
--
-- The baseline indexes are the primary keys only.

CREATE TABLE title (
  id int PRIMARY KEY,
  title text NOT NULL,
  production_year int
);

CREATE TABLE name (
  id int PRIMARY KEY,
  name text NOT NULL
);

CREATE TABLE keyword (
  id int PRIMARY KEY,
  keyword text NOT NULL
);

CREATE TABLE company_name (
  id int PRIMARY KEY,
  name text NOT NULL,
  country_code text
);

CREATE TABLE cast_info (
  id int PRIMARY KEY,
  person_id int NOT NULL,
  movie_id int NOT NULL,
  role_id int NOT NULL
);

CREATE TABLE movie_keyword (
  id int PRIMARY KEY,
  movie_id int NOT NULL,
  keyword_id int NOT NULL
);

CREATE TABLE movie_companies (
  id int PRIMARY KEY,
  movie_id int NOT NULL,
  company_id int NOT NULL,
  company_type_id int NOT NULL
);
