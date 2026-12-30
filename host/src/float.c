
/* Decimal numbers. `float.rs` follows the same rules, digit for digit. A program may
   have the zero with a sign in it, but nothing that is visible shows it. */
static inline double sugu_float_finite(double value, int line, int col) {
    if (__builtin_expect(!(__builtin_fabs(value) <= __DBL_MAX__), 0)) sugu_panic(SUGU_FLOAT, line, col);
    return value;
}

static inline double sugu_float_div(double a, double b, int line, int col) {
    if (__builtin_expect(b == 0, 0)) sugu_panic(SUGU_DIVIDE, line, col);
    return sugu_float_finite(a / b, line, col);
}

static inline double sugu_float_rem(double a, double b, int line, int col) {
    if (__builtin_expect(b == 0, 0)) sugu_panic(SUGU_DIVIDE, line, col);
    return __builtin_fmod(a, b);
}

static inline double sugu_float_sqrt(double value, int line, int col) {
    if (__builtin_expect(value < 0, 0)) sugu_panic(SUGU_ROOT, line, col);
    return __builtin_sqrt(value);
}

/* Cuts a number to a whole one. Those that can't fit in an Int after rounding are gone. */
static inline int64_t sugu_float_cut(double value, int line, int col) {
    if (__builtin_expect(!(__builtin_fabs(value) < 4294967296.0), 0)) sugu_panic(SUGU_OVERFLOW, line, col);
    return (int64_t)value;
}

static inline int32_t sugu_float_int(int64_t value, int line, int col) {
    if (__builtin_expect(value != (int32_t)value, 0)) sugu_panic(SUGU_OVERFLOW, line, col);
    return (int32_t)value;
}

static inline int32_t sugu_float_round(double value, int line, int col) {
    int64_t whole = sugu_float_cut(value, line, col);
    double rest = value - (double)whole; /* exact */
    return sugu_float_int(whole + (rest >= 0.5) - (rest <= -0.5), line, col);
}

static inline int32_t sugu_float_floor(double value, int line, int col) {
    int64_t whole = sugu_float_cut(value, line, col);
    return sugu_float_int(whole - ((double)whole > value), line, col);
}

static inline int32_t sugu_float_ceil(double value, int line, int col) {
    int64_t whole = sugu_float_cut(value, line, col);
    return sugu_float_int(whole + ((double)whole < value), line, col);
}
