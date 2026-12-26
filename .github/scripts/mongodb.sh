#!/usr/bin/env bash
# Starts MongoDB as a replica set of one server, because only those have transactions.
set -euo pipefail

image=$(sed -n 's/^ *image: \(.*mongodb-community-server@.*\)$/\1/p' compat/services.yml)
port=${1:-27017}
# On Linux 6.19 and newer MongoDB crashes without this setting, and the image refuses to start it
docker run --detach --name "mongodb-$port" --publish "$port:$port" \
  --env GLIBC_TUNABLES=glibc.pthread.rseq=1 --entrypoint mongod "$image" \
  --bind_ip_all --port "$port" --replSet rs0
run() {
  docker exec "mongodb-$port" mongosh --port "$port" --quiet --eval "$1"
}
for _ in {1..60}; do
  if run "rs.initiate({ _id: 'rs0', members: [{ _id: 0, host: '127.0.0.1:$port' }] })"; then
    break
  fi
  sleep 1
done
for _ in {1..60}; do
  if run 'quit(db.hello().isWritablePrimary ? 0 : 1)'; then
    exit 0
  fi
  sleep 1
done
docker logs --tail 50 "mongodb-$port"
exit 1
