#include "rgba_copy.h"

int uu_copy_rgba(uint8_t *dst, size_t dst_len, size_t dst_stride,
                 const uint8_t *src, size_t src_len, size_t src_stride,
                 uint32_t width, uint32_t height, int source_bgra) {
    if (!dst || !src || !width || !height || width > 16384 || height > 16384)
        return -1;
    const size_t row = (size_t)width * 4;
    if (src_stride < row || dst_stride < row) return -2;
    if ((height - 1) > (SIZE_MAX - row) / src_stride ||
        (height - 1) > (SIZE_MAX - row) / dst_stride) return -3;
    if (src_len < src_stride * (height - 1) + row ||
        dst_len < dst_stride * (height - 1) + row) return -4;
    // No ownership transfer. Caller must keep both buffers valid and disjoint.
    for (uint32_t y = 0; y < height; ++y)
        for (size_t x = 0; x < row; x += 4) {
            const uint8_t *s = src + y * src_stride + x;
            uint8_t *d = dst + y * dst_stride + x;
            d[0] = s[source_bgra ? 2 : 0];
            d[1] = s[1];
            d[2] = s[source_bgra ? 0 : 2];
            d[3] = s[3];
        }
    return 0;
}
