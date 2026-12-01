#include <stddef.h>
#include <stdint.h>
#include <stdarg.h>
#include <string.h>
#include <stdio.h>

struct _IO_FILE { int dummy; };
static struct _IO_FILE silk_wasm_stream;

FILE *stdin = &silk_wasm_stream;
FILE *stdout = &silk_wasm_stream;
FILE *stderr = &silk_wasm_stream;

extern void *silk_wasm_malloc(size_t size, size_t align);
extern void silk_wasm_free(void *ptr);

void *malloc(size_t size) {
    return silk_wasm_malloc(size, 16);
}

void free(void *ptr) {
    silk_wasm_free(ptr);
}

void *calloc(size_t count, size_t size) {
    if (count != 0 && size > SIZE_MAX / count) {
        return NULL;
    }
    size_t total = count * size;
    unsigned char *p = (unsigned char *)malloc(total);
    if (p != NULL) {
        memset(p, 0, total);
    }
    return p;
}

void qsort(void *base, size_t count, size_t size,
           int (*compare)(const void *, const void *)) {
    if (base == NULL || count < 2 || size == 0 || compare == NULL) {
        return;
    }

    unsigned char *bytes = (unsigned char *)base;
    void **items = (void **)malloc(count * sizeof(void *));
    unsigned char *tmp = (unsigned char *)malloc(count * size);
    if (items == NULL || tmp == NULL) {
        free(items);
        free(tmp);
        return;
    }

    for (size_t i = 0; i < count; ++i) {
        items[i] = bytes + i * size;
    }

    for (size_t i = 1; i < count; ++i) {
        void *key = items[i];
        size_t j = i;
        while (j > 0 && compare(items[j - 1], key) > 0) {
            items[j] = items[j - 1];
            --j;
        }
        items[j] = key;
    }

    for (size_t i = 0; i < count; ++i) {
        memcpy(tmp + i * size, items[i], size);
    }
    memcpy(bytes, tmp, count * size);

    free(items);
    free(tmp);
}

void abort(void) {
    __builtin_trap();
}

void exit(int status) {
    (void)status;
    __builtin_trap();
}

int abs(int x) {
    return x < 0 ? (int)(0U - (unsigned int)x) : x;
}

long labs(long x) {
    return x < 0 ? (long)(0UL - (unsigned long)x) : x;
}

int fflush(FILE *stream) {
    (void)stream;
    return 0;
}

int vfprintf(FILE *stream, const char *format, va_list args) {
    (void)stream;
    (void)format;
    (void)args;
    return 0;
}

int fprintf(FILE *stream, const char *format, ...) {
    (void)stream;
    (void)format;
    return 0;
}

int printf(const char *format, ...) {
    (void)format;
    return 0;
}

static int write_ulong(char *dst, unsigned long value) {
    char buf[24];
    int n = 0;
    if (value == 0) {
        dst[0] = '0';
        return 1;
    }
    while (value > 0) {
        buf[n++] = (char)('0' + (value % 10));
        value /= 10;
    }
    for (int i = 0; i < n; ++i) {
        dst[i] = buf[n - 1 - i];
    }
    return n;
}

static int write_long(char *dst, long value) {
    if (value < 0) {
        dst[0] = '-';
        return 1 + write_ulong(dst + 1, 0UL - (unsigned long)value);
    }
    return write_ulong(dst, (unsigned long)value);
}

int sprintf(char *dst, const char *format, ...) {
    va_list args;
    va_start(args, format);

    int n = 0;
    for (const char *p = format; *p != '\0'; ++p) {
        if (*p != '%') {
            dst[n++] = *p;
            continue;
        }

        ++p;
        if (*p == '\0') {
            break;
        }

        if (*p == 's') {
            const char *s = va_arg(args, const char *);
            while (s != NULL && *s != '\0') {
                dst[n++] = *s++;
            }
        } else if (*p == 'l' && p[1] == 'u') {
            unsigned long v = va_arg(args, unsigned long);
            n += write_ulong(dst + n, v);
            ++p;
        } else if (*p == 'l' && p[1] == 'd') {
            long v = va_arg(args, long);
            n += write_long(dst + n, v);
            ++p;
        } else if (*p == 'd' || *p == 'i') {
            int v = va_arg(args, int);
            n += write_long(dst + n, (long)v);
        } else if (*p == 'u') {
            unsigned int v = va_arg(args, unsigned int);
            n += write_ulong(dst + n, (unsigned long)v);
        } else {
            dst[n++] = *p;
        }
    }

    dst[n] = '\0';
    va_end(args);
    return n;
}
