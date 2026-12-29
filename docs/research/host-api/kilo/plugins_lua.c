/* PROTOTYPE: Lua plugins for kilo, with the same features as plugins_sugu.c.
 * One Lua state per plugin, so each has its own memory limit and can be freed
 * alone. A plugin is one `.lua` file that returns a table; see lua-plugins/. */
#include <dirent.h>
#include <lauxlib.h>
#include <lua.h>
#include <lualib.h>

#define MAX_PLUGINS 32
#define MEMORY_LIMIT (64u<<20)
#define STEP_LIMIT 10000000
#define HOOK_EVERY 10000
#define TIME_LIMIT 1.0
#define STRIKES 3
#define STRIKE_WINDOW (5*60)

struct plugin {
    char id[64], version[16], author[32], why[160];
    lua_State *L;           /* NULL while off. */
    size_t memory;
    int needsEdit, allowed, mayEdit;
    char adds[256];         /* "command trim, status words" */
    long steps;
    double deadline;
    time_t strikes[STRIKES];
    struct draft *draft;    /* Set only during a command. */
};

static struct plugin plugins[MAX_PLUGINS];
static int pluginCount;
static char output[8192];

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC,&t);
    return t.tv_sec + t.tv_nsec/1e9;
}

static struct plugin *self(lua_State *L) { return *(struct plugin **)lua_getextraspace(L); }

static void *limitedAlloc(void *ud, void *old, size_t oldSize, size_t size) {
    struct plugin *p = ud;
    if (!old) oldSize = 0;
    if (size > oldSize && p->memory+size-oldSize > MEMORY_LIMIT) return NULL;
    void *new = size ? realloc(old,size) : (free(old), NULL);
    if (new || !size) p->memory += size-oldSize;
    return new;
}

static void limitHook(lua_State *L, lua_Debug *ar) {
    (void)ar;
    struct plugin *p = self(L);
    p->steps += HOOK_EVERY;
    if (p->steps > STEP_LIMIT || now() > p->deadline) {
        /* Fire on every instruction from here on, so pcall cannot hide it. */
        lua_sethook(L,limitHook,LUA_MASKCOUNT,1);
        luaL_error(L,"it ran for too long");
    }
}

static struct draft *draftOf(lua_State *L) {
    struct plugin *p = self(L);
    if (!p->draft || !p->mayEdit) luaL_error(L,"FileEdit was not granted here");
    return p->draft;
}

static int luaLineCount(lua_State *L) {
    lua_pushinteger(L,draftOf(L)->rows);
    return 1;
}

static int luaLineAt(lua_State *L) {
    struct draft *d = draftOf(L);
    lua_Integer row = luaL_checkinteger(L,1);
    luaL_argcheck(L,row >= 0 && row < d->rows,1,"there is no such line");
    lua_pushlstring(L,d->text[row],d->len[row]);
    return 1;
}

static int luaSetLine(lua_State *L) {
    size_t len;
    struct draft *d = draftOf(L);
    lua_Integer row = luaL_checkinteger(L,1);
    const char *text = luaL_checklstring(L,2,&len);
    luaL_argcheck(L,row >= 0 && row < d->rows,1,"there is no such line");
    draftSet(d,row,text,len);
    return 0;
}

static int limitedCall(struct plugin *p, int args, int results) {
    p->steps = 0;
    p->deadline = now()+TIME_LIMIT;
    lua_sethook(p->L,limitHook,LUA_MASKCOUNT,HOOK_EVERY);
    int status = lua_pcall(p->L,args,results,0);
    lua_sethook(p->L,NULL,0,0);
    return status;
}

static void stop(struct plugin *p) {
    if (p->L) lua_close(p->L);
    p->L = NULL;
    p->memory = 0;
}

static void keepError(struct plugin *p) {
    const char *why = lua_tostring(p->L,-1);
    snprintf(p->why,sizeof(p->why),"%s",why ? why : "it failed without a message");
}

