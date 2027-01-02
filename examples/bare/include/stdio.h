/* What a Sugu program that prints needs from a C library, and nothing else. */
#pragma once
#include <stddef.h>
#define EOF (-1)
typedef const struct machine_stream FILE;
extern FILE *const stdout, *const stderr;
int fputc(int byte, FILE *to);
int fputs(const char *text, FILE *to);
size_t fwrite(const void *from, size_t size, size_t count, FILE *to);
int fprintf(FILE *to, const char *format, ...);
int fflush(FILE *to);
int ferror(FILE *to);
