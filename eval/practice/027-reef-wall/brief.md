# The reef wall

We're replacing the video desk at the aquarium. I'd like to run a shift's
button presses through the new desk on paper first. We pay for every open
camera feed. If two galleries show the same ray, they should share it.

Each screen has two ordered rows of camera tiles. Visitors see **live**.
Staff line up the next shot on **preview**. Both start empty and both need
real connections.

The JSON input gives us the following.

- `screens` lists 1 to 8 distinct screen names in the order we service them.
- `routes` maps each of 1 to 20 camera names to the relay it goes through.
  Cameras and relays have separate names. Several cameras can use one relay.
- `slots` is the maximum number of open camera feeds, 1 to 20.
- `fail` lists up to 100 distinct open attempt numbers from 1 to 2,000,
  in any order. Those attempts fail. Others succeed.
- `events` lists up to 100 button presses in order.

All names are 1 to 12 lowercase English letters and numbers are whole.
Screen and relay names in events exist. A cue can include unknown cameras.

## Buttons

Return one result per press. Success gives `"ok"`.

- `["cue", screen, cameras]` replaces just the preview with the given list
  of 1 to 8 camera names. If any name is unknown, return `"unknown"`.
  Otherwise if any repeats, return `"duplicate"`. Check the whole list
  before touching the equipment. Acquire the new row from left to right
  while the old preview is still in use. On success release the old preview.
- `["take", screen]` puts the preview on air and empties the preview.
  Keep its connections and release the old live row. An empty preview
  gives `"empty"` and leaves the live row alone.
- `["clear", screen, side]` empties either `"live"` or `"preview"`,
  releasing that row. Clearing an empty row succeeds.
- `["cut", relay]` removes every tile using that relay. Visit screens in
  the given order, live before preview on each, releasing only those
  tiles. Keep the others in order. The relay can be used again immediately.

## Equipment log

Start with nothing open. There is one feed per camera in use across all
rows and one link per relay with open feeds. To acquire a tile, reuse an
open feed if possible, even at capacity. For a new feed follow these steps.

1. If all slots are in use, stop with `"full"`. Links take no slots.
2. Open the relay link if needed. If that fails, stop with `"relay"`.
3. Open the camera feed on that link. If that fails, close the link if
   unused and stop with `"camera"`.

Number actual open attempts from 1 across the whole shift, including
failures. The attempt number is also the handle on success. Append
`["open", number, name, parent]` on success or
`["fail", number, name, parent]` on failure. Use the relay name and
parent 0 for a link, the camera name and its link's handle for a feed.
Reusing a connection logs nothing and takes no number.

Always release tiles from right to left. As soon as a feed loses its
last tile, close it. Then immediately close its link if no feeds remain
on it. Log each close as `["close", handle]`. Closes always work.

On the first acquisition error, abandon the cue. Release the tiles
already acquired for this attempt in reverse order. Return the error
and keep both original rows. Keep the log and continue numbering.

## End of shift

Return a JSON object with `results` in event order, `views` mapping every
screen to its `live` and `preview` lists after the last press, and `log`
in time order. Include shutdown in the log. After recording the views,
release everything in screen order, live before preview on each.

Here the two pictures share a link.

```json
{"screens":["z"],"routes":{"a":"x","b":"x"},"slots":2,"fail":[],"events":[["cue","z",["a"]],["take","z"],["cue","z",["b"]]]}
```

```json
{"results":["ok","ok","ok"],"views":{"z":{"live":["a"],"preview":["b"]}},"log":[["open",1,"x",0],["open",2,"a",1],["open",3,"b",1],["close",2],["close",3],["close",1]]}
```

And here the camera fails before we can put it on air.

```json
{"screens":["z"],"routes":{"a":"x"},"slots":1,"fail":[2],"events":[["cue","z",["a"]],["take","z"]]}
```

```json
{"results":["camera","empty"],"views":{"z":{"live":[],"preview":[]}},"log":[["open",1,"x",0],["fail",2,"a",1],["close",1]]}
```
