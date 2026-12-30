
/* Starts other programs. The same rules as `processes.rs`, except that a native program
   has no list of allowed ones and looks a name up itself. */
extern char **environ;

/* What the last program wrote to both its outputs, until std::process takes it. */
static struct sugu_wrote {
    unsigned char *bytes;
    size_t len, room;
} sugu_wrote[2];

/* The full path of a program below one of the folders in PATH that begin with `/`, for the
   caller to free. */
static char *sugu_find_program(sugu_str name) {
    const char *folders = getenv("PATH");
    while (folders && *folders) {
        size_t size = strcspn(folders, ":");
        if (*folders == '/') {
            char *path = malloc(size + name.len + 2);
            /* Without memory, another folder must not win. */
            if (!path) return NULL;
            struct stat about;
            __builtin_memcpy(path, folders, size);
            path[size] = '/';
            __builtin_memcpy(path + size + 1, name.ptr, name.len);
            path[size + 1 + name.len] = 0;
            if (!stat(path, &about) && S_ISREG(about.st_mode) && !access(path, X_OK)) return path;
            free(path);
        }
        folders += size + (folders[size] == ':');
    }
    return NULL;
}

/* A pipe that other programs don't inherit, away from the three standard numbers. */
static bool sugu_pipe(int ends[2]) {
    int low[2];
    if (pipe(low)) return false;
    for (int i = 0; i < 2; ++i) {
        ends[i] = fcntl(low[i], F_DUPFD_CLOEXEC, 3);
        close(low[i]);
    }
    if (ends[0] >= 0 && ends[1] >= 0) return true;
    for (int i = 0; i < 2; ++i) {
        if (ends[i] >= 0) close(ends[i]);
        ends[i] = -1;
    }
    return false;
}

/* Reads until both are closed. Whichever has something is read, so a program that fills one
   of them never waits for the other. Closes both. */
static int sugu_read_both(int out, int err, int line, int col) {
    struct pollfd waiting[2] = {{out, POLLIN, 0}, {err, POLLIN, 0}};
    int failed = 0;
    while (!failed && (waiting[0].fd >= 0 || waiting[1].fd >= 0)) {
        if (poll(waiting, 2, -1) < 0) {
            if (errno != EINTR) failed = 4;
            continue;
        }
        for (int i = 0; i < 2 && !failed; ++i) {
            if (waiting[i].fd < 0 || !waiting[i].revents) continue;
            struct sugu_wrote *to = &sugu_wrote[i];
            if (to->room - to->len < 65536) {
                size_t room = to->room ? to->room * 2 : 131072;
                unsigned char *more = realloc(to->bytes, room);
                if (!more) sugu_panic(SUGU_MEMORY, line, col);
                to->bytes = more;
                to->room = room;
            }
            ssize_t got = read(waiting[i].fd, to->bytes + to->len, 65536);
            if (got < 0 && errno == EINTR) continue;
            if (got < 0) failed = 4;
            else if (!got) {
                close(waiting[i].fd);
                waiting[i].fd = -1;
            } else {
                to->len += (size_t)got;
                if (sugu_wrote[0].len + sugu_wrote[1].len > SUGU_LARGEST_OUTPUT) failed = 3;
            }
        }
    }
    for (int i = 0; i < 2; ++i) if (waiting[i].fd >= 0) close(waiting[i].fd);
    return failed;
}

/* A result other than zero is a number that std::process knows. */
static int sugu_run_program(sugu_str name, const sugu_str *args, int32_t count, int32_t *status,
                            int line, int col) {
    size_t bytes = 0;
    for (int32_t i = 0; i < count; ++i) {
        if (args[i].len && __builtin_memchr(args[i].ptr, 0, args[i].len)) return 2;
        bytes += (size_t)args[i].len + 1;
    }
    if (!name.len || __builtin_memchr(name.ptr, '/', name.len) || __builtin_memchr(name.ptr, 0, name.len)) return 1;
    /* Whoever watches sees what was printed before the program does anything. */
    if (fflush(stdout)) sugu_unwritten();
    char *path = sugu_find_program(name);
    if (!path) return 4;
    if (bytes > SUGU_MOST_ARGUMENTS) {
        free(path);
        return 4;
    }
    char **given = malloc(((size_t)count + 2) * sizeof *given), *text = malloc(bytes + 1), *to = text;
    if (!given || !text) sugu_panic(SUGU_MEMORY, line, col);
    given[0] = path;
    for (int32_t i = 0; i < count; ++i) {
        given[i + 1] = to;
        if (args[i].len) __builtin_memcpy(to, args[i].ptr, args[i].len);
        to += args[i].len;
        *to++ = 0;
    }
    given[count + 1] = NULL;
    /* If whoever started us ignored this signal, the system would forget the status, and a
       program that ran would look as if it hadn't. */
    signal(SIGCHLD, SIG_DFL);
    int out[2] = {-1, -1}, err[2] = {-1, -1}, failed = 4;
    pid_t child;
    posix_spawn_file_actions_t actions;
    if (sugu_pipe(out) && sugu_pipe(err) && !posix_spawn_file_actions_init(&actions)) {
        if (!posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0)
            && !posix_spawn_file_actions_adddup2(&actions, out[1], 1)
            && !posix_spawn_file_actions_adddup2(&actions, err[1], 2)
            /* With `p`, because Rust uses that one, and macOS treats a script without `#!`
               differently in both. The path has a `/`, so nothing is looked up. */
            && !posix_spawnp(&child, path, &actions, NULL, given, environ)) failed = 0;
        posix_spawn_file_actions_destroy(&actions);
    }
    free(path);
    free(given);
    free(text);
    if (out[1] >= 0) close(out[1]);
    if (err[1] >= 0) close(err[1]);
    if (failed) {
        if (out[0] >= 0) close(out[0]);
        if (err[0] >= 0) close(err[0]);
        return failed;
    }
    sugu_wrote[0].len = sugu_wrote[1].len = 0;
    failed = sugu_read_both(out[0], err[0], line, col);
    /* Both pipes are closed. Nothing waits for what the program itself started. */
    if (failed) kill(child, SIGKILL);
    int ended;
    pid_t waited;
    do waited = waitpid(child, &ended, 0);
    while (waited < 0 && errno == EINTR);
    if (!failed && waited < 0) failed = 4;
    if (failed) {
        for (int i = 0; i < 2; ++i) {
            free(sugu_wrote[i].bytes);
            sugu_wrote[i] = (struct sugu_wrote){0};
        }
        return failed;
    }
    *status = WIFEXITED(ended) ? WEXITSTATUS(ended) : -WTERMSIG(ended);
    return 0;
}

/* Takes what the program wrote. Bytes that aren't UTF-8 are corrected as in input. */
static sugu_str sugu_program_text(bool errors, int line, int col) {
    struct sugu_wrote *from = &sugu_wrote[errors];
    size_t len = sugu_utf8(NULL, from->bytes, from->len);
    sugu_str text = sugu_text(len, line, col);
    if (len) sugu_utf8((char *)text.ptr, from->bytes, from->len);
    free(from->bytes);
    *from = (struct sugu_wrote){0};
    return text;
}