/* Copies a string field of the table at the top of the stack. */
static void field(lua_State *L, const char *name, char *out, size_t size) {
    lua_getfield(L,-1,name);
    snprintf(out,size,"%s",lua_type(L,-1) == LUA_TSTRING ? lua_tostring(L,-1) : "?");
    lua_pop(L,1);
}

static void addNames(struct plugin *p, const char *point) {
    lua_getfield(p->L,-1,point);
    if (lua_istable(p->L,-1))
        for (lua_pushnil(p->L); lua_next(p->L,-2); lua_pop(p->L,1)) {
            size_t used = strlen(p->adds);
            if (lua_type(p->L,-2) == LUA_TSTRING)
                snprintf(p->adds+used,sizeof(p->adds)-used,"%s%s %s",used ? ", " : "",point,lua_tostring(p->L,-2));
        }
    lua_pop(p->L,1);
}

/* Runs the file, because its table says what it adds and needs. */
static int start(struct plugin *p) {
    static const luaL_Reg safe[] = {
        {LUA_GNAME,luaopen_base}, {LUA_STRLIBNAME,luaopen_string}, {LUA_TABLIBNAME,luaopen_table},
        {LUA_MATHLIBNAME,luaopen_math}, {LUA_UTF8LIBNAME,luaopen_utf8}, {NULL,NULL}};
    static const char *const unsafe[] = {"dofile","loadfile","load","print","warn","collectgarbage",NULL};
    static const luaL_Reg edit[] = {
        {"lineCount",luaLineCount}, {"lineAt",luaLineAt}, {"setLine",luaSetLine}, {NULL,NULL}};
    char path[512];
    stop(p);
    p->why[0] = p->adds[0] = '\0';
    p->L = lua_newstate(limitedAlloc,p);
    if (!p->L) { snprintf(p->why,sizeof(p->why),"out of memory"); return 0; }
    *(struct plugin **)lua_getextraspace(p->L) = p;
    for (const luaL_Reg *lib = safe; lib->func; lib++) {
        luaL_requiref(p->L,lib->name,lib->func,1);
        lua_pop(p->L,1);
    }
    for (int j = 0; unsafe[j]; j++) { lua_pushnil(p->L); lua_setglobal(p->L,unsafe[j]); }
    for (const luaL_Reg *f = edit; f->func; f++) lua_register(p->L,f->name,f->func);
    snprintf(path,sizeof(path),"%s/%s.lua",PLUGIN_FOLDER,p->id);
    /* "t" refuses bytecode, which can crash the interpreter. */
    if (luaL_loadfilex(p->L,path,"t") || limitedCall(p,0,1)) { keepError(p); stop(p); return 0; }
    if (!lua_istable(p->L,-1)) { snprintf(p->why,sizeof(p->why),"it did not return a table"); stop(p); return 0; }
    field(p->L,"version",p->version,sizeof(p->version));
    field(p->L,"author",p->author,sizeof(p->author));
    lua_getfield(p->L,-1,"needs");
    p->needsEdit = 0;
    if (lua_istable(p->L,-1))
        for (lua_Integer j = 1; lua_geti(p->L,-1,j) == LUA_TSTRING || (lua_pop(p->L,1), 0); j++) {
            if (!strcmp(lua_tostring(p->L,-1),"FileEdit")) p->needsEdit = 1;
            lua_pop(p->L,1);
        }
    lua_pop(p->L,1);
    addNames(p,"command");
    addNames(p,"status");
    lua_setglobal(p->L,"plugin");
    return 1;
}

static void enabledPath(char *path, size_t size) { snprintf(path,size,"%s/enabled.txt",PLUGIN_FOLDER); }

static void saveEnabled(void) {
    char path[512];
    enabledPath(path,sizeof(path));
    FILE *f = fopen(path,"w");
    if (!f) return;
    for (int j = 0; j < pluginCount; j++)
        if (plugins[j].L) fprintf(f,"%s%s\n",plugins[j].id,plugins[j].needsEdit ? " FileEdit" : "");
    fclose(f);
}

