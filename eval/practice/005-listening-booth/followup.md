We've added a patch switch. A visitor can move to another booth
without waiting for us to cue everything again.

`["swap", a, b]` exchanges the live programmes of two distinct booths.
One can be silent, so this can move a programme to a previously unused
booth. Log just `["swap"]`. If both are silent, log just `["silent"]`.
Neither case can fault.

Keep all equipment attached to its programme. When a programme is
later stopped or replaced, release it at its new booth. Preparations
stay put, including any that will replace the programme just moved in.
