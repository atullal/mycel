#ifndef MYCEL_BRIDGE_H
#define MYCEL_BRIDGE_H
#include <stdint.h>
#include <stddef.h>
#include <TargetConditionals.h>
#if TARGET_OS_IOS
void mycel_apple_system_audio(uint8_t state);
#endif
#if TARGET_OS_OSX
void mycel_native_enable_mac_keychain(void);
#endif
typedef struct NativeNode NativeNode;
char *mycel_native_open(const char *path, NativeNode **out);
char *mycel_native_open_with_mode(const char *path, const char *mode, NativeNode **out);
char *mycel_native_erase_device(const char *path);
char *mycel_native_call(const NativeNode *, const char *command, const char *args);
uint64_t mycel_native_revision(const NativeNode *);
uint8_t *mycel_native_video_next(const NativeNode *, const char *call, size_t *len);
void mycel_native_video_free(uint8_t *, size_t len);
void mycel_native_free(char *);
void mycel_native_close(NativeNode *);
#endif
