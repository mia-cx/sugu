The person copying a reading sometimes leaves a gap for a patch of
unknown length. Allow one `*` anywhere in the reading. It stands for
zero or more whole pieces, even at the beginning or end. Keep the
meaning of `?`. Neither wildcard accepts a combining mark.

Report one span per possible starting piece, the shortest match from
that start. The span includes pieces covered by the gap. A reading
with just a gap after removing spaces and hyphens gives `"empty"`.
A second gap is `"invalid"`, as is any other reading error. An
asterisk on a strip is still damage.
