/* Can a Sugu panic run cleanups through C frames and be caught by a host?
   cc -fexceptions unwind.c && ./a.out */
#include <stdio.h>
#include <stdlib.h>
#include <unwind.h>
#include <setjmp.h>

static jmp_buf host;
static struct _Unwind_Exception panic;

static void release(int *handle) { printf("released %d\n", *handle); }

/* Runs each frame's cleanups, then returns to the host at the end of the stack. */
static _Unwind_Reason_Code stop(int version, _Unwind_Action actions, _Unwind_Exception_Class class,
                                struct _Unwind_Exception *exception, struct _Unwind_Context *context, void *limit) {
    (void)version, (void)class, (void)exception;
    if ((actions & _UA_END_OF_STACK) || (char *)_Unwind_GetCFA(context) > (char *)limit) longjmp(host, 1);
    return _URC_NO_REASON;
}

__attribute__((noinline)) static void inner(void *limit) {
    __attribute__((cleanup(release))) int handle = 2;
    _Unwind_ForcedUnwind(&panic, stop, limit);
}

__attribute__((noinline)) static void outer(void *limit) {
    __attribute__((cleanup(release))) int handle = 1;
    inner(limit);
    puts("not reached");
}

int main(void) {
    if (setjmp(host)) return puts("host recovered"), 0;
    outer(__builtin_frame_address(0));
    return 1;
}
