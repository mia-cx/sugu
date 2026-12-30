
/* The text that `print` shows: the fewest digits that read back as the same number when it
   is rounded to them. Returns the length, at most 24. */
static int sugu_float_spell(char out[32], double value) {
    if (value == 0) {
        __builtin_memcpy(out, "0.0", 3);
        return 3;
    }
    char raw[48], digits[17], *to = out;
    /* Up to 15 digits survive the way to a Float and back, so fewer are among them, except
       in the smallest numbers. */
    int after = __builtin_fabs(value) < __DBL_MIN__ ? 0 : 14;
    for (;; ++after) {
        snprintf(raw, sizeof raw, "%.*e", after, value);
        if (after == 16 || strtod(raw, NULL) == value) break;
    }
    const char *at = raw;
    int n = 0, exponent = 0;
    if (*at == '-') *to++ = *at++;
    /* A host may have chosen another sign than the point. */
    for (; *at != 'e'; ++at) if (*at >= '0' && *at <= '9') digits[n++] = *at;
    bool below = *++at == '-';
    while (*++at) exponent = exponent * 10 + (*at - '0');
    if (below) exponent = -exponent;
    while (n > 1 && digits[n - 1] == '0') --n;
    if (exponent < -4 || exponent > 15) {
        *to++ = digits[0];
        if (n > 1) {
            *to++ = '.';
            __builtin_memcpy(to, digits + 1, (size_t)n - 1);
            to += n - 1;
        }
        return (int)(to - out) + snprintf(to, 8, "e%d", exponent);
    }
    if (exponent < 0) {
        *to++ = '0';
        *to++ = '.';
        for (int i = -1; i > exponent; --i) *to++ = '0';
        for (int i = 0; i < n; ++i) *to++ = digits[i];
        return (int)(to - out);
    }
    for (int i = 0; i <= exponent; ++i) *to++ = i < n ? digits[i] : '0';
    *to++ = '.';
    if (n <= exponent + 1) *to++ = '0';
    for (int i = exponent + 1; i < n; ++i) *to++ = digits[i];
    return (int)(to - out);
}
