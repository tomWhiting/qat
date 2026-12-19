#pragma once
#include <stdbool.h>
#include <stdint.h>

// Logical pixels, then five fractions in [0, 1]. Invalid inputs return NULL.
// Borrowed on this thread until the next layout call or thread exit.
// 18 doubles: work and sheet (x, y, width, height), launcher, expand, mark
// and write (x, y), then bottom and can_push (0 or 1).
const double *lorien_margin(double width, double height, double tools, double note,
                            double full, double push, double tuck);

// One bookmark per thread. Keep a return sequence on the same thread.
bool lorien_tuck(uint32_t start, uint32_t end, uint32_t direction, double scroll);
bool lorien_parked(void);
bool lorien_reveal(void);
// NULL or four borrowed doubles in tuck argument order, valid on this thread
// until the next successful landing or thread exit.
const double *lorien_landing(void);
void lorien_intervene(void);
void lorien_close_margin(void);
