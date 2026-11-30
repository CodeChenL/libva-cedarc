#ifndef CEDARC_SURFACE_STORE_H
#define CEDARC_SURFACE_STORE_H

#include <va/va_drmcommon.h>

#include "cedar_stream.h"

/* Every store owns its fd (-1 until allocated/imported). The backend may borrow
 * the backing while the VA context is open; close the context before the fd. */
VAStatus cc_surface_alloc(struct cc_backing *backing, unsigned width, unsigned height);
VAStatus cc_surface_alloc_vp9_p2(struct cc_backing *backing, unsigned width,
                                 unsigned height, unsigned minimum_bytes);
VAStatus cc_surface_import(struct cc_backing *backing, unsigned width, unsigned height,
                           const VADRMPRIMESurfaceDescriptor *desc);
void cc_surface_drop(struct cc_backing *backing);
VAStatus cc_surface_prepare_write(const struct cc_backing *backing);
VAStatus cc_surface_export(const struct cc_backing *backing, unsigned flags,
                           VADRMPRIMESurfaceDescriptor *desc);

#endif
