#ifndef CC_SBM_WAKEUP_H
#define CC_SBM_WAKEUP_H
#include <stdint.h>

typedef int (*cc_sbm_add_fn)(void *, void *);
typedef uint32_t (*cc_sbm_snapshot_fn)(void);
typedef void (*cc_sbm_complete_fn)(uint32_t, int);
int cc_sbm_wakeup_bind(cc_sbm_add_fn, cc_sbm_snapshot_fn, cc_sbm_complete_fn);
uint32_t cc_sbm_wakeup_snapshot(void);
void cc_sbm_wakeup_complete(uint32_t, int);
#endif
