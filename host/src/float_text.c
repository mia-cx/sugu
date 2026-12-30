
static inline sugu_str sugu_float_text(double value, int line, int col) {
    char spelled[32];
    int len = sugu_float_spell(spelled, value);
    sugu_str out = sugu_text((uint64_t)len, line, col);
    __builtin_memcpy((char *)out.ptr, spelled, (size_t)len);
    return out;
}

/* Exactly this many digits after the point. A half goes to the even digit. */
static sugu_str sugu_float_fixed(double value, int32_t digits, int line, int col) {
    if (digits < 0 || digits > SUGU_DIGITS_MOST) sugu_panic(SUGU_DIGITS, line, col);
    char raw[440]; /* 309 digits, a point, 100 digits, and room for a longer sign */
    int len = snprintf(raw, sizeof raw, "%.*f", (int)digits, __builtin_fabs(value)), whole = 0;
    while (raw[whole] >= '0' && raw[whole] <= '9') ++whole;
    bool zero = true;
    for (int i = 0; i < len; ++i) if (raw[i] >= '1' && raw[i] <= '9') zero = false;
    bool minus = value < 0 && !zero;
    int point = digits > 0;
    sugu_str out = sugu_text((uint64_t)(minus + whole + point + digits), line, col);
    char *to = (char *)out.ptr;
    if (minus) *to++ = '-';
    __builtin_memcpy(to, raw, (size_t)whole);
    if (point) {
        /* A host may have chosen another sign than the point. */
        to[whole] = '.';
        __builtin_memcpy(to + whole + 1, raw + len - digits, (size_t)digits);
    }
    return out;
}

static uint32_t sugu_float_digits(sugu_str text, uint32_t at) {
    while (at < text.len && text.ptr[at] >= '0' && text.ptr[at] <= '9') ++at;
    return at;
}

/* Reads a number as JSON writes it. A result other than zero is one that std::text knows. */
static int sugu_float_read(sugu_str text, double *value, int line, int col) {
    uint32_t start = text.len && text.ptr[0] == '-', at = sugu_float_digits(text, start), point = at;
    if (at == start || (at > start + 1 && text.ptr[start] == '0')) return 1;
    bool cut = at < text.len && text.ptr[at] == '.';
    if (cut) {
        uint32_t first = at + 1;
        at = sugu_float_digits(text, first);
        if (at == first) return 1;
    }
    if (at < text.len && (text.ptr[at] == 'e' || text.ptr[at] == 'E')) {
        ++at;
        if (at < text.len && (text.ptr[at] == '+' || text.ptr[at] == '-')) ++at;
        uint32_t first = at;
        at = sugu_float_digits(text, first);
        if (at == first) return 1;
    }
    if (at != text.len) return 1;
    /* `strtod` wants a zero at the end, and the sign that the host has chosen. */
    const char *sign = localeconv()->decimal_point;
    size_t wide = __builtin_strlen(sign), rest = text.len - point;
    char near[128], *copy = text.len + wide < sizeof near ? near : malloc(text.len + wide + 1);
    if (!copy) sugu_panic(SUGU_MEMORY, line, col);
    __builtin_memcpy(copy, text.ptr, point);
    char *to = copy + point;
    if (cut) {
        __builtin_memcpy(to, sign, wide);
        to += wide;
        --rest;
    }
    __builtin_memcpy(to, text.ptr + text.len - rest, rest);
    to[rest] = 0;
    *value = strtod(copy, NULL);
    if (copy != near) free(copy);
    return __builtin_fabs(*value) <= __DBL_MAX__ ? 0 : 2;
}
