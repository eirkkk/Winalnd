#pragma once
/* Minimal stand-in for AOSP <cutils/properties.h>: always report
 * "property not set" so callers fall back to environment variables. */
#define PROPERTY_KEY_MAX   32
#define PROPERTY_VALUE_MAX 92

static inline int property_get(const char *key, char *value,
                               const char *default_value) {
   (void)key;
   (void)default_value;
   if (value)
      value[0] = '\0';
   return 0;
}