static struct plugin *findPlugin(const char *id, size_t len) {
    for (int j = 0; j < pluginCount; j++)
        if (strlen(plugins[j].id) == len && !memcmp(plugins[j].id,id,len)) return &plugins[j];
    return NULL;
}

static int byId(const void *a, const void *b) {
    return strcmp(((const struct plugin *)a)->id,((const struct plugin *)b)->id);
}

static void pluginsClose(void) {
    for (int j = 0; j < pluginCount; j++) stop(&plugins[j]);
}

void pluginsOpen(void) {
    char path[512], line[128];
    atexit(pluginsClose);
    DIR *dir = opendir(PLUGIN_FOLDER);
    if (!dir) return;
    for (struct dirent *entry; (entry = readdir(dir)) && pluginCount < MAX_PLUGINS;) {
        size_t len = strlen(entry->d_name);
        if (len < 5 || len-4 >= sizeof(plugins[0].id) || strcmp(entry->d_name+len-4,".lua")) continue;
        memcpy(plugins[pluginCount++].id,entry->d_name,len-4);
    }
    closedir(dir);
    qsort(plugins,pluginCount,sizeof(plugins[0]),byId);
    enabledPath(path,sizeof(path));
    FILE *f = fopen(path,"r");
    while (f && fgets(line,sizeof(line),f)) {
        struct plugin *p = findPlugin(line,strcspn(line," \n"));
        if (!p || !start(p)) continue;
        p->allowed = strstr(line," FileEdit") != NULL;
        if (p->needsEdit && !p->allowed) {
            stop(p);
            snprintf(p->why,sizeof(p->why),"it now wants more access. Turn it on again to allow that");
        }
    }
    if (f) fclose(f);
}

/* Pushes the function for `id`: "tidy/trim", or "trim" if only one has it. */
static struct plugin *findFunction(const char *point, const char *id) {
    const char *slash = strrchr(id,'/'), *name = slash ? slash+1 : id;
    struct plugin *found = NULL;
    for (int j = 0; j < pluginCount; j++) {
        struct plugin *p = &plugins[j];
        if (!p->L || (slash && p != findPlugin(id,slash-id))) continue;
        lua_getglobal(p->L,"plugin");
        lua_getfield(p->L,-1,point);
        if (lua_istable(p->L,-1)) lua_getfield(p->L,-1,name); else lua_pushnil(p->L);
        if (!lua_isfunction(p->L,-1)) { lua_settop(p->L,0); continue; }
        if (found) { lua_settop(p->L,0); lua_settop(found->L,0); return NULL; }
        found = p;
    }
    return found;
}

/* Runs a function on one line. The text stays valid until lua_settop(L,0). */
static const char *runLine(struct plugin *p, struct draft *draft, erow *row, size_t *len) {
    const char *out = NULL;
    p->draft = draft;
    p->mayEdit = draft && p->needsEdit && p->allowed;
    lua_pushlstring(p->L,row->chars,row->size);
    if (limitedCall(p,1,1)) keepError(p);
    else if (lua_type(p->L,-1) != LUA_TSTRING) snprintf(p->why,sizeof(p->why),"it returned the wrong type");
    else out = lua_tolstring(p->L,-1,len);
    p->draft = NULL;
    if (out) return out;
    memmove(p->strikes+1,p->strikes,sizeof(p->strikes)-sizeof(p->strikes[0]));
    p->strikes[0] = time(NULL);
    editorSetStatusMessage("%s: %s",p->id,p->why);
    if (p->strikes[STRIKES-1] && p->strikes[0]-p->strikes[STRIKES-1] < STRIKE_WINDOW) {
        stop(p);
        saveEnabled();
        editorSetStatusMessage("%s: %.40s. Turned off after %d failures",p->id,p->why,STRIKES);
    } else {
        lua_settop(p->L,0);
    }
    return NULL;
}

