// Deep check: DiCoW v3.3 on whisper.cpp. Told who speaks when, it writes down one chosen
// speaker, also underneath somebody else.
//
//   deep <model> <16 kHz mono wav> <threads> <language>
//
// Reads jobs from standard input, answers each with one "@@" JSON line:
//   J <id> <start ms> <end ms> <number of turns>
//   T <1 target, 0 anybody else> <start ms> <end ms>
#include "whisper.h"
#include "ggml-backend.h"
#include <algorithm>
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

static std::vector<float> read_wav(const char * path) {
    std::vector<float> out;
    FILE * f = fopen(path, "rb");
    if (!f) return out;
    std::vector<char> head(4096);
    size_t n = fread(head.data(), 1, head.size(), f);
    size_t at = 0;
    for (size_t i = 0; i + 8 < n; ++i) if (!memcmp(&head[i], "data", 4)) { at = i + 8; break; }
    if (!at) { fclose(f); return out; }
    fseek(f, (long) at, SEEK_SET);
    std::vector<int16_t> b(1 << 16);
    while ((n = fread(b.data(), 2, b.size(), f)) > 0) for (size_t i = 0; i < n; ++i) out.push_back(b[i] / 32768.0f);
    fclose(f);
    return out;
}

static std::string quote(const std::string & s) {
    std::string o = "\"";
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') { o += '\\'; o += (char) c; }
        else if (c < 0x20) o += ' ';
        else o += (char) c;
    }
    return o + "\"";
}

struct Word { std::string t; int64_t s, e; float p; };

