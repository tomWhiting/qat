// Research only, one immutable page per plan. No concurrent publication,
// writable aliases, RWX mapping or permission fallback on refusal.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#ifdef __APPLE__
#include <libkern/OSCacheControl.h>
#endif

typedef uint32_t (*comparison)(uint64_t);
extern const unsigned char compare_template[48];

void release_code(comparison code) {
    if (munmap((void *)code, sizeof compare_template)) abort();
}

comparison patch(uint64_t first, uint64_t second) {
    unsigned char *page = mmap(NULL, sizeof compare_template, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (page == MAP_FAILED) return NULL;
    memcpy(page, compare_template, sizeof compare_template);
    memcpy(page + 32, &first, 8);
    memcpy(page + 40, &second, 8);
    if (mprotect(page, sizeof compare_template, PROT_READ | PROT_EXEC)) {
        if (munmap(page, sizeof compare_template)) abort();
        return NULL;
    }
#ifdef __APPLE__
    sys_icache_invalidate(page, sizeof compare_template);
#else
    __builtin___clear_cache((char *)page, (char *)page + sizeof compare_template);
#endif
    return (comparison)page;
}
