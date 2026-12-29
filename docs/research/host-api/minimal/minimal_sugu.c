#include <stdio.h>
#include <string.h>
#include "sugu.h"

int main(int argc, char **argv) {
    sugu_helper();
    sugu_plugins *plugins = sugu_open(
        "interface shout@1\npoint filter: fn(line: String) -> String", "plugins", NULL);
    if (!plugins) return fprintf(stderr, "%s\n", sugu_error()), 1;
    if (argc > 1 && !strncmp(argv[1], "plugins", 7)) {
        fputs(sugu_manage(plugins, argv[1] + 7), stdout);
    } else if (argc > 1) {
        char line[1024];
        snprintf(line, sizeof(line), "%s", argv[1]);
        for (const char *id = NULL; (id = sugu_next(plugins, "filter", id));) {
            sugu_value in = {line, strlen(line), 0}, out;
            if (sugu_run(plugins, "filter", id, NULL, &in, &out)) snprintf(line, sizeof(line), "%s", out.text);
            else fprintf(stderr, "%s\n", sugu_error());
        }
        puts(line);
    }
    sugu_close(plugins);
}
