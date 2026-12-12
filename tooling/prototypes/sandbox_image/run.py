import subprocess, time, json, re, sys
IMG="pgfin-bake:test"
def sh(cmd, check=True):
    r = subprocess.run(cmd, shell=True, capture_output=True, text=True)
    if check and r.returncode: raise RuntimeError(cmd+"\n"+r.stdout+r.stderr)
    return r
t=time.perf_counter(); sh(f"docker build -q -t {IMG} .", check=True); print("build_s", round(time.perf_counter()-t,1))
print("image", sh(f"docker images {IMG} --format '{{{{.Size}}}}'").stdout.strip())
FLAGS=("--network=none --cpus=1 --memory=1g --memory-swap=1g --pids-limit=256 --cap-drop=ALL "
       "--security-opt=no-new-privileges --tmpfs /tmp:rw,size=256m --tmpfs /var/run/postgresql:rw,mode=1777")
PGOPT=("postgres -c listen_addresses='' -c unix_socket_directories=/var/run/postgresql "
       "-c max_parallel_workers_per_gather=0 -c jit=off -c autovacuum=off -c shared_buffers=256MB -c fsync=off")
def start(name, extra=""):
    t=time.perf_counter()
    sh(f"docker run -d --rm --name {name} {FLAGS} {extra} {IMG} {PGOPT}")
    for _ in range(200):
        r=sh(f"docker exec {name} pg_isready -h /var/run/postgresql", check=False)
        if r.returncode==0: return time.perf_counter()-t
        time.sleep(0.1)
    return None
def psql(name, sql):
    return sh(f"docker exec {name} psql -h /var/run/postgresql -d postgres -At -c \"{sql}\"", check=False)
def buffers(name, q):
    r=psql(name, f"EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {q}")
    j=json.loads(r.stdout)[0]["Plan"]
    return j["Shared Hit Blocks"]+j["Shared Read Blocks"]+j.get("Temp Read Blocks",0)+j.get("Temp Written Blocks",0), j["Node Type"], round(j["Total Cost"],1)
Q="select count(*) from big where k=5"
print("== case 1: writable rootfs, baked data, 1 container per candidate")
for i in (1,2):
    n=f"cand{i}"; ready=start(n); print(n,"ready_s",None if ready is None else round(ready,2))
    print(n,"baseline",buffers(n,Q))
    if i==1:
        t=time.perf_counter(); print(n,"create_index", psql(n,"create index ix_k on big(k)").stdout.strip(), round(time.perf_counter()-t,2),"s")
        print(n,"with index",buffers(n,Q))
        print(n,"size", sh(f"docker ps -s --filter name={n} --format '{{{{.Size}}}}'").stdout.strip())
    else:
        print(n,"index leaked from cand1?", psql(n,"select count(*) from pg_indexes where indexname='ix_k'").stdout.strip())
    sh(f"docker stop -t 2 {n}", check=False)
print("== case 2: --read-only rootfs (no data volume)")
r=sh(f"docker run -d --rm --name ro1 --read-only {FLAGS} {IMG} {PGOPT}", check=False)
time.sleep(4)
print("ro1 running:", sh("docker ps --filter name=ro1 --format '{{.Names}}'", check=False).stdout.strip() or "NO (exited)")
print(sh("docker logs ro1 2>&1 | tail -3", check=False).stdout.strip())
sh("docker rm -f ro1", check=False)
print("== case 3: data dir as ':ro' bind of a host copy (spec §8.1 as written)")
sh("rm -rf /tmp/pgcopy; mkdir -p /tmp/pgcopy", check=False)
sh(f"docker create --name cp0 {IMG}", check=False); sh("docker cp cp0:/pgdata /tmp/pgcopy/ ", check=False); sh("docker rm cp0", check=False)
r=sh(f"docker run -d --rm --name ro2 {FLAGS} -v /tmp/pgcopy/pgdata:/pgdata:ro {IMG} {PGOPT}", check=False)
time.sleep(4)
print("ro2 running:", sh("docker ps --filter name=ro2 --format '{{.Names}}'", check=False).stdout.strip() or "NO (exited)")
print(sh("docker logs ro2 2>&1 | tail -3", check=False).stdout.strip())
sh("docker rm -f ro2", check=False)
