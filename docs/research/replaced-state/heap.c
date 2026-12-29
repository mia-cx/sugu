#include <malloc.h>
#include <stddef.h>

/* glibc footprint, including free chunks and allocator metadata. */
size_t heap_bytes(void) {
    struct mallinfo2 m = mallinfo2();
    return m.arena + m.hblkhd;
}
