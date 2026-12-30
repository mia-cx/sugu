/* The folder that the program was started in. The main module opens it once, if anything
   that it calls reads or writes files. */
int sugu_folder = -1;

static int sugu_open_at(int folder, const char *part, int how, mode_t mode) {
    int next;
    do next = openat(folder, part, how | O_NOFOLLOW | O_CLOEXEC, mode);
    while (next < 0 && errno == EINTR);
    return next;
}

static void sugu_close_folder(int folder) {
    if (folder != sugu_folder) close(folder);
}

/* Finds the folder that a file is in, and the last part of its name. Opens each part from
   the one before it and never follows a link. A result other than zero is a number that
   std::files knows. */
static int sugu_reach(sugu_str name, int *folder, char part[256]) {
    *folder = sugu_folder;
    for (uint32_t at = 0;;) {
        uint32_t size = 0;
        while (at + size < name.len && name.ptr[at + size] != '/') ++size;
        int failed = 0, next = -1;
        /* std::files has checked the name. This is the last place that could notice. */
        if (!size || size > 255 || __builtin_memchr(name.ptr + at, 0, size)
            || (name.ptr[at] == '.' && (size == 1 || (size == 2 && name.ptr[at + 1] == '.')))) failed = 1;
        else {
            __builtin_memcpy(part, name.ptr + at, size);
            part[size] = 0;
            if (at + size == name.len) return 0;
            next = sugu_open_at(*folder, part, O_RDONLY | O_DIRECTORY, 0);
            if (next < 0) {
                int error = errno;
                char target;
                failed = error == ELOOP ? 1
                    : error == ENOENT || error == ENAMETOOLONG ? 2
                    /* Linux says this about a link as well. */
                    : error == ENOTDIR ? (readlinkat(*folder, part, &target, 1) >= 0 ? 1 : 2)
                    : 6;
            }
        }
        sugu_close_folder(*folder);
        if (failed) return failed;
        *folder = next;
        at += size + 1;
    }
}

static int sugu_open_file(sugu_str name, int *file) {
    char part[256];
    int folder, failed = sugu_reach(name, &folder, part);
    if (failed) return failed;
    *file = sugu_open_at(folder, part, O_RDONLY | O_NONBLOCK, 0);
    int error = errno;
    sugu_close_folder(folder);
    return *file >= 0 ? 0
        : error == ELOOP ? 1
        : error == ENOENT || error == ENAMETOOLONG ? 2
        /* Opening a socket gives one of these, depending on the system. */
        : error == ENXIO || error == EOPNOTSUPP ? 3
        : 6;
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

/* Opens the file that may be replaced, or gives -1 if there is none. It is opened as if to
   write into it, because a rename alone would also replace one that is read-only. */
static int sugu_replaceable(int folder, const char *part, int *old) {
    *old = sugu_open_at(folder, part, O_WRONLY | O_NONBLOCK, 0);
    if (*old < 0) {
        return errno == ENOENT ? 0
            : errno == ELOOP ? 1
            : errno == EISDIR || errno == ENXIO || errno == EOPNOTSUPP ? 3
            : 6;
    }
    struct stat about;
    return fstat(*old, &about) ? 6 : S_ISREG(about.st_mode) ? 0 : 3;
}

/* Copies the access list. Some disks don't have any, and a new file can get one from its
   folder. */
static bool sugu_keep_list(int old, int file) {
#ifdef __APPLE__
    acl_t list = acl_get_fd(old);
    if (!list) {
        if (errno != ENOENT && errno != ENOTSUP && errno != EOPNOTSUPP) return false;
        list = acl_get_fd(file);
        if (!list) return errno == ENOENT || errno == ENOTSUP || errno == EOPNOTSUPP;
        acl_free(list);
        list = acl_init(1);
        if (!list) return false;
    }
    bool kept = !acl_set_fd(file, list);
    acl_free(list);
    return kept;
#else
    static const char name[] = "system.posix_acl_access";
    char list[4096];
    ssize_t size = fgetxattr(old, name, list, sizeof list);
    if (size >= 0) return !fsetxattr(file, name, list, (size_t)size, 0);
    if (errno != ENODATA && errno != EOPNOTSUPP) return false;
    return !fremovexattr(file, name) || errno == ENODATA || errno == EOPNOTSUPP;
#endif
}

/* Gives the new file the owner, group, access list and mode of the old one. If one of them
   can't be kept, the write fails, because somebody else might be able to read the text. */
static bool sugu_keep(int old, int file) {
    struct stat was, is;
    /* New text must not run as somebody else. */
    if (fstat(old, &was) || fstat(file, &is) || was.st_mode & 07000) return false;
    if ((was.st_uid != is.st_uid || was.st_gid != is.st_gid) && fchown(file, was.st_uid, was.st_gid)) return false;
    return sugu_keep_list(old, file) && !fchmod(file, was.st_mode & 0777);
}

/* Puts the text into a new file beside the wanted one, which then takes the name in one
   step. So whoever opens the file sees all of the old text or all of the new one. */
static int sugu_write_new(int folder, const char *part, sugu_str text, bool overwrite, int old) {
    static unsigned next;
    char hidden[64];
    int file;
    do {
        /* Some disks don't tell capital letters apart. */
        do snprintf(hidden, sizeof hidden, ".sugu-%ld-%u", (long)getpid(), next++);
        while (!strcasecmp(hidden, part));
        /* Nobody else can read it before it has the permissions of the old file. */
        file = sugu_open_at(folder, hidden, O_WRONLY | O_CREAT | O_EXCL, old < 0 ? 0666 : 0600);
        /* Left behind by a program that was stopped by force. */
    } while (file < 0 && errno == EEXIST);
    if (file < 0) return 6;
    int failed = old >= 0 && !sugu_keep(old, file) ? 6 : 0;
    for (size_t at = 0; !failed && at < text.len;) {
        ssize_t put = write(file, text.ptr + at, text.len - at);
        if (put > 0) at += (size_t)put;
        else if (put == 0 || errno != EINTR) failed = 6;
    }
    /* Some disks notice only now that they are full. */
    if (close(file)) failed = 6;
    if (!failed && overwrite) {
        if (!renameat(folder, hidden, folder, part)) return 0;
        failed = errno == EISDIR ? 3 : 6;
    } else if (!failed && linkat(folder, hidden, folder, part, 0)) {
        failed = errno == EEXIST ? 7 : 6;
    }
    unlinkat(folder, hidden, 0);
    return failed;
}

static int sugu_put_file(sugu_str name, sugu_str text, bool overwrite) {
    if (text.len > SUGU_LARGEST_FILE) return 4;
    char part[256], target;
    int folder, old = -1, failed = sugu_reach(name, &folder, part);
    if (failed) return failed;
    if (overwrite) failed = sugu_replaceable(folder, part, &old);
    /* This tells whether anything has the name, also a link that leads nowhere. */
    else if (readlinkat(folder, part, &target, 1) >= 0 || errno == EINVAL) failed = 7;
    if (!failed) failed = sugu_write_new(folder, part, text, overwrite, old);
    if (old >= 0) close(old);
    sugu_close_folder(folder);
    return failed;
}
