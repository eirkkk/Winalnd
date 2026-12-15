#pragma once
/* Minimal stand-in for AOSP <log/log.h>: logging compiles to no-ops. */
typedef enum android_LogPriority {
   ANDROID_LOG_UNKNOWN = 0,
   ANDROID_LOG_DEFAULT,
   ANDROID_LOG_VERBOSE,
   ANDROID_LOG_DEBUG,
   ANDROID_LOG_INFO,
   ANDROID_LOG_WARN,
   ANDROID_LOG_ERROR,
   ANDROID_LOG_FATAL,
   ANDROID_LOG_SILENT,
} android_LogPriority;

#define LOG_PRI(priority, tag, ...) \
   do { (void)(priority); (void)(tag); } while (0)