int main(int argc, char ** argv) {
    // Which separate graphics card is there? The biggest one, or none.
    if (argc == 2 && strcmp(argv[1], "--cards") == 0) {
        std::string name; size_t most = 0;
        for (size_t i = 0; i < ggml_backend_dev_count(); ++i) {
            ggml_backend_dev_t d = ggml_backend_dev_get(i);
            size_t left = 0, total = 0;
            ggml_backend_dev_memory(d, &left, &total);
            if (ggml_backend_dev_type(d) == GGML_BACKEND_DEVICE_TYPE_GPU && (total >> 20) >= 1800 && total > most) { most = total; name = ggml_backend_dev_description(d); }
        }
        printf("@@{\"card\":%s}\n", quote(name).c_str());
        return 0;
    }
    if (argc < 5) { fprintf(stderr, "deep <model> <wav> <threads> <language>\n"); return 2; }
    const std::vector<float> pcm = read_wav(argv[2]);
    if (pcm.empty()) { printf("@@{\"error\":\"The sound could not be read.\"}\n"); return 1; }
    whisper_context_params cp = whisper_context_default_params();
    // With "gpu" as fifth argument: the biggest separate graphics card that has room, or nothing.
    const bool gpu = argc > 5 && strcmp(argv[5], "gpu") == 0;
    cp.use_gpu = gpu;
    std::string on = "processor";
    if (gpu) {
        size_t best = 0; int k = 0; cp.gpu_device = -1;
        for (size_t i = 0; i < ggml_backend_dev_count(); ++i) {
            ggml_backend_dev_t d = ggml_backend_dev_get(i);
            const auto type = ggml_backend_dev_type(d);
            if (type != GGML_BACKEND_DEVICE_TYPE_GPU && type != GGML_BACKEND_DEVICE_TYPE_IGPU) continue;
            size_t left = 0, total = 0;
            ggml_backend_dev_memory(d, &left, &total);
            fprintf(stderr, "card %d: %s, type %d, %zu of %zu MB free\n", k, ggml_backend_dev_description(d), (int) type, left >> 20, total >> 20);
            const bool any = getenv("DEEP_ANY_GPU") != nullptr; // tests use a software card
            if ((any || (type == GGML_BACKEND_DEVICE_TYPE_GPU && (left >> 20) >= 3000)) && left >= best) { best = left; cp.gpu_device = k; on = ggml_backend_dev_description(d); }
            ++k;
        }
        if (cp.gpu_device < 0) { printf("@@{\"error\":\"No graphics card with enough free memory.\"}\n"); return 3; }
    }
    cp.flash_attn = false;
    cp.dtw_token_timestamps = true;
    cp.dtw_aheads_preset = strstr(argv[1], "turbo") ? WHISPER_AHEADS_LARGE_V3_TURBO : WHISPER_AHEADS_LARGE_V3;
    whisper_context * ctx = whisper_init_from_file_with_params(argv[1], cp);
    if (!ctx) { printf("@@{\"error\":\"The deep check file could not be opened.\"}\n"); return 1; }
    printf("@@{\"ready\":true,\"on\":%s}\n", quote(on).c_str());
    fflush(stdout);

    char line[256];
    while (fgets(line, sizeof line, stdin)) {
        int id, n; long long a, b;
        if (sscanf(line, "J %d %lld %lld %d", &id, &a, &b, &n) != 4) continue;
        const int frames = (int) ((b - a + 19) / 20);
        std::vector<uint8_t> me(frames), other(frames);
        for (int i = 0; i < n && fgets(line, sizeof line, stdin); ++i) {
            int t; long long s, e;
            if (sscanf(line, "T %d %lld %lld", &t, &s, &e) != 3) continue;
            const int from = (int) std::max(0LL, (s - a + 10) / 20), to = (int) std::min((long long) frames, (e - a + 10) / 20);
            for (int k = from; k < to; ++k) (t ? me : other)[k] = 1;
        }
        std::vector<float> stno(4 * (size_t) frames, 0.0f);
        for (int k = 0; k < frames; ++k) stno[4 * k + (me[k] ? (other[k] ? 3 : 1) : (other[k] ? 2 : 0))] = 1.0f;
        whisper_set_stno(ctx, stno.data(), frames);

        const size_t from = std::min(pcm.size(), (size_t) a * 16), to = std::min(pcm.size(), (size_t) b * 16);
        whisper_full_params p = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
        p.n_threads = atoi(argv[3]);
        p.language = argv[4];
        p.no_context = true;
        p.token_timestamps = true;
        p.print_progress = p.print_realtime = p.print_special = p.print_timestamps = false;
        std::vector<Word> words;
        if (to > from && whisper_full(ctx, p, pcm.data() + from, (int) (to - from)) == 0) {
            for (int i = 0; i < whisper_full_n_segments(ctx); ++i) {
                const int64_t end = whisper_full_get_segment_t1(ctx, i) * 10;
                const size_t first = words.size();
                for (int j = 0; j < whisper_full_n_tokens(ctx, i); ++j) {
                    const whisper_token_data d = whisper_full_get_token_data(ctx, i, j);
                    if (d.id >= whisper_token_eot(ctx)) continue;
                    const std::string t = whisper_full_get_token_text(ctx, i, j);
                    const int64_t at = (d.t_dtw >= 0 ? d.t_dtw : d.t0) * 10;
                    if (words.size() == first || t[0] == ' ') words.push_back({ t[0] == ' ' ? t.substr(1) : t, at, end, d.p });
                    else { words.back().t += t; if (t.size() > 1 || isalnum((unsigned char) t[0])) words.back().p = std::min(words.back().p, d.p); }
                }
                for (size_t w = first; w + 1 < words.size(); ++w) words[w].e = std::max(words[w].s + 40, std::min(words[w + 1].s, words[w].s + 900));
            }
        }
        std::string o = "@@{\"id\":" + std::to_string(id) + ",\"words\":[";
        for (size_t w = 0; w < words.size(); ++w) {
            char num[80];
            snprintf(num, sizeof num, ",\"s\":%lld,\"e\":%lld,\"p\":%.3f}", (long long) (a + words[w].s), (long long) (a + std::max(words[w].e, words[w].s + 40)), words[w].p);
            o += std::string(w ? "," : "") + "{\"t\":" + quote(words[w].t) + num;
        }
        printf("%s]}\n", o.c_str());
        fflush(stdout);
    }
    whisper_free(ctx);
    return 0;
}
