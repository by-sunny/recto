#!/bin/bash
debian=debian:12@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6
ubuntu=ubuntu:22.04@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f
scripts=("$@")
run() {
    for script in "${scripts[@]}"; do
        docker run --rm --cap-add SYS_PTRACE --volume "$PWD:$PWD" --workdir "$PWD" "$1" \
            .github/probe/inside.sh "probe/$2/$script" "$script"
    done > "$2.txt" 2>&1
}
run "$debian" debian &
run "$ubuntu" ubuntu &
wait
cat debian.txt
echo ======
cat ubuntu.txt
