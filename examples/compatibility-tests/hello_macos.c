#include <stdio.h>

/*
 * Phase 2 target compatibility test binary.
 * Compiled for macOS x86_64 in Phase 2 to validate minimal Mach-O loading,
 * dynamic linking against libSystem.B.dylib compatibility thunks, and stdout.
 */
int main(void) {
    printf("Hello from Unloved!\n");
    return 0;
}
