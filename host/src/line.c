static unsigned char sugu_input[1 << 16];
static size_t sugu_input_at, sugu_input_len;
static bool sugu_input_ended;

/* Gives false at the end of the input. */
static bool sugu_read_line(sugu_str *text, int line, int col) {
    unsigned char *held = NULL, *from = NULL;
    size_t len = 0;
    bool ended = false;
    while (!ended) {
        if (sugu_input_at == sugu_input_len) {
            if (sugu_input_ended) break;
            if (fflush(stdout)) sugu_unwritten();
            ssize_t got;
            do got = read(STDIN_FILENO, sugu_input, sizeof sugu_input);
            while (got < 0 && errno == EINTR);
            if (got < 0) sugu_panic(SUGU_INPUT, line, col);
            sugu_input_ended = got == 0;
            sugu_input_at = 0;
            sugu_input_len = (size_t)got;
            if (sugu_input_ended) break;
        }
        unsigned char *part = sugu_input + sugu_input_at;
        size_t rest = sugu_input_len - sugu_input_at;
        unsigned char *end = __builtin_memchr(part, '\n', rest);
        size_t size = end ? (size_t)(end - part) : rest;
        sugu_input_at += size + (end != NULL);
        ended = end != NULL;
        if (ended && !held) {
            from = part;
            len = size;
            break;
        }
        /* The line goes on in the next part of the input. */
        /* A carriage return at the end may still belong to the line end. */
        bool pending = size ? part[size - 1] == '\r' : len && held[len - 1] == '\r';
        if (len + size > (size_t)INT32_MAX + pending) sugu_panic(SUGU_MEMORY, line, col);
        unsigned char *more = realloc(held, len + size + 1);
        if (!more) sugu_panic(SUGU_MEMORY, line, col);
        __builtin_memcpy(more + len, part, size);
        from = held = more;
        len += size;
    }
    if (!ended && !len) return false;
    if (ended && len && from[len - 1] == '\r') --len;
    *text = sugu_text(sugu_utf8(NULL, from, len), line, col);
    if (text->len) sugu_utf8((char *)text->ptr, from, len);
    free(held);
    return true;
}
