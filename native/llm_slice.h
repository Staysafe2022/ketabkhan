// The model may be a part of a larger file: on Android it stays inside the installed app, so the phone holds it once and not twice.
// llama.cpp knows only whole files. tools/build_llm.sh puts this in front of the three of its files that open the model, and while a
// model is loaded (khana_llm_new) their file calls count from the part's beginning. Its own source stays unchanged.
#ifndef KHANA_LLM_SLICE_H
#define KHANA_LLM_SLICE_H
#include <stdio.h>
#include <sys/mman.h>
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
FILE* khana_slice_fopen(const char* name, const char* mode);
int khana_slice_fseeko(FILE* f, off_t to, int whence);
off_t khana_slice_ftello(FILE* f);
void* khana_slice_mmap(void* at, size_t len, int prot, int flags, int fd, off_t from);
#ifdef __cplusplus
}
#endif
#ifndef KHANA_SLICE_ITSELF
#define fopen(name, mode) khana_slice_fopen(name, mode)
#define fseeko(f, to, whence) khana_slice_fseeko(f, to, whence)
#define ftello(f) khana_slice_ftello(f)
#define mmap(at, len, prot, flags, fd, from) khana_slice_mmap(at, len, prot, flags, fd, from)
#endif
#endif
