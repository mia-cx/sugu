So our choir folder is made with that small program that takes the typed songs and wraps them to
the width of the page, and it's lovely, but now the guitarists have joined and they want chords.
I've been typing chords by hand above the finished lines, and every time we change the page
width I have to do it all again. Can the program do it please?

What it does now, and should go on doing exactly the same for songs without chords: the first
line of the input is the page width in characters, after that come the songs. `# ` starts a
heading, which gets underlined. Blank lines separate verses. Verses are numbered, starting from
1 again after each heading, and a block that starts with `>` is a refrain, which isn't numbered
and stands further in. Lines that are too long are wrapped between words and go on two columns
further in. Several spaces in a row count as one, and a word that's too long for a whole line
simply sticks out.

What I'd like: I type the chord in square brackets right before the letter where it's played, so
`A[Am]ma[G]zing`. The chord is taken out of the text and goes on a line of its own above, its
first character exactly above that letter. A chord can also come after the last letter of a
word, and then it stands above the spot just behind it. Or it can stand on its own between
spaces, for a chord that is played in a pause. Then treat it like a word without letters: it
has a space on both sides like every word, but takes up no room itself in the line of text.

Now the tricky bits, which I've thought about a lot because I've been doing this by hand:

- Between two chords on the same line there has to be at least one space, or nobody can read
  them. If the chords come too close, pull the text apart just before the second chord, by as
  much as is needed and no more. If that is inside a word, so with letters of the word before it
  and after it, fill the hole with hyphens. Otherwise use spaces.
- A line may be as wide as the page and no wider, chords included. A chord often sticks out
  further than the word below it. As now, put as many words on a line as will fit, and count the
  pulling apart when you check. On the next line you start afresh, so there's nothing to keep
  away from. And if a single word with its chords is too wide for a whole line, it sticks out as
  it does now.
- Lines without any chord don't get an empty line above. If a line has only chords and no text
  at all, leave the text line out. The verse number does count as text.
- Verse numbers stay with the text, not with the chords.

A chord in brackets is `[`, then at least one character, then `]`, with no spaces or other
brackets in between. Anything else with brackets, say `[2x` or `[]` or `[all sing]`, is ordinary
text like today. And headings are never touched.

I count characters the way the program does already, one for each Unicode code point. No line of
the output ends in spaces. There are no tabs in the songs.

Here's one the way I want it:

```text
30
# Morning

[C]Early in the [Gm7]mor[Am]ning, when the
birds a[F]wake

> [C]La la [Csus4] [C]la
```

```text
Morning
=======

    C            Gm7 Am
1.  Early in the mor-ning,
      when the
           F
    birds awake

      C     Csus4 C
      La la       la
```

And without chords, as it was:

```text
18
# Evening
The sun goes down behind   the hill

>sleep now
```

```text
Evening
=======

1.  The sun goes
      down behind
      the hill

      sleep now
```
