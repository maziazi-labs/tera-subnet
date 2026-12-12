FROM mirror.gcr.io/library/postgres:16
ENV PGDATA=/pgdata
RUN mkdir -p /pgdata && chown postgres:postgres /pgdata && chmod 700 /pgdata
USER postgres
RUN set -e; B=/usr/lib/postgresql/16/bin; \
    $B/initdb -D /pgdata -A trust >/dev/null; \
    $B/pg_ctl -D /pgdata -o "-c listen_addresses='' -c unix_socket_directories=/tmp -c max_parallel_workers_per_gather=0 -c jit=off -c autovacuum=off" -w start >/dev/null; \
    $B/psql -h /tmp -d postgres -v ON_ERROR_STOP=1 \
      -c "create table big as select g as id, (g%1000) as k, md5(g::text) as pad from generate_series(1,2000000) g" \
      -c "set default_statistics_target=10000" -c "vacuum (freeze, analyze) big"; \
    $B/pg_ctl -D /pgdata -m fast -w stop >/dev/null
