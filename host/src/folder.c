/* The folder that the program was started in. The main module opens it once, if anything
   that it calls reads files. */
int sugu_folder = -1;

/* Opens each part from the one before it and never follows a link. A result other than
   zero is a number that std::files knows. */
static int sugu_open_file(sugu_str name, int *file) {
    char part[256];
    int folder = sugu_folder;
    for (uint32_t at = 0;;) {
        uint32_t size = 0;
        while (at + size < name.len && name.ptr[at + size] != '/') ++size;
        bool last = at + size == name.len;
        int failed = 0;
        /* std::files has checked the name. This is the last place that could notice. */
        if (!size || size >= sizeof part
            || (name.ptr[at] == '.' && (size == 1 || (size == 2 && name.ptr[at + 1] == '.')))) failed = 1;
        int next = -1;
        if (!failed) {
            __builtin_memcpy(part, name.ptr + at, size);
            part[size] = 0;
            int how = O_RDONLY | O_NOFOLLOW | O_CLOEXEC | (last ? O_NONBLOCK : O_DIRECTORY);
            do next = openat(folder, part, how);
            while (next < 0 && errno == EINTR);
            if (next < 0) {
                int error = errno;
                char target;
                failed = error == ELOOP ? 1
                    : error == ENOENT || error == ENAMETOOLONG ? 2
                    /* Opening a socket gives one of these, depending on the system. */
                    : (error == ENXIO || error == EOPNOTSUPP) && last ? 3
                    /* Linux says this about a link as well. */
                    : error == ENOTDIR && !last ? (readlinkat(folder, part, &target, 1) >= 0 ? 1 : 2)
                    : 6;
            }
        }
        if (folder != sugu_folder) close(folder);
        if (failed) return failed;
        if (last) {
            *file = next;
            return 0;
        }
        folder = next;
        at += size + 1;
    }
}

static bool sugu_valid(const unsigned char *in, size_t len) {
    for (size_t i = 0; i < len;) {
        size_t took = sugu_part(in + i, len - i);
        if (!took) return false;
        i += took;
    }
    return true;
}

static int sugu_read_open(int file, sugu_str *text, int line, int col) {
    struct stat about;
    if (fstat(file, &about)) return 6;
    if (!S_ISREG(about.st_mode)) return 3;
    if (about.st_size > SUGU_LARGEST_FILE) return 4;
    /* One more than it has, to notice the end without growing. It can grow in the meantime. */
    size_t room = (size_t)about.st_size + 1, len = 0;
    unsigned char *bytes = malloc(room);
    for (;;) {
        if (!bytes) sugu_panic(SUGU_MEMORY, line, col);
        ssize_t got = read(file, bytes + len, room - len);
        if (got < 0 && errno == EINTR) continue;
        if (got < 0) {
            free(bytes);
            return 6;
        }
        len += (size_t)got;
        if (len > SUGU_LARGEST_FILE) {
            free(bytes);
            return 4;
        }
        if (!got) break;
        if (len == room) {
            room = room > SUGU_LARGEST_FILE / 2 ? SUGU_LARGEST_FILE + 1 : room * 2;
            unsigned char *more = realloc(bytes, room);
            if (!more) free(bytes);
            bytes = more;
        }
    }
    bool valid = sugu_valid(bytes, len);
    if (valid) {
        *text = sugu_text(len, line, col);
        if (len) __builtin_memcpy((char *)text->ptr, bytes, len);
    }
    free(bytes);
    return valid ? 0 : 5;
}

static int sugu_read_file(sugu_str name, sugu_str *text, int line, int col) {
    int file, failed = sugu_open_file(name, &file);
    if (failed) return failed;
    failed = sugu_read_open(file, text, line, col);
    close(file);
    return failed;
}
