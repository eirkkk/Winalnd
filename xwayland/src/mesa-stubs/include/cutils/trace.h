#pragma once
/* Minimal stand-in for AOSP <cutils/trace.h> (absent from the NDK).
 * Tracing compiles to no-ops; the swrast DRI driver never needs it. */
#include <stdint.h>

#define ATRACE_TAG_NOT_READY (0ULL)
#define ATRACE_TAG_GRAPHICS  (1ULL << 1)

static inline void atrace_init(void) {}
static inline void atrace_begin_body(const char *name) { (void)name; }
static inline void atrace_end_body(void) {}
static inline uint64_t atrace_get_enabled_tags(void) { return 0; }

#define atrace_begin(tag, name) do { (void)(tag); (void)(name); } while (0)
#define atrace_end(tag)         do { (void)(tag); } while (0)