int pluginsCommand(const char *id) {
    int y = E.rowoff+E.cy;
    size_t len;
    if (y >= E.numrows) return 1;
    struct plugin *p = findFunction("command",id);
    if (!p) { editorSetStatusMessage("%s: no enabled plugin has this, or several do",id); return 0; }
    struct draft d = draftNew();
    const char *out = runLine(p,&d,&E.row[y],&len);
    if (out) {
        draftSet(&d,y,out,len);
        draftPublish(&d);
        lua_settop(p->L,0);
    }
    draftFree(&d);
    return out != NULL;
}

void pluginsStatus(char *buf, size_t size) {
    int y = E.rowoff+E.cy;
    size_t used = 0, len;
    if (y >= E.numrows) return;
    for (int j = 0; j < pluginCount; j++) {
        char names[sizeof(plugins[j].adds)], *save = NULL;
        snprintf(names,sizeof(names),"%s",plugins[j].adds);
        for (char *name = strtok_r(names,",",&save); name; name = strtok_r(NULL,",",&save)) {
            char id[128];
            name += strspn(name," ");
            if (strncmp(name,"status ",7) || !plugins[j].L || used >= size) continue;
            snprintf(id,sizeof(id),"%s/%s",plugins[j].id,name+7);
            struct plugin *p = findFunction("status",id);
            const char *out = p ? runLine(p,NULL,&E.row[y],&len) : NULL;
            if (!out) continue;
            used += snprintf(buf+used,size-used," %s: %s",name+7,out);
            lua_settop(p->L,0);
        }
    }
}

const char *pluginsMissing(const char *id) {
    const char *slash = strrchr(id,'/');
    struct plugin *p = slash ? findPlugin(id,slash-id) : NULL;
    if (!p) return "is not installed";
    if (!p->L) return p->why[0] ? "was stopped" : "is turned off";
    p = findFunction("command",id);
    if (!p) return "is not installed";
    lua_settop(p->L,0);
    return NULL;
}

const char *pluginsManage(const char *line) {
    char verb[16] = "", id[64] = "", yes[8] = "";
    struct plugin *p;
    size_t used = 0;
    sscanf(line,"%15s %63s %7s",verb,id,yes);
    if (!*verb || !strcmp(verb,"list")) {
        snprintf(output,sizeof(output),"No plugins in %s\n",PLUGIN_FOLDER);
        for (int j = 0; j < pluginCount && used < sizeof(output); j++) {
            p = &plugins[j];
            /* Nothing but running the file can say what it adds. */
            int on = p->L != NULL;
            char why[sizeof(p->why)];
            memcpy(why,p->why,sizeof(why));
            if (!on) { start(p); stop(p); if (why[0]) memcpy(p->why,why,sizeof(why)); }
            used += snprintf(output+used,sizeof(output)-used,"%s %s by %s (%s%s)\n  Adds: %s\n  Touches: %s\n",
                p->id,p->version,p->author,on ? "on" : p->why[0] ? "stopped: " : "off",on ? "" : p->why,
                p->adds,p->needsEdit ? "Read and change any line in the open file" : "Only what it is given");
        }
        return output;
    }
    if (!(p = findPlugin(id,strlen(id)))) {
        snprintf(output,sizeof(output),*id ? "%s is not installed\n" : "%sTry: list, enable NAME, disable NAME\n",id);
    } else if (!strcmp(verb,"disable")) {
        stop(p);
        p->why[0] = '\0';
        saveEnabled();
        snprintf(output,sizeof(output),"%s is off\n",id);
    } else if (!strcmp(verb,"enable")) {
        memset(p->strikes,0,sizeof(p->strikes));
        if (!start(p)) {
            snprintf(output,sizeof(output),"%s stays off: %s\n",id,p->why);
        } else if (p->needsEdit && strcmp(yes,"yes")) {
            stop(p);
            snprintf(output,sizeof(output),"%s will be able to:\n  Read and change any line in the open file\n"
                "To allow this: enable %s yes\n",id,id);
        } else {
            p->allowed = p->needsEdit;
            saveEnabled();
            snprintf(output,sizeof(output),"%s is on\n",id);
        }
    } else {
        snprintf(output,sizeof(output),"Try: list, enable NAME, disable NAME\n");
    }
    return output;
}
