Sometimes we need to move a camera to another relay without losing
the picture. Add `["route", camera, relay]`. Both names exist in the
original routes, and the new route lasts until changed again.

Return `"ok"` with no equipment activity if the camera is unused or
already on that relay. Otherwise open a replacement feed on the new
relay while the old one is still up. It needs one extra slot during
the change. Use the normal order of checks, attempt numbers and log.

On success switch every tile using that camera to the new feed at once,
close the old feed and close its old link if unused. Return `"ok"`.
On `"full"`, `"relay"` or `"camera"`, clean up any new unused link
and keep the old route and pictures. Future cues and cuts use the
last successful route, even after the camera has been closed.
