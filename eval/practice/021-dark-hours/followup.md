We also have to credit time lost when the dome won't open. An optional
`outages` list gives up to 100 pairs of times on the same night, each
from an earlier to a later time. Remove every minute inside one or more
outages, including each start and excluding each end, before forming
the blocks. A block can span a gap. Its rate comes from its first usable
minute on the original clock. No usable minutes costs zero. Leave all
validity checks on the original times.
