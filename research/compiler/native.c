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
typedef uint64_t (*probe)(const unsigned char *, size_t);
extern const unsigned char compare_template[48];
extern const unsigned char element_template[544];

static void *install(const unsigned char *body, size_t size,
                     const uint64_t *words, size_t bytes) {
    unsigned char *page = mmap(NULL, size, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (page == MAP_FAILED) return NULL;
    memcpy(page, body, size);
    memcpy(page + (size - bytes), words, bytes);
    if (mprotect(page, size, PROT_READ | PROT_EXEC)) {
        if (munmap(page, size)) abort();
        return NULL;
    }
#ifdef __APPLE__
    sys_icache_invalidate(page, size);
#else
    __builtin___clear_cache((char *)page, (char *)page + size);
#endif
    return page;
}

comparison patch(uint64_t first, uint64_t second) {
    const uint64_t words[] = {first, second};
    return (comparison)install(compare_template, sizeof compare_template, words, sizeof words);
}

void release_code(comparison code) {
    if (munmap((void *)code, sizeof compare_template)) abort();
}

probe patch_element(uint64_t test, uint64_t project, uint64_t low, uint64_t high) {
    const uint64_t words[] = {test, project, low, high};
    return (probe)install(element_template, sizeof element_template, words, sizeof words);
}

void release_element(probe code) {
    if (munmap((void *)code, sizeof element_template)) abort();
}
