// A small C layer over llama.cpp's core for the Hy-MT3 translation model: text in, its translation out, one sentence at a time.
// Built with llama.cpp into a library of its own (tools/build_llm.sh), which the app opens at run time and of which only these
// functions can be seen, so nothing in it can meet the other engines' code.
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>
#include "llama.h"
#ifndef _WIN32  // (there the model is always a file of its own)
#define KHANA_SLICE_ITSELF
#include "llm_slice.h"
#endif

#ifdef _WIN32
#define KHANA_API extern "C" __declspec(dllexport)
#else
#define KHANA_API extern "C" __attribute__((visibility("default")))
#endif

namespace {
void wipe(void* p, size_t n) {
  volatile unsigned char* v = static_cast<volatile unsigned char*>(p);
  while (n--) *v++ = 0;
}
void wipe(std::string& s) {
  if (!s.empty()) wipe(&s[0], s.size());
  s.clear();
}
void wipe(std::vector<llama_token>& t) {
  if (!t.empty()) wipe(t.data(), t.size() * sizeof(llama_token));
  t.clear();
}
void write_err(char* err, int len, const char* msg) {
  if (err && len > 0) std::snprintf(err, static_cast<size_t>(len), "%s", msg);
}
void quiet(ggml_log_level, const char*, void*) {}

constexpr int kContext = 2048;

// The part of the file the model is in (llm_slice.h); all zero except while a model is loaded.
#ifndef _WIN32
std::mutex slice_lock;
off_t slice_from = 0, slice_len = 0;
#endif

struct Llm {
  llama_model* model = nullptr;
  llama_context* ctx = nullptr;
  const llama_vocab* vocab = nullptr;
  std::vector<llama_token> head, tail;
  std::vector<llama_token> have;  // what the model has read: the start common with the next request is not read again
  ~Llm() {
    wipe(have);
    if (ctx) llama_free(ctx);
    if (model) llama_model_free(model);
  }
};

// special: whether «<｜…｜>» is a mark of the model; never in a book's own text
bool tokens(const llama_vocab* v, const std::string& s, bool special, std::vector<llama_token>& out) {
  out.resize(s.size() + 8);
  int n = llama_tokenize(v, s.data(), static_cast<int>(s.size()), out.data(), static_cast<int>(out.size()), false, special);
  out.resize(n > 0 ? static_cast<size_t>(n) : 0);
  return n >= 0;
}

bool read(Llm* m, std::vector<llama_token>& t, size_t from) {
  for (size_t i = from; i < t.size(); i += 512) {
    int n = static_cast<int>(std::min<size_t>(512, t.size() - i));
    if (llama_decode(m->ctx, llama_batch_get_one(t.data() + i, n))) return false;
  }
  return true;
}

// 1: complete, 0: cut off at max_new, -1: failed. penalty > 1 holds back what was said just before.
int answer(Llm* m, std::vector<llama_token>& all, int max_new, float penalty, std::string& out) {
  size_t same = 0;
  while (same < m->have.size() && same + 1 < all.size() && m->have[same] == all[same]) same++;
  wipe(m->have);
  if (!llama_memory_seq_rm(llama_get_memory(m->ctx), 0, static_cast<llama_pos>(same), -1)) {
    llama_memory_clear(llama_get_memory(m->ctx), true);
    same = 0;
  }
  if (!read(m, all, same)) {
    llama_memory_clear(llama_get_memory(m->ctx), true);
    return -1;
  }
  m->have = all;
  std::unique_ptr<llama_sampler, void (*)(llama_sampler*)> s(llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
  if (!s) return -1;
  if (penalty > 1.0f) llama_sampler_chain_add(s.get(), llama_sampler_init_penalties(llama_vocab_n_tokens(m->vocab), 64, penalty, 0, 0));
  llama_sampler_chain_add(s.get(), llama_sampler_init_greedy());
  for (int n = 0; n < max_new; n++) {
    llama_token t = llama_sampler_sample(s.get(), m->ctx, -1);
    if (llama_vocab_is_eog(m->vocab, t)) return 1;
    char b[256];
    int k = llama_token_to_piece(m->vocab, t, b, sizeof b, 0, false);
    if (k > 0) out.append(b, static_cast<size_t>(k));
    volatile unsigned char* vp = reinterpret_cast<volatile unsigned char*>(b);
    for (size_t i = 0; i < sizeof b; i++) vp[i] = 0;
    if (llama_decode(m->ctx, llama_batch_get_one(&t, 1))) return -1;
  }
  return 0;
}
}  // namespace

#ifndef _WIN32
FILE* khana_slice_fopen(const char* name, const char* mode) {
  FILE* f = std::fopen(name, mode);
  if (f && slice_from && fseeko(f, slice_from, SEEK_SET)) {
    std::fclose(f);
    return nullptr;
  }
  return f;
}
int khana_slice_fseeko(FILE* f, off_t to, int whence) {
  if (slice_from && whence == SEEK_SET) to += slice_from;
  if (slice_from && whence == SEEK_END) {
    to += slice_from + slice_len;
    whence = SEEK_SET;
  }
  return fseeko(f, to, whence);
}
off_t khana_slice_ftello(FILE* f) {
  off_t at = ftello(f);
  return at < 0 ? at : at - slice_from;
}
void* khana_slice_mmap(void* at, size_t len, int prot, int flags, int fd, off_t from) { return mmap(at, len, prot, flags, fd, from + slice_from); }
#endif

// from, len: the part of the file the model is in (from: on a page of memory); 0, 0: all of it.
// lean: no second, re-ordered copy of the weights in memory (about 1.2 GB less, and slower)
KHANA_API void* khana_llm_new(const char* path, long long from, long long len, int threads, int lean, char* err, int errlen) {
  try {
    llama_log_set(quiet, nullptr);
    llama_backend_init();
    auto m = std::make_unique<Llm>();
    auto mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    mp.use_extra_bufts = lean == 0;
    {
#ifdef _WIN32
      m->model = path && !from && !len ? llama_model_load_from_file(path, mp) : nullptr;
#else
      std::lock_guard<std::mutex> one(slice_lock);
      struct SliceReset { ~SliceReset() { slice_from = slice_len = 0; } } reset;
      slice_from = static_cast<off_t>(from);
      slice_len = static_cast<off_t>(len);
      m->model = path ? llama_model_load_from_file(path, mp) : nullptr;
#endif
    }
    if (!m->model) {
      write_err(err, errlen, "the model cannot be read");
      return nullptr;
    }
    auto cp = llama_context_default_params();
    cp.n_ctx = kContext;
    cp.n_batch = cp.n_ubatch = 512;
    cp.n_threads = cp.n_threads_batch = threads > 0 ? threads : 1;
    m->ctx = llama_init_from_model(m->model, cp);
    m->vocab = llama_model_get_vocab(m->model);
    if (!m->ctx || !m->vocab) {
      write_err(err, errlen, "no memory for the model");
      return nullptr;
    }
    if (!tokens(m->vocab, "<｜hy_begin▁of▁sentence｜><｜hy_User｜>", true, m->head) || m->head.size() != 2 ||
        !tokens(m->vocab, "<｜hy_Assistant｜>", true, m->tail) || m->tail.size() != 1) {
      write_err(err, errlen, "not a Hy-MT model");
      return nullptr;
    }
    return m.release();
  } catch (const std::exception& e) {
    write_err(err, errlen, e.what());
  } catch (...) {
    write_err(err, errlen, "the model did not start");
  }
  return nullptr;
}

KHANA_API void khana_llm_free(void* m) { delete static_cast<Llm*>(m); }

// ask: the whole request (UTF-8). The answer as a malloc'd string, or NULL.
KHANA_API char* khana_llm_ask(void* h, const char* ask, int max_new) {
  if (!h || !ask || max_new <= 0) return nullptr;
  auto* m = static_cast<Llm*>(h);
  std::vector<llama_token> mid, all;
  std::string text(ask), out;
  char* r = nullptr;
  try {
    if (tokens(m->vocab, text, false, mid) && m->head.size() + mid.size() + m->tail.size() + static_cast<size_t>(max_new) < kContext) {
      all = m->head;
      all.insert(all.end(), mid.begin(), mid.end());
      all.insert(all.end(), m->tail.begin(), m->tail.end());
      int done = answer(m, all, max_new, 1.0f, out);
      if (done == 0) {  // it went round in circles: once more, held back from repeating itself
        wipe(out);
        done = answer(m, all, max_new, 1.15f, out);
      }
      if (done >= 0 && (r = static_cast<char*>(std::malloc(out.size() + 1)))) std::memcpy(r, out.c_str(), out.size() + 1);
    }
  } catch (...) {
  }
  wipe(mid);
  wipe(all);
  wipe(text);
  wipe(out);
  return r;
}

KHANA_API void khana_llm_free_str(char* s) {
  if (!s) return;
  wipe(s, std::strlen(s));
  std::free(s);
}
