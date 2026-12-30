/* The size of the UTF-8 character at the start, or 0 if there is none. `bad` gets the
   size of the longest part that could have started one. */
static size_t sugu_part_of(const unsigned char *in, size_t len, size_t *bad) {
    unsigned char first = in[0], low = 0x80, high = 0xBF;
    int follow = first < 0x80 ? 0
        : first >= 0xC2 && first <= 0xDF ? 1
        : first >= 0xE0 && first <= 0xEF ? 2
        : first >= 0xF0 && first <= 0xF4 ? 3 : -1;
    /* These would encode a character twice, half of one or none. */
    if (first == 0xE0) low = 0xA0;
    if (first == 0xED) high = 0x9F;
    if (first == 0xF0) low = 0x90;
    if (first == 0xF4) high = 0x8F;
    size_t took = 1;
    while (follow > 0 && took < len && in[took] >= low && in[took] <= high) {
        ++took;
        --follow;
        low = 0x80;
        high = 0xBF;
    }
    *bad = took;
    return follow ? 0 : took;
}

static inline size_t sugu_part(const unsigned char *in, size_t len) {
    size_t bad;
    return sugu_part_of(in, len, &bad);
}

/* Copies text and replaces each longest invalid part with U+FFFD, as browsers do.
   Returns the length of the result, also without a place to put it. */
static inline size_t sugu_utf8(char *out, const unsigned char *in, size_t len) {
    size_t n = 0;
    for (size_t i = 0; i < len;) {
        size_t took, valid = sugu_part_of(in + i, len - i, &took), size = valid ? took : 3;
        if (out) __builtin_memcpy(out + n, valid ? in + i : (const unsigned char *)"\xEF\xBF\xBD", size);
        n += size;
        i += took;
    }
    return n;
}
