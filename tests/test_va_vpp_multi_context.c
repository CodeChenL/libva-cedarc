#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#include <va/va.h>
#include <va/va_drm.h>
#include <va/va_vpp.h>

#define CHECK_VA(call, what)                                                   \
    do {                                                                       \
        VAStatus status_ = (call);                                             \
        if (status_ != VA_STATUS_SUCCESS) {                                    \
            fprintf(stderr, "%s failed: %d (%s)\n", (what), status_,           \
                    vaErrorStr(status_));                                      \
            rc = 1;                                                            \
            goto cleanup;                                                      \
        }                                                                      \
    } while (0)

static VAStatus create_vpp(
    VADisplay display,
    VAConfigID config,
    VAContextID *context
) {
    return vaCreateContext(display, config, 0, 0, 0, NULL, 0, context);
}

int main(void)
{
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    VAConfigID config = VA_INVALID_ID;
    VAContextID contexts[6] = {
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
    };
    VABufferID buffers[4] = {
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
        VA_INVALID_ID,
    };
    void *mapped[4] = {NULL, NULL, NULL, NULL};

    drm_fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (drm_fd < 0) {
        fprintf(stderr, "open renderD128 failed: %s\n", strerror(errno));
        goto cleanup;
    }
    display = vaGetDisplayDRM(drm_fd);
    if (display == NULL) {
        fprintf(stderr, "vaGetDisplayDRM failed\n");
        goto cleanup;
    }
    int major = 0;
    int minor = 0;
    CHECK_VA(vaInitialize(display, &major, &minor), "vaInitialize");
    initialized = 1;
    VAConfigAttrib rt = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone, VAEntrypointVideoProc,
                            &rt, 1, &config),
             "vaCreateConfig");
    CHECK_VA(create_vpp(display, config, &contexts[0]),
             "vaCreateContext first");
    for (unsigned i = 1; i < 4; ++i) {
        CHECK_VA(create_vpp(display, config, &contexts[i]),
                 "vaCreateContext additional");
        for (unsigned previous = 0; previous < i; ++previous) {
            if (contexts[i] == contexts[previous]) {
                fprintf(stderr, "VPP context IDs are equal\n");
                goto cleanup;
            }
        }
    }

    VAProcPipelineCaps caps;
    memset(&caps, 0, sizeof(caps));
    CHECK_VA(
        vaQueryVideoProcPipelineCaps(display, contexts[0], NULL, 0, &caps),
        "query first context"
    );
    for (unsigned i = 1; i < 4; ++i) {
        CHECK_VA(
            vaQueryVideoProcPipelineCaps(display, contexts[i], NULL, 0, &caps),
            "query additional context"
        );
    }

    VAProcPipelineParameterBuffer param;
    memset(&param, 0, sizeof(param));
    for (unsigned i = 0; i < 4; ++i) {
        CHECK_VA(
            vaCreateBuffer(
                display,
                contexts[i],
                VAProcPipelineParameterBufferType,
                sizeof(param),
                1,
                &param,
                &buffers[i]
            ),
            "vaCreateBuffer"
        );
        CHECK_VA(
            vaMapBuffer(display, buffers[i], &mapped[i]),
            "vaMapBuffer"
        );
        if (mapped[i] == NULL) {
            fprintf(stderr, "mapped buffer %u is NULL\n", i);
            goto cleanup;
        }
    }
    if (vaDestroyContext(display, contexts[0]) !=
        VA_STATUS_ERROR_SURFACE_BUSY) {
        fprintf(stderr, "mapped first context was not BUSY\n");
        goto cleanup;
    }
    for (unsigned i = 0; i < 4; ++i) {
        CHECK_VA(vaUnmapBuffer(display, buffers[i]), "vaUnmapBuffer");
        mapped[i] = NULL;
    }
    CHECK_VA(vaDestroyContext(display, contexts[0]), "destroy first context");
    contexts[0] = VA_INVALID_ID;

    CHECK_VA(create_vpp(display, config, &contexts[4]),
             "replace destroyed context");
    VAStatus limit = create_vpp(display, config, &contexts[5]);
    if (limit != VA_STATUS_ERROR_MAX_NUM_EXCEEDED) {
        fprintf(stderr, "fifth live VPP context returned %d (%s)\n",
                limit, vaErrorStr(limit));
        goto cleanup;
    }

    printf("VA four VideoProc contexts: PASS\n");
    printf("VA fifth VPP context MAX_NUM_EXCEEDED: PASS\n");
    rc = 0;

cleanup:
    for (unsigned i = 0; i < 4; ++i) {
        if (mapped[i] != NULL && buffers[i] != VA_INVALID_ID)
            (void)vaUnmapBuffer(display, buffers[i]);
        if (buffers[i] != VA_INVALID_ID)
            (void)vaDestroyBuffer(display, buffers[i]);
    }
    for (unsigned i = 0; i < 6; ++i) {
        if (contexts[i] != VA_INVALID_ID)
            (void)vaDestroyContext(display, contexts[i]);
    }
    if (config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, config);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        close(drm_fd);
    return rc;
}
