#!/bin/sh
# Only the short-lived test and its children see this private network.
set -eu
: "${MELISSA_BIN:?Set MELISSA_BIN}"
: "${LLAMA_SERVER:?Set LLAMA_SERVER}"
: "${LOCAL_GGUF:?Set LOCAL_GGUF}"
export PYTHONDONTWRITEBYTECODE=1
case "${1:-browser}" in
  browser) export STUDIO_ANSWER_BROWSER=1; set -- python3 -B tools/studio-tests/answer_model.py ;;
  bench) unset STUDIO_ANSWER_BROWSER STUDIO_ANSWER_SLEEP; set -- python3 -B tools/studio-tests/answer_bench.py ;;
  trace) set -- sh tools/studio-tests/trace_local.sh answer ;;
  *) exit 2 ;;
esac
exec unshare --user --map-root-user --net sh -ec '
  ip link set dev lo up
  test "$(ip -o link show | wc -l)" -eq 1
  test -z "$(ip route show default)"
  test -z "$(ip -6 route show default)"
  ip -br address >&2
  exec "$@"
' offline "$@"
