# Mach-O & Dyld Research Notes

## Key Mach-O Structures for Phase 1–4

1. **Headers (`mach_header_64`)**:
   - Magic: `0xfeedfacf` (`MH_MAGIC_64`, little-endian on `x86_64` and `arm64`).
   - Universal/Fat container: `0xcafebabe` (`FAT_MAGIC`, big-endian header + `fat_arch` array).
     Note: Java `.class` files also begin with `0xcafebabe`, so parsers must validate `nfat_arch`
     and slice offsets against buffer bounds before allocating or indexing.
2. **Segments & Sections (`LC_SEGMENT_64`)**:
   - `__PAGEZERO`: `vmaddr=0`, `vmsize=0x1_0000_0000`, `filesize=0` (null-pointer guard).
   - `__TEXT`: executable code and read-only data (`initprot = VM_PROT_READ | VM_PROT_EXECUTE`).
   - `__DATA_CONST`: read-only after dyld fixups (`__got`, `__const`).
   - `__DATA`: writable globals, lazy/non-lazy pointers, `__thread_vars` (TLV descriptors).
   - `__LINKEDIT`: symbol table, chained fixups / dyld info, export trie, function starts, code signature.
3. **Entry Points**:
   - Modern binaries use `LC_MAIN` (`entryoff` relative to `__TEXT` base).
   - Legacy binaries use `LC_UNIXTHREAD` (raw initial register state).
4. **Code Signatures (`LC_CODE_SIGNATURE`)**:
   - Big-endian `SuperBlob` (`0xfade0cc0`) indexing `CodeDirectory` (`0xfade0c02`),
     `Requirements` (`0xfade0c01`), `Entitlements` (`0xfade7171`), and `BlobWrapper` CMS (`0xfade0b01`).
