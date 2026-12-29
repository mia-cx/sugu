Preserve literal matching, two-sided ranking and original page positions.
The starter removes occupied candidates before ranking. That can promote
a weaker match or hide a tie. The winning span must be decided before
checking whether earlier slips already took it.

```text
fails = ["example-port", "tied-after", "partial"]
```
