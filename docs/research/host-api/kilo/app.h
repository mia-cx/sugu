/* PROTOTYPE: what the editor itself needs for plugins, whichever engine runs
 * them. Included by kilo.c, whose rows and status bar it uses.
 *
 * Each engine supplies: pluginsOpen, pluginsCommand, pluginsManage,
 * pluginsStatus and pluginsMissing. */
#define CTRL_P 16
#define ON_SAVE "on-save: "

/* A private copy of the file's lines. A plugin changes this, never `E.row`. */
struct draft { char **text; size_t *len; char *changed; int rows; };

struct draft draftNew(void) {
    struct draft d = {calloc(E.numrows+1,sizeof(char*)), calloc(E.numrows+1,sizeof(size_t)),
                      calloc(E.numrows+1,1), E.numrows};
    for (int j = 0; j < d.rows; j++) {
        d.len[j] = E.row[j].size;
        d.text[j] = malloc(d.len[j]+1);
        memcpy(d.text[j],E.row[j].chars,d.len[j]+1);
    }
    return d;
}

int draftSet(struct draft *d, int row, const char *text, size_t len) {
    if (row < 0 || row >= d->rows) return 0;
    free(d->text[row]);
    d->text[row] = malloc(len+1);
    memcpy(d->text[row],text,len);
    d->text[row][len] = '\0';
    d->len[row] = len;
    d->changed[row] = 1;
    return 1;
}

void draftFree(struct draft *d) {
    for (int j = 0; j < d->rows; j++) free(d->text[j]);
    free(d->text); free(d->len); free(d->changed);
}

/* Puts every change into the file at once. */
void draftPublish(struct draft *d) {
    for (int j = 0; j < d->rows; j++) {
        if (!d->changed[j]) continue;
        erow *row = &E.row[j];
        char *old = row->chars;
        row->chars = d->text[j];
        d->text[j] = old;
        row->size = d->len[j];
        editorUpdateRow(row);
        E.dirty++;
    }
    int filecol = E.coloff+E.cx, y = E.rowoff+E.cy;
    if (y < E.numrows && filecol > E.row[y].size) { E.cx = 0; E.coloff = 0; }
}

/* The command a file asks to run on every save, from a line such as
 * "# on-save: demo/tidy/trim". */
const char *onSave(void) {
    static char id[128];
    for (int j = 0; j < E.numrows; j++) {
        char *at = strstr(E.row[j].chars,ON_SAVE);
        if (at && sscanf(at+strlen(ON_SAVE),"%127s",id) == 1) return id;
    }
    return NULL;
}

/* Our choice when a plugin is missing: open the file, say so, save without. */
void pluginsFileOpened(void) {
    const char *id = onSave(), *why = id ? pluginsMissing(id) : NULL;
    if (why) editorSetStatusMessage("This file runs %s on save, but it %s",id,why);
}

int pluginsBeforeSave(void) {
    const char *id = onSave();
    return !id || pluginsMissing(id) || pluginsCommand(id);
}

/* Ctrl-P: "plugins ..." manages plugins, anything else runs a command. */
void pluginsPrompt(int fd) {
    char line[128] = {0};
    size_t len = 0;
    for (;;) {
        editorSetStatusMessage("Command (or: plugins): %s",line);
        editorRefreshScreen();
        int c = editorReadKey(fd);
        if (c == ESC) { editorSetStatusMessage(""); return; }
        if (c == ENTER) break;
        if ((c == BACKSPACE || c == CTRL_H) && len) line[--len] = '\0';
        else if (c < 128 && isprint(c) && len+1 < sizeof(line)) { line[len++] = c; line[len] = '\0'; }
    }
    editorSetStatusMessage("");
    if (strncmp(line,"plugins",7)) { pluginsCommand(line); return; }
    write(STDOUT_FILENO,"\x1b[2J\x1b[H",7);
    for (const char *at = pluginsManage(line+7); *at; at++)
        write(STDOUT_FILENO,*at == '\n' ? "\r\n" : at,*at == '\n' ? 2 : 1);
    write(STDOUT_FILENO,"\r\nPress a key",13);
    editorReadKey(fd);
}
