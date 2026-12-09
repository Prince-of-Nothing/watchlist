$wd = (Get-Location).Path
$vol = "watchlist-linux-target"
$targetVol = Join-Path "C:\Users\Dinusauuuur\RustroverProjects\my-app\watchlist" $vol
docker run --rm -v "$wd:/app" -v "$targetVol:/tmp/target" -e CARGO_TARGET_DIR=/tmp/target -e CARGO_BUILD_JOBS=4 -w /app/src-tauri watchlist-linux-pack sh /src/deb/build.sh 2>&1 | Out-Null; Get-Content /app/artifacts/watchlist_0.1.0_amd64.deb
