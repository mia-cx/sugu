/* The least Lua that works: every file in plugins-lua/ is a filter. No limits,
 * no permissions, no list and no off switch. A plugin can do what the app can. */
#include <glob.h>
#include <stdio.h>
#include <lauxlib.h>
#include <lualib.h>

int main(int argc, char **argv) {
    glob_t files;
    lua_State *L = luaL_newstate();
    luaL_openlibs(L);
    lua_pushstring(L, argc > 1 ? argv[1] : "");
    glob("plugins-lua/*.lua", 0, NULL, &files);
    for (size_t j = 0; j < files.gl_pathc; j++) {
        int failed = luaL_dofile(L, files.gl_pathv[j]);
        if (!failed) {
            lua_pushvalue(L, 1);
            failed = lua_pcall(L, 1, 1, 0);
        }
        if (failed) fprintf(stderr, "%s\n", lua_tostring(L, -1));
        else if (lua_isstring(L, -1)) lua_replace(L, 1);
        lua_settop(L, 1);
    }
    puts(lua_tostring(L, 1));
    globfree(&files);
    lua_close(L);
}
