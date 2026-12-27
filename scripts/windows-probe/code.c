// Stands in for the code `hex build --release` makes: functions whose
// landing pads release what the frame holds and go on unwinding. Clang's
// `cleanup` makes the same pads as the LLVM backend, with the same
// personality (`__gcc_personality_*`), under `-fexceptions`.

#include <stdint.h>

void probe_released(void);
void probe_raise(void);
void probe_yield(void);
int probe_main(void);

static void release(int *held) {
    (void)held;
    probe_released();
}

// Holds something in each of `depth` frames, then panics in the last one,
// or returns when `panics` is 0.
__attribute__((noinline)) uint64_t code_deep(uint64_t depth, uint64_t panics) {
    __attribute__((cleanup(release))) int held = (int)depth;
    if (depth == 1) {
        probe_yield();
        if (panics) probe_raise();
        return (uint64_t)held;
    }
    return code_deep(depth - 1, panics) + (uint64_t)held;
}

int main(void) { return probe_main(); }
