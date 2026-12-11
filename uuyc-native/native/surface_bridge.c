#include "rgba_copy.h"
#include <jni.h>
#include <android/native_window_jni.h>
#include <pthread.h>
#include <stdlib.h>
#include <limits.h>

typedef struct Entry {
    int64_t id;
    ANativeWindow *window;
    int width, height;
    struct Entry *next;
} Entry;
static pthread_mutex_t guard = PTHREAD_MUTEX_INITIALIZER;
static Entry *entries;
static int64_t next_id = 1;
static Entry *find(int64_t id) {
    for (Entry *e = entries; e; e = e->next) if (e->id == id) return e;
    return NULL;
}

JNIEXPORT jlong JNICALL Java_local_uuycrd_UuSurfaceBinding_create(JNIEnv *env, jclass cls) {
    (void)env; (void)cls;
    Entry *e = calloc(1, sizeof(*e));
    if (!e) return 0;
    pthread_mutex_lock(&guard);
    if (next_id == INT64_MAX) {
        pthread_mutex_unlock(&guard); free(e); return 0;
    }
    e->id = next_id++;
    e->next = entries; entries = e;
    int64_t id = e->id;
    pthread_mutex_unlock(&guard);
    return id;
}

JNIEXPORT jint JNICALL Java_local_uuycrd_UuSurfaceBinding_attach(
        JNIEnv *env, jclass cls, jlong id, jobject surface) {
    (void)cls;
    ANativeWindow *w = surface ? ANativeWindow_fromSurface(env, surface) : NULL;
    if (surface && !w) return -11;
    pthread_mutex_lock(&guard);
    Entry *e = find(id);
    if (!e) { pthread_mutex_unlock(&guard); if(w) ANativeWindow_release(w); return -10; }
    if (e->window) ANativeWindow_release(e->window);
    e->window = w; e->width = e->height = 0;
    pthread_mutex_unlock(&guard);
    return 0;
}

// Synchronous: the RustDesk frame can be acknowledged only after this returns.
__attribute__((visibility("default")))
int uu_surface_present(int64_t id, const uint8_t *rgba, size_t bytes,
                       int width, int height, size_t stride) {
    if (!rgba || width <= 0 || height <= 0 || width > 16384 || height > 16384 ||
        stride < (size_t)width * 4 ||
        (size_t)(height-1) > (SIZE_MAX - (size_t)width*4) / stride ||
        bytes < stride*(height-1)+(size_t)width*4) return -1;
    pthread_mutex_lock(&guard);
    Entry *e = find(id);
    if (!e || !e->window) { pthread_mutex_unlock(&guard); return -10; }
    if (e->width != width || e->height != height) {
        int r = ANativeWindow_setBuffersGeometry(e->window, width, height, WINDOW_FORMAT_RGBA_8888);
        if (r) { pthread_mutex_unlock(&guard); return -12; }
        e->width = width; e->height = height;
    }
    ANativeWindow_Buffer b;
    if (ANativeWindow_lock(e->window, &b, NULL)) { pthread_mutex_unlock(&guard); return -13; }
    int r = -14;
    if (b.bits && b.width >= width && b.height >= height && b.stride >= width &&
        b.format == WINDOW_FORMAT_RGBA_8888 &&
        (size_t)b.stride <= SIZE_MAX/4/(size_t)b.height) {
        r = uu_copy_rgba(b.bits, (size_t)b.stride*4*b.height, (size_t)b.stride*4,
                         rgba, bytes, stride, (uint32_t)width, (uint32_t)height, 1);
    }
    int post = ANativeWindow_unlockAndPost(e->window);
    pthread_mutex_unlock(&guard);
    return r ? r : (post ? -15 : 0);
}

JNIEXPORT void JNICALL Java_local_uuycrd_UuSurfaceBinding_destroy(JNIEnv *env, jclass cls, jlong id) {
    (void)env; (void)cls;
    pthread_mutex_lock(&guard);
    Entry **p = &entries;
    while (*p && (*p)->id != id) p = &(*p)->next;
    if (*p) {
        Entry *e = *p; *p = e->next;
        if(e->window) ANativeWindow_release(e->window);
        free(e);
    }
    pthread_mutex_unlock(&guard);
}

JNIEXPORT jint JNICALL Java_local_uuycrd_UuSurfaceBinding_presentDirect(
        JNIEnv *env, jclass cls, jlong id, jobject buffer, jint width, jint height, jint stride) {
    (void)cls;
    if (!buffer || stride < 0) return -1;
    void *bytes = (*env)->GetDirectBufferAddress(env, buffer);
    jlong length = (*env)->GetDirectBufferCapacity(env, buffer);
    if (!bytes || length < 0 || (uint64_t)length > SIZE_MAX) return -1;
    return uu_surface_present(id, bytes, (size_t)length, width, height, (size_t)stride);
}
