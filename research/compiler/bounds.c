// Test binary only. Put each input prefix immediately before a page with
// no permissions. Any scalar or vector over-read faults the test process.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

typedef uint64_t (*probe)(const unsigned char *, size_t);
extern uint64_t direct_element(const unsigned char *, size_t, const uint64_t *);

void check_window(probe code, const uint64_t *words, const unsigned char *input, size_t len) {
    long page = sysconf(_SC_PAGESIZE);
    if (page <= 0 || len > (size_t)page) abort();
    size_t size = (size_t)page;
    unsigned char *base = mmap(NULL, 2 * size, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (base == MAP_FAILED || mprotect(base + size, size, PROT_NONE)) abort();
    for (size_t n = 0; n <= len; ++n) {
        unsigned char *start = base + size - n;
        if (n) memcpy(start, input, n);
        uint64_t expected = code(input, n);
        if ((expected != 0) != (n == len)) abort();
        if (code(start, n) != expected || direct_element(start, n, words) != expected) abort();
    }
    if (munmap(base, 2 * size)) abort();
}
