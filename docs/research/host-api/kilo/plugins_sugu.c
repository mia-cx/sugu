/* PROTOTYPE: Sugu plugins for kilo. */
#include "sugu.h"
#define PLUGINS_MAIN sugu_helper()

static sugu_plugins *plugins;

static const char *lineCount(void *draft, const sugu_value *args, sugu_value *result) {
    (void)args;
    result->num = ((struct draft *)draft)->rows;
    return NULL;
}

static const char *lineAt(void *draft, const sugu_value *args, sugu_value *result) {
    struct draft *d = draft;
    int row = args[0].num;
    if (row < 0 || row >= d->rows) return "there is no such line";
    result->text = d->text[row];
    result->len = d->len[row];
    return NULL;
}

static const char *setLine(void *draft, const sugu_value *args, sugu_value *result) {
    (void)result;
    return draftSet(draft,args[0].num,args[1].text,args[1].len) ? NULL : "there is no such line";
}

void pluginsClose(void) { sugu_close(plugins); }

void pluginsOpen(void) {
    static const char interface[] =
#include "editor.sg.h"
        ;
    static const sugu_service services[] = {
        {"lineCount",lineCount}, {"lineAt",lineAt}, {"setLine",setLine}, {NULL,NULL}};
    plugins = sugu_open(interface,PLUGIN_FOLDER,services);
    if (!plugins) { fprintf(stderr,"%s\n",sugu_error()); exit(1); }
    atexit(pluginsClose);
}

const char *pluginsMissing(const char *id) { return sugu_missing(plugins,id); }
const char *pluginsManage(const char *line) { return sugu_manage(plugins,line); }

int pluginsCommand(const char *id) {
    int y = E.rowoff+E.cy, ok;
    if (y >= E.numrows) return 1;
    struct draft d = draftNew();
    sugu_value line = {E.row[y].chars,E.row[y].size,0}, out;
    if ((ok = sugu_run(plugins,"command",id,&d,&line,&out))) {
        draftSet(&d,y,out.text,out.len);
        draftPublish(&d);
    } else {
        editorSetStatusMessage("%s",sugu_error());
    }
    draftFree(&d);
    return ok;
}

void pluginsStatus(char *buf, size_t size) {
    int y = E.rowoff+E.cy;
    size_t used = 0;
    if (y >= E.numrows) return;
    sugu_value line = {E.row[y].chars,E.row[y].size,0}, out;
    for (const char *id = NULL; (id = sugu_next(plugins,"status",id)) && used < size;)
        if (sugu_run(plugins,"status",id,NULL,&line,&out))
            used += snprintf(buf+used,size-used," %s: %s",strrchr(id,'/')+1,out.text);
        else
            editorSetStatusMessage("%s",sugu_error());
}
