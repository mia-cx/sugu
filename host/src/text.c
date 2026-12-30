/* Only computed text has a reference count, immediately before its bytes.
   The native runtime is single-threaded. A job on another thread must
   receive its own copy of the bytes. */
#if defined(SUGU_COUNTED) && !SUGU_COUNTED
#define retain_sugu_str(s) (s)
#define copy_sugu_str(p, src) (*(p) = *(src))
#define drop_sugu_str(p) ((void)(p))
#define store_sugu_str(slot, next) (*(slot) = (next))
#else
static inline uint64_t *sugu_count(sugu_str s) {
    return (uint64_t *)(void *)s.ptr - 1;
}

static inline const sugu_str *retain_sugu_str(const sugu_str *s) {
    if (s->owned) ++*sugu_count(*s);
    return s;
}

static inline void drop_sugu_str(sugu_str *s) {
    if (s->owned && --*sugu_count(*s) == 0) free(sugu_count(*s));
    *s = (sugu_str){0};
}

static inline void store_sugu_str(sugu_str *slot, sugu_str next) {
    sugu_str old = *slot;
    *slot = next;
    drop_sugu_str(&old);
}

/* Keep the copy together. Reading the ownership bit from the source can
   make GCC split an entire struct on every iteration of a preceding loop. */
static inline void copy_sugu_str(sugu_str *slot, const sugu_str *src) {
    sugu_str old = *slot;
    *slot = *src;
    retain_sugu_str(slot);
    drop_sugu_str(&old);
}

static inline sugu_str sugu_text(uint64_t len, int line, int col) {
    if (!len) return (sugu_str){"", 0, 0};
    if (len > INT32_MAX) sugu_panic(SUGU_MEMORY, line, col);
    uint64_t *count = malloc(sizeof *count + (size_t)len);
    if (!count) sugu_panic(SUGU_MEMORY, line, col);
    *count = 1;
    return (sugu_str){(char *)(count + 1), (uint32_t)len, 1};
}

static inline sugu_str sugu_slice(sugu_str s, int32_t a, int32_t b, int line, int col) {
    if (a < 0 || a > b || b > (int32_t)s.len) sugu_panic(SUGU_SLICE, line, col);
    if ((a < (int32_t)s.len && (s.ptr[a] & 192) == 128) ||
        (b < (int32_t)s.len && (s.ptr[b] & 192) == 128))
        sugu_panic(SUGU_BOUNDARY, line, col);
    sugu_str out = sugu_text(b - a, line, col);
    if (out.len) __builtin_memcpy((char *)out.ptr, s.ptr + a, out.len);
    return out;
}

static inline sugu_str sugu_concat(sugu_str a, sugu_str b, int line, int col) {
    sugu_str out = sugu_text((uint64_t)a.len + b.len, line, col);
    if (a.len) __builtin_memcpy((char *)out.ptr, a.ptr, a.len);
    if (b.len) __builtin_memcpy((char *)out.ptr + a.len, b.ptr, b.len);
    return out;
}

static inline sugu_str sugu_join(const sugu_str *parts, int32_t n, sugu_str sep, int line, int col) {
    /* At most INT32_MAX strings and one fewer separators, each at most
       INT32_MAX bytes. Their total always fits in uint64_t. */
    uint64_t len = n ? (uint64_t)(n - 1) * sep.len : 0;
    for (int32_t i = 0; i < n; ++i) len += parts[i].len;
    sugu_str out = sugu_text(len, line, col);
    char *p = (char *)out.ptr;
    for (int32_t i = 0; i < n; ++i) {
        if (i && sep.len) {
            __builtin_memcpy(p, sep.ptr, sep.len);
            p += sep.len;
        }
        if (parts[i].len) {
            __builtin_memcpy(p, parts[i].ptr, parts[i].len);
            p += parts[i].len;
        }
    }
    return out;
}

static inline sugu_str sugu_encode(int32_t value, int line, int col) {
    uint32_t n = (uint32_t)value;
    if (n > 0x10ffff || (n >= 0xd800 && n < 0xe000)) n = 0xfffd;
    uint32_t len = n < 0x80 ? 1 : n < 0x800 ? 2 : n < 0x10000 ? 3 : 4;
    sugu_str text = sugu_text(len, line, col);
    char *to = (char *)text.ptr;
    for (uint32_t i = len; i-- > 1; n >>= 6) to[i] = (char)(0x80 | (n & 0x3f));
    to[0] = (char)(len == 1 ? n : (0xf00u >> len & 0xffu) | n);
    return text;
}

static inline sugu_str sugu_from_int(int32_t value, int line, int col) {
    char digits[11]; /* -2147483648 */
    char *p = digits + sizeof digits;
    uint32_t n = value < 0 ? 0u - (uint32_t)value : (uint32_t)value;
    do {
        *--p = (char)('0' + n % 10);
        n /= 10;
    } while (n);
    if (value < 0) *--p = '-';
    sugu_str out = sugu_text(digits + sizeof digits - p, line, col);
    __builtin_memcpy((char *)out.ptr, p, out.len);
    return out;
}
#endif
