#pragma once
#include <stddef.h>
#include <stdint.h>
int uu_copy_rgba(uint8_t *dst, size_t dst_len, size_t dst_stride,
                 const uint8_t *src, size_t src_len, size_t src_stride,
                 uint32_t width, uint32_t height, int source_bgra);
