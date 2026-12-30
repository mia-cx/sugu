/* Copies text and replaces each longest invalid part with U+FFFD, as browsers do.
   Returns the length of the result, also without a place to put it. */
static size_t sugu_utf8(char *out, const unsigned char *in, size_t len) {
    size_t n = 0;
    for (size_t i = 0; i < len;) {
        unsigned char first = in[i], low = 0x80, high = 0xBF;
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
        while (follow > 0 && i + took < len && in[i + took] >= low && in[i + took] <= high) {
            ++took;
            --follow;
            low = 0x80;
            high = 0xBF;
        }
        size_t size = follow ? 3 : took;
        if (out) __builtin_memcpy(out + n, follow ? (const unsigned char *)"\xEF\xBF\xBD" : in + i, size);
        n += size;
        i += took;
    }
    return n;
}
