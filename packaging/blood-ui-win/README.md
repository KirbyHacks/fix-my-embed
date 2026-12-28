# Blood 0.0.25 UI Windows overlay

Patched `pkg/ui/win` files from Blood v0.0.25 (`427981f4d5a53da52eaa1f70b75170bd23c2de46`)
with the open-latency changes: parallel PSO creation, async GPU prewarm, deferred batched
image uploads, and lazy default font slots.

`packaging/build-windows.ps1` and `packaging/build-linux.sh` copy these files over
`$BLOOD_SRC/pkg/ui/win` before building, so the release build does not depend on a
locally modified Blood checkout.
