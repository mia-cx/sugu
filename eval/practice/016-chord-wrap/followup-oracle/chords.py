"""Chords in square brackets, and moving them up or down."""

import re

CHORD = re.compile(r"\[([^ \[\]]+)\]")
NOTE = re.compile(r"([A-G])([#b]?)")
NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]


def moved_note(note, shift):
    letter, sign = note.groups()
    return NAMES[(NAMES.index(letter) + {"#": 1, "b": -1, "": 0}[sign] + shift) % 12]


def moved_chord(chord, shift):
    root = NOTE.match(chord)
    if not root:
        return chord
    kind, slash, bass = chord[root.end():].partition("/")
    low = NOTE.match(bass)
    if low:
        bass = moved_note(low, shift) + bass[low.end():]
    return moved_note(root, shift) + kind + slash + bass


def moved(line, shift):
    """Move all chords in a line by a number of semitones."""
    return CHORD.sub(lambda chord: f"[{moved_chord(chord[1], shift)}]", line)
