Dragging several selected markers to the left in the audio editor can pile them up at frame zero. Fix `shift` in `timeline` so they move as a group. For example, dragging selected markers at frames 3 and 8 left by 5 should leave them at 0 and 5.

Use the requested shift unless it would put a selected marker before zero. In that case stop the whole group when its earliest marker reaches zero. Markers can be in any order. Keep their order, selection and the positions of unselected markers unchanged. Nothing selected means nothing moves.

Frames start nonnegative. The requested shift can be positive, negative or zero, and adding it to any frame fits in a signed 32-bit integer. Keep the public interface unchanged.
