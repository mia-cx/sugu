/* One protected Lua call that returns a short string, for the call cost. */
#include <stdio.h>
#include <time.h>
#include <lauxlib.h>
#include <lualib.h>

int main(void) {
    struct timespec a, b;
    lua_State *L = luaL_newstate();
    luaL_openlibs(L);
    if (luaL_dofile(L, "plugins-lua/upper.lua")) return 1;
    for (int round = 0; round < 5; round++) {
        clock_gettime(CLOCK_MONOTONIC, &a);
        for (int j = 0; j < 1000000; j++) {
            lua_pushvalue(L, 1);
            lua_pushliteral(L, "a");
            if (lua_pcall(L, 1, 1, 0)) return 1;
            lua_pop(L, 1);
        }
        clock_gettime(CLOCK_MONOTONIC, &b);
        printf("lua call %.3f us\n", ((b.tv_sec-a.tv_sec)*1e9+(b.tv_nsec-a.tv_nsec))/1e9);
    }
}
